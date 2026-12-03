#!/usr/bin/env python3
"""Verify policy snapshots, multi-claim recovery and joint completion."""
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
        with ThreadPoolExecutor(max_workers=2) as pool:
            attempts = list(pool.map(service.run, [claim(single, "a", "single-a"), claim(single, "b", "single-b")]))
        assert sum(result.returncode == 0 for result in attempts) == 1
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
        stop(service)
        restart(service)
        assert service.call(finish_b)["resolved"] is False and service.call(finish_c)["resolved"] is True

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
