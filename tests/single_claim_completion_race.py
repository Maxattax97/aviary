#!/usr/bin/env python3
"""Exercise single-claim resolution and recovery ordering and races."""
import json

from queue_races import race
from support import Service
from terminal_reconnect import restart, stop


def main():
    with Service() as service:
        assert service.call({"op": "get_work_policy"})["policy"] == "single"
        outcomes = []
        for number, mode in enumerate(("finish-first", "recover-first", *(["race"] * 6))):
            item = service.call({"op": "submit_work", "work": {
                "identity": f"single-completion-{number}", "body": f"work-{number}"}})["id"]
            claim = service.call({"op": "claim_work", "id": item, "participant": "agent-a",
                                  "identity": f"single-claim-{number}"})
            finish = {"op": "resolve_work", "id": item, "participant": "agent-a",
                      "generation": claim["generation"], "identity": f"single-finish-{number}",
                      "result": "finished by a"}
            recover = {"op": "recover_work", "id": item, "identity": f"single-recover-{number}"}
            if mode == "finish-first":
                results = [service.run(finish), service.run(recover)]
            elif mode == "recover-first":
                recovered = service.run(recover)
                results = [service.run(finish), recovered]
            else:
                results = race(service, finish, recover)
            assert sum(result.returncode == 0 for result in results) == 1
            won_finish = results[0].returncode == 0
            winner = finish if won_finish else recover
            receipt = json.loads(results[0 if won_finish else 1].stdout)
            assert service.call(winner) == receipt
            state = service.call({"op": "get_work", "id": item})
            if won_finish:
                assert state["status"] == "resolved" and state["result"] == "finished by a"
                resolved_participant = "agent-a"
                resolved_generation = claim["generation"]
            else:
                assert state["status"] == "available" and state["claimant"] is None
                assert any(entry["id"] == item for entry in service.call({"op": "work_page"})["items"])
                replacement = service.call({"op": "claim_work", "id": item, "participant": "agent-b",
                                            "identity": f"replacement-{number}"})
                assert replacement["generation"] > claim["generation"]
                assert service.run(dict(finish, identity=f"stale-{number}")).returncode != 0
                service.call({"op": "resolve_work", "id": item, "participant": "agent-b",
                              "generation": replacement["generation"], "identity": f"replacement-finish-{number}",
                              "result": "finished by b"})
                state = service.call({"op": "get_work", "id": item})
                assert state["status"] == "resolved" and state["result"] == "finished by b"
                resolved_participant = "agent-b"
                resolved_generation = replacement["generation"]
            assert service.run({"op": "claim_work", "id": item, "participant": "late",
                                "identity": f"late-{number}"}).returncode != 0
            assert service.run({"op": "recover_work", "id": item,
                                "identity": f"resolved-recover-{number}"}).returncode != 0
            assert service.run({"op": "release_work", "id": item, "participant": resolved_participant,
                                "generation": resolved_generation, "identity": f"resolved-release-{number}"}).returncode != 0
            assert service.run({"op": "resolve_work", "id": item, "participant": resolved_participant,
                                "generation": resolved_generation, "identity": f"resolved-again-{number}",
                                "result": "must not replace"}).returncode != 0
            assert service.call({"op": "get_work", "id": item}) == state
            outcomes.append((item, winner, receipt, state["result"]))
        stop(service)
        restart(service)
        for item, winner, receipt, result in outcomes:
            assert service.call(winner) == receipt
            state = service.call({"op": "get_work", "id": item})
            assert state["status"] == "resolved" and state["result"] == result
    print("Single-claim completion and recovery ordering, races and restart passed")


if __name__ == "__main__":
    main()
