#!/usr/bin/env python3
"""Retain and reconcile shared-work actions with fenced claims."""
import json
from pathlib import Path
from outbox import command
from support import Service
from terminal_reconnect import restart, stop


def main():
    with Service() as service:
        directory = Path(service.directory.name)
        service.call({"op": "set_work_policy", "policy": "multiple"})
        def stage(name, operation):
            path = directory / (name + ".json")
            result = command("outbox-stage", path, service.address, json.dumps(operation))
            assert result.returncode == 0, result.stderr
            return path
        def send(path):
            result = command("outbox-send", path)
            assert result.returncode == 0, result.stderr
            return json.loads(result.stdout)["receipt"]
        stop(service)
        submission = stage("work", {"op": "submit_work", "work": {"identity": "outbox-work", "body": "Coordinate release"}})
        original = submission.read_bytes()
        assert command("outbox-send", submission).returncode != 0
        assert submission.read_bytes() == original
        restart(service)
        work = send(submission)["id"]
        assert send(submission)["id"] == work
        claim_a = stage("claim-a", {"op": "claim_work", "id": work, "participant": "a", "identity": "claim-a"})
        claim_b = stage("claim-b", {"op": "claim_work", "id": work, "participant": "b", "identity": "claim-b"})
        a, b = send(claim_a), send(claim_b)
        assert a["current"] and b["current"] and a["generation"] != b["generation"]
        complete = stage("complete", {"op": "resolve_work", "id": work, "participant": "a", "generation": a["generation"], "identity": "complete-a", "result": "done"})
        assert send(complete)["resolved"] is False
        assert send(complete)["resolved"] is False
        recover = stage("recover", {"op": "recover_claim", "id": work, "participant": "b", "generation": b["generation"], "identity": "recover-b"})
        assert send(recover)["released"] and send(recover)["resolved"]
        assert not send(claim_b)["current"]
        current = service.call({"op": "get_work", "id": work})
        assert current["status"] == "resolved"
        assert any(claim["state"] == "completed" and claim["result"] == "done" for claim in current["claims"])
        invalid = directory / "invalid.json"
        operation = {"op": "release_work", "id": work, "participant": "a", "generation": 0, "identity": "invalid"}
        assert command("outbox-stage", invalid, service.address, json.dumps(operation)).returncode != 0
        assert not invalid.exists()
        service.call({"op": "set_work_policy", "policy": "single"})
        single = send(stage("single", {"op": "submit_work", "work": {"identity": "single-work", "body": "Single task"}}))["id"]
        generation = send(stage("single-claim", {"op": "claim_work", "id": single, "participant": "a", "identity": "single-claim"}))["generation"]
        release = stage("release", {"op": "release_work", "id": single, "participant": "a", "generation": generation, "identity": "release"})
        assert send(release)["released"] and send(release)["released"]
        send(stage("second-claim", {"op": "claim_work", "id": single, "participant": "b", "identity": "second-claim"}))
        recovery = stage("single-recover", {"op": "recover_work", "id": single, "identity": "single-recover"})
        assert send(recovery)["released"] and send(recovery)["released"]
    print("Outbox shared work, fenced claims, resolution and recovery passed")


if __name__ == "__main__":
    main()
