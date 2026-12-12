#!/usr/bin/env python3
"""Recover retained atomic message handling after service unavailability."""
import json
from pathlib import Path
from outbox import command
from support import Service
from terminal_reconnect import restart, stop


def main():
    with Service() as service:
        service.call({"op": "create_channel", "channel": {"name": "team", "members": ["a", "b"]}})
        def message(identity, expects_reply):
            return service.call({"op": "send_message", "message": {"identity": identity, "channel": "team", "sender": "b", "target": {"kind": "participant", "name": "a"}, "body": identity, "expects_reply": expects_reply}})["id"]
        plain, request = message("plain", False), message("request", True)
        actions = [
            {"op": "handle_message", "identity": "handle-plain", "id": plain, "participant": "a"},
            {"op": "handle_message", "identity": "handle-reply", "id": request, "participant": "a", "reply": "Done"},
        ]
        directory = Path(service.directory.name)
        invalid = dict(actions[1], reply=" ")
        assert command("outbox-stage", directory / "invalid", service.address, json.dumps(invalid)).returncode != 0
        assert not (directory / "invalid").exists()
        stop(service)
        paths = []
        for index, action in enumerate(actions):
            path = directory / f"handling-{index}.json"
            result = command("outbox-stage", path, service.address, json.dumps(action))
            assert result.returncode == 0, result.stderr
            paths.append((path, path.read_bytes()))
        assert command("outbox-send", paths[0][0]).returncode != 0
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
        assert receipts[0]["reply_id"] is None and receipts[1]["reply_id"] > 0
        assert service.call({"op": "message_state", "id": plain, "participant": "a"})["state"] == "handled"
        response = service.call({"op": "get_message_response", "id": request})
        assert response["response"]["id"] == receipts[1]["reply_id"]
        assert response["response"]["message"]["body"] == "Done"
    print("Retained handling with and without reply recovered exactly once")


if __name__ == "__main__":
    main()
