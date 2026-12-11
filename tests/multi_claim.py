#!/usr/bin/env python3
"""Verify policy snapshots, multi-claim recovery and joint completion."""
import json
import sqlite3
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from support import Service, remove_post_v9_schema
from terminal_reconnect import restart, stop
from zeromq_interop import Dealer


def main():
    with Service() as service:
        assert service.call({"op": "get_work_policy"})["policy"] == "single"
        def submit(identity):
            return service.call({"op": "submit_work", "work": {"identity": identity, "body": identity}})["id"]
        def claim(id, participant, identity):
            return {"op": "claim_work", "id": id, "participant": participant, "identity": identity}
        single = submit("single-before-change")
        single_requests = [claim(single, "a", "single-a"), claim(single, "b", "single-b")]
        with ThreadPoolExecutor(max_workers=2) as pool:
            attempts = list(pool.map(service.run, single_requests))
        assert sum(result.returncode == 0 for result in attempts) == 1
        single_winner = next(i for i, result in enumerate(attempts) if result.returncode == 0)
        single_receipt = json.loads(attempts[single_winner].stdout)
        assert service.call({"op": "set_work_policy", "policy": "multiple"})["policy"] == "multiple"
        assert service.call({"op": "get_work", "id": single})["policy"] == "single"
        duplicate_race = submit("duplicate-race")
        with ThreadPoolExecutor(max_workers=2) as pool:
            attempts = list(pool.map(service.run, [claim(duplicate_race, "same", "same-1"), claim(duplicate_race, "same", "same-2")]))
        assert sum(result.returncode == 0 for result in attempts) == 1
        work = submit("multiple-work")
        requests = [claim(work, "a", "multi-a"), claim(work, "b", "multi-b")]
        with ThreadPoolExecutor(max_workers=2) as pool:
            receipts = list(pool.map(service.call, requests))
        generations = {item["participant"]: item["generation"] for item in receipts}
        assert len(set(generations.values())) == 2
        assert service.run(claim(work, "a", "duplicate-a")).returncode != 0
        assert service.run({"op": "recover_work", "id": work, "identity": "unsafe-legacy"}).returncode != 0
        stop(service)
        restart(service)
        assert service.call({"op": "get_work_policy"})["policy"] == "multiple"
        persisted_single = service.call({"op": "get_work", "id": single})
        assert persisted_single["policy"] == "single" and persisted_single["status"] == "claimed"
        assert persisted_single["claimant"] == single_requests[single_winner]["participant"]
        assert persisted_single["generation"] == single_receipt["generation"]
        assert service.call(single_requests[single_winner])["generation"] == single_receipt["generation"]
        claims = service.call({"op": "get_work", "id": work})["claims"]
        assert {item["participant"] for item in claims if item["state"] == "active"} == {"a", "b"}
        service.call({"op": "set_work_policy", "policy": "single"})
        newer_single = submit("single-after-change")
        assert service.call({"op": "get_work", "id": newer_single})["policy"] == "single"
        assert service.call({"op": "get_work", "id": work})["policy"] == "multiple"
        service.call({"op": "set_work_policy", "policy": "multiple"})
        assert service.call(requests[0])["generation"] == generations["a"]
        recovery = {"op": "recover_claim", "id": work, "participant": "a", "generation": generations["a"], "identity": "recover-a"}
        assert service.call(recovery)["released"] is True
        assert service.call(recovery)["released"] is True
        assert service.call(requests[0])["current"] is False
        assert service.call(requests[1])["current"] is True
        # SYS-096 also requires the partly claimed item to remain discoverable.
        visible = service.call({"op": "work_page"})["items"]
        assert any(item["id"] == work and item["status"] == "claimed" for item in visible)
        third = service.call(claim(work, "c", "multi-c"))
        stale = {"op": "resolve_work", "id": work, "participant": "a", "generation": generations["a"], "identity": "stale-a", "result": "stale"}
        assert service.run(stale).returncode != 0
        finish_b = {"op": "resolve_work", "id": work, "participant": "b", "generation": generations["b"], "identity": "finish-b", "result": "B done"}
        assert service.call(finish_b)["resolved"] is False
        assert service.run(claim(work, "late", "late-claim")).returncode != 0
        finish_c = {"op": "resolve_work", "id": work, "participant": "c", "generation": third["generation"], "identity": "finish-c", "result": "C done"}
        assert service.call(finish_c)["resolved"] is True
        item = service.call({"op": "get_work", "id": work})
        assert item["status"] == "resolved"
        assert {c["result"] for c in item["claims"] if c["state"] == "completed"} == {"B done", "C done"}
        assert service.run(dict(finish_b, identity="resolved-finish-again")).returncode != 0
        assert service.run({"op": "release_work", "id": work, "participant": "c",
                            "generation": third["generation"], "identity": "resolved-release"}).returncode != 0
        assert service.run({"op": "recover_claim", "id": work, "participant": "c",
                            "generation": third["generation"], "identity": "resolved-recover"}).returncode != 0
        assert service.call({"op": "get_work", "id": work}) == item

        # When one participant finishes first, recovering the last active
        # claim must also resolve the item and retain the completed result.
        recovered_last = submit("recovery-resolves-work")
        finished_claim = service.call(claim(recovered_last, "finished", "recovery-finished-claim"))
        stranded_claim = service.call(claim(recovered_last, "stranded", "recovery-stranded-claim"))
        partial = {"op": "resolve_work", "id": recovered_last, "participant": "finished", "generation": finished_claim["generation"], "identity": "recovery-partial", "result": "finished result"}
        assert service.call(partial)["resolved"] is False
        last_recovery = {"op": "recover_claim", "id": recovered_last, "participant": "stranded", "generation": stranded_claim["generation"], "identity": "recovery-last"}
        assert service.call(last_recovery) == {"id": recovered_last, "released": True, "resolved": True}
        result = service.call({"op": "get_work", "id": recovered_last})
        assert result["status"] == "resolved"
        assert any(c["participant"] == "finished" and c["result"] == "finished result" for c in result["claims"])
        assert service.run(claim(recovered_last, "late", "recovery-late")).returncode != 0
        assert service.call(last_recovery)["resolved"] is True
        stop(service)
        restart(service)
        assert service.call(finish_b)["resolved"] is False and service.call(finish_c)["resolved"] is True
        assert service.call(last_recovery)["resolved"] is True

        submission = {"op": "submit_work", "work": {"identity": "lost-claim", "body": "lost-claim"}}
        pending = Dealer(service.address)
        try:
            pending.send("discard-submission", submission, version=2)
            service.wait_for(lambda: any(item["identity"] == "lost-claim" for item in service.call({"op": "work_page"})["items"]), "work commit")
        finally:
            pending.close()
        stop(service)
        restart(service)
        lost = service.call(submission)["id"]
        assert service.call(submission)["id"] == lost
        assert service.run({"op": "submit_work", "work": {"identity": "lost-claim", "body": "changed"}}).returncode != 0
        action = claim(lost, "agent", "lost-claim-action")
        dealer = Dealer(service.address)
        try:
            dealer.send("discard", action, version=2)
            service.wait_for(lambda: len(service.call({"op": "get_work", "id": lost})["claims"]) == 1, "claim commit")
        finally:
            dealer.close()
        stop(service)
        restart(service)
        accepted = service.call(action)
        assert accepted["current"] is True
        assert service.run(dict(action, participant="other")).returncode != 0

        # Lose the acknowledgments for the remaining claim actions after their
        # durable effects, then reconcile each original action after restart.
        def lose_action_reply(operation, observed):
            pending_action = Dealer(service.address)
            try:
                pending_action.send("discard-action", operation, version=2)
                service.wait_for(observed, "claim action commit")
            finally:
                pending_action.close()
            stop(service)
            restart(service)

        generation = accepted["generation"]
        recovery = {"op": "recover_claim", "id": lost, "participant": "agent", "generation": generation, "identity": "lost-recovery"}
        lose_action_reply(recovery, lambda: any(c["generation"] == generation and c["state"] == "recovered" for c in service.call({"op": "get_work", "id": lost})["claims"]))
        assert service.call(recovery) == {"id": lost, "released": True, "resolved": False}
        snapshot = service.call({"op": "get_work", "id": lost})
        assert service.run(dict(recovery, participant="other")).returncode != 0
        assert service.call({"op": "get_work", "id": lost}) == snapshot

        generation = service.call(claim(lost, "agent", "lost-release-claim"))["generation"]
        release = {"op": "release_work", "id": lost, "participant": "agent", "generation": generation, "identity": "lost-release"}
        lose_action_reply(release, lambda: any(c["generation"] == generation and c["state"] == "released" for c in service.call({"op": "get_work", "id": lost})["claims"]))
        assert service.call(release) == {"id": lost, "released": True, "resolved": False}
        snapshot = service.call({"op": "get_work", "id": lost})
        assert service.run(dict(release, participant="other")).returncode != 0
        assert service.call({"op": "get_work", "id": lost}) == snapshot

        generation = service.call(claim(lost, "agent", "lost-resolve-claim"))["generation"]
        resolve = {"op": "resolve_work", "id": lost, "participant": "agent", "generation": generation, "identity": "lost-resolve", "result": "complete"}
        lose_action_reply(resolve, lambda: service.call({"op": "get_work", "id": lost})["status"] == "resolved")
        assert service.call(resolve) == {"id": lost, "resolved": True}
        snapshot = service.call({"op": "get_work", "id": lost})
        assert service.run(dict(resolve, result="changed")).returncode != 0
        assert service.call({"op": "get_work", "id": lost}) == snapshot

        # Exercise the legacy single-policy actions as well: their storage and
        # receipt paths differ from the multiple-policy implementation.
        service.call({"op": "set_work_policy", "policy": "single"})
        single_lost = submit("single-lost-actions")
        other = submit("single-conflict-target")
        single_claim = claim(single_lost, "agent", "single-lost-claim")
        lose_action_reply(single_claim, lambda: service.call({"op": "get_work", "id": single_lost})["status"] == "claimed")
        accepted_single = service.call(single_claim)
        assert accepted_single["current"] is True
        snapshot = service.call({"op": "get_work", "id": single_lost})
        assert service.run(dict(single_claim, participant="other")).returncode != 0
        assert service.call({"op": "get_work", "id": single_lost}) == snapshot

        single_recovery = {"op": "recover_work", "id": single_lost, "identity": "single-lost-recovery"}
        lose_action_reply(single_recovery, lambda: service.call({"op": "get_work", "id": single_lost})["status"] == "available")
        assert service.call(single_recovery) == {"id": single_lost, "released": True}
        snapshot = service.call({"op": "get_work", "id": single_lost})
        assert service.run(dict(single_recovery, id=other)).returncode != 0
        assert service.call({"op": "get_work", "id": single_lost}) == snapshot
        assert service.call({"op": "get_work", "id": other})["status"] == "available"

        generation = service.call(claim(single_lost, "agent", "single-release-claim"))["generation"]
        single_release = {"op": "release_work", "id": single_lost, "participant": "agent", "generation": generation, "identity": "single-lost-release"}
        lose_action_reply(single_release, lambda: service.call({"op": "get_work", "id": single_lost})["status"] == "available")
        assert service.call(single_release) == {"id": single_lost, "released": True}
        snapshot = service.call({"op": "get_work", "id": single_lost})
        assert service.run(dict(single_release, participant="other")).returncode != 0
        assert service.call({"op": "get_work", "id": single_lost}) == snapshot

        generation = service.call(claim(single_lost, "agent", "single-resolve-claim"))["generation"]
        single_resolve = {"op": "resolve_work", "id": single_lost, "participant": "agent", "generation": generation, "identity": "single-lost-resolve", "result": "complete"}
        lose_action_reply(single_resolve, lambda: service.call({"op": "get_work", "id": single_lost})["status"] == "resolved")
        assert service.call(single_resolve) == {"id": single_lost, "resolved": True}
        snapshot = service.call({"op": "get_work", "id": single_lost})
        assert service.run(dict(single_resolve, result="changed")).returncode != 0
        assert service.call({"op": "get_work", "id": single_lost}) == snapshot
        service.call({"op": "set_work_policy", "policy": "multiple"})

        raced = submit("finish-recover-race")
        a = service.call(claim(raced, "a", "race-a"))
        b = service.call(claim(raced, "b", "race-b"))
        assert service.call({"op": "resolve_work", "id": raced, "participant": "b", "generation": b["generation"], "identity": "race-finish-b", "result": "B"})["resolved"] is False
        actions = [{"op": "resolve_work", "id": raced, "participant": "a", "generation": a["generation"], "identity": "race-finish-a", "result": "A"},
                   {"op": "recover_claim", "id": raced, "participant": "a", "generation": a["generation"], "identity": "race-recover-a"}]
        with ThreadPoolExecutor(max_workers=2) as pool:
            results = list(pool.map(service.run, actions))
        assert sum(result.returncode == 0 for result in results) == 1
        assert service.call({"op": "get_work", "id": raced})["status"] == "resolved"
        assert service.run(claim(raced, "x", "after-resolved")).returncode != 0
    with Service() as service:
        old = service.call({"op": "submit_work", "work": {"identity": "legacy-work", "body": "legacy"}})["id"]
        accepted = service.call({"op": "claim_work", "id": old, "participant": "legacy", "identity": "legacy-claim"})
        stop(service)
        with sqlite3.connect(Path(service.directory.name) / "state.sqlite") as db:
            remove_post_v9_schema(db)
            db.execute("DROP TABLE work_claims")
            db.execute("DROP TABLE work_item_policy")
            db.execute("DROP TABLE work_settings")
            db.execute("PRAGMA user_version = 8")
        restart(service)
        item = service.call({"op": "get_work", "id": old})
        assert item["policy"] == "single" and item["claimant"] == "legacy" and item["generation"] == accepted["generation"]
    print("Policy snapshots, multiple claims, fencing, completion races and upgrade passed")


if __name__ == "__main__":
    main()
