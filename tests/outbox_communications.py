#!/usr/bin/env python3
"""Retain decisions and replies across an outage and preserve notice retirement."""
import json
from pathlib import Path
from outbox import command
from support import Service
from terminal_reconnect import stop, restart


def main():
    with Service() as service:
        service.call({"op": "create_channel", "channel": {"name": "team", "members": ["a", "b"]}})
        request_id = service.call({"op": "send_message", "message": {"identity": "outbox-request", "channel": "team", "sender": "a", "target": {"kind": "participant", "name": "b"}, "body": "Question", "expects_reply": True}})["id"]
        operations = [
            {"op": "submit", "request": {"identity": "offline-decision", "agent": "b", "question": "Choose?", "options": ["yes"]}},
            {"op": "submit_notice", "notice": {"identity": "offline-notice", "agent": "b", "work": "Build", "result": "Done"}},
            {"op": "reply_message", "reply": {"identity": "offline-reply", "request_id": request_id, "sender": "b", "body": "Answer"}},
        ]
        stop(service)
        paths = []
        for number, operation in enumerate(operations):
            path = Path(service.directory.name) / f"retained-{number}.json"
            result = command("outbox-stage", path, service.address, json.dumps(operation))
            assert result.returncode == 0, result.stderr
            original = path.read_bytes()
            assert command("outbox-send", path).returncode != 0 and path.read_bytes() == original
            paths.append((path, original))
        restart(service)
        receipts = []
        for (path, original), operation in zip(paths, operations, strict=True):
            result = command("outbox-send", path)
            if operation["op"] == "submit_notice":
                # The service permits receipt recovery for old notices only.
                assert result.returncode != 0 and "notice submissions retired" in result.stderr
                assert path.read_bytes() == original
                continue
            assert result.returncode == 0, result.stderr
            receipt = json.loads(result.stdout)
            assert receipt["state"] == "accepted" and receipt["receipt"]["id"] > 0
            assert json.loads(command("outbox-send", path).stdout) == receipt
            assert path.read_bytes() == original
            receipts.append(receipt["receipt"])
        decisions = service.call({"op": "list"})["requests"]
        assert len(decisions) == 1 and decisions[0]["id"] == receipts[0]["id"] and decisions[0]["request"]["question"] == "Choose?"
        replies = service.call({"op": "inbox_page", "participant": "a", "offset": 0})["messages"]
        assert len(replies) == 1 and replies[0]["id"] == receipts[1]["id"]
        assert receipts[1]["request_id"] == request_id and replies[0]["message"]["body"] == "Answer"
        invalid = {"op": "reply_message", "reply": {"identity": "bad", "request_id": 0, "sender": "b", "body": "Answer"}}
        path = Path(service.directory.name) / "invalid.json"
        assert command("outbox-stage", path, service.address, json.dumps(invalid)).returncode != 0 and not path.exists()
    print("Offline decisions and replies recovered once and new notice rejected")


if __name__ == "__main__":
    main()
