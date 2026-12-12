#!/usr/bin/env python3
"""Retain linked follow-ups and corrections while the service is down."""
import json
from pathlib import Path
from outbox import command
from support import Service
from terminal_reconnect import restart, stop


def main():
    with Service() as service:
        service.call({"op": "create_channel", "channel": {"name": "all", "members": ["operator", "a", "b"]}})
        def decision(identity):
            return service.call({"op": "submit", "request": {"identity": identity, "agent": "a", "question": identity, "options": ["yes"]}})["id"]
        pending, superseded, answered = (decision(name) for name in ("follow-source", "supersede-source", "correction-source"))
        service.call({"op": "answer", "id": answered, "index": 0})
        notice = service.call({"op": "submit_notice", "notice": {"identity": "notice-source", "agent": "a", "work": "work", "result": "done"}})["id"]
        parent = service.call({"op": "send_message", "message": {"identity": "peer-root", "channel": "all", "sender": "a", "target": {"kind": "participant", "name": "b"}, "body": "root", "expects_reply": True}})["id"]
        operations = [
            {"op": "send_followup", "identity": "offline-follow", "kind": "decision", "source_id": pending, "recipient": "a", "body": "follow decision"},
            {"op": "send_followup", "identity": "offline-notice-follow", "kind": "notice", "source_id": notice, "recipient": "a", "body": "follow notice"},
            {"op": "supersede_decision", "identity": "offline-supersede", "decision_id": superseded, "recipient": "a", "body": "new direction"},
            {"op": "send_peer_followup", "identity": "offline-peer", "parent_id": parent, "sender": "b", "body": "peer follow-up"},
            {"op": "submit_correction", "identity": "offline-correction", "decision_id": answered, "text": "revised guidance"},
        ]
        stop(service)
        paths = []
        for index, operation in enumerate(operations):
            path = Path(service.directory.name) / f"linked-{index}.json"
            staged = command("outbox-stage", path, service.address, json.dumps(operation))
            assert staged.returncode == 0, staged.stderr
            original = path.read_bytes()
            assert command("outbox-send", path).returncode != 0 and path.read_bytes() == original
            paths.append((path, original))
        restart(service)
        receipts = []
        for path, original in paths:
            result = command("outbox-send", path)
            assert result.returncode == 0, result.stderr
            receipt = json.loads(result.stdout)
            assert receipt["state"] == "accepted"
            assert json.loads(command("outbox-send", path).stdout) == receipt
            assert path.read_bytes() == original
            receipts.append(receipt["receipt"])
        assert service.call({"op":"get_followup", "id":receipts[0]["id"]})["source"] == {"kind":"decision", "id":pending}
        assert service.call({"op":"get_followup", "id":receipts[1]["id"]})["source"] == {"kind":"notice", "id":notice}
        assert service.call({"op":"get_followup", "id":receipts[2]["id"]})["source"] == {"kind":"decision", "id":superseded}
        assert service.call({"op":"get", "id":pending})["answer"] is None
        assert service.call({"op":"decision_status", "id":superseded, "after":0, "include_supersession":True})["superseded_message_id"] == receipts[2]["id"]
        assert receipts[3]["parent_id"] == parent and receipts[3]["root_id"] == parent
        assert service.call({"op":"get_correction", "id":receipts[4]["id"]})["decision_id"] == answered
        invalid = dict(operations[0], kind="message")
        path = Path(service.directory.name) / "invalid-linked.json"
        assert command("outbox-stage", path, service.address, json.dumps(invalid)).returncode != 0 and not path.exists()
    print("Linked follow-ups, supersession, peer exchange and correction survived outage and retry")


if __name__ == "__main__":
    main()
