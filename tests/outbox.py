#!/usr/bin/env python3
"""Retain and retry an unaccepted message when the service is unavailable."""
import json
import os
from pathlib import Path
import subprocess
from support import BINARY, Service
from terminal_reconnect import stop, restart


def command(*args):
    return subprocess.run([str(BINARY), *map(str, args)], text=True, capture_output=True, timeout=20)


def main():
    with Service() as service:
        service.call({"op": "create_channel", "channel": {"name": "team", "members": ["a", "b"]}})
        path = Path(service.directory.name) / "retained.json"
        operation = {"op": "send_message", "message": {"identity": "offline-message", "channel": "team", "sender": "a", "target": {"kind": "participant", "name": "b"}, "body": "Deliver after recovery"}}
        stop(service)
        stage = command("outbox-stage", path, service.address, json.dumps(operation))
        assert stage.returncode == 0, stage.stderr
        assert json.loads(stage.stdout)["state"] == "retained"
        assert os.stat(path).st_mode & 0o077 == 0
        original = path.read_bytes()
        assert command("outbox-stage", path, service.address, json.dumps(operation)).returncode != 0
        assert path.read_bytes() == original
        assert command("outbox-send", path).returncode != 0
        assert path.read_bytes() == original
        restart(service)
        accepted = command("outbox-send", path)
        assert accepted.returncode == 0, accepted.stderr
        receipt = json.loads(accepted.stdout)
        assert receipt["state"] == "accepted"
        assert json.loads(command("outbox-send", path).stdout) == receipt
        messages = service.call({"op": "inbox_page", "participant": "b"})["messages"]
        assert len(messages) == 1 and messages[0]["id"] == receipt["receipt"]["id"]
        assert messages[0]["message"]["body"] == "Deliver after recovery"
        assert path.read_bytes() == original
        invalid = Path(service.directory.name) / "invalid.json"
        assert command("outbox-stage", invalid, service.address, json.dumps({"op": "overview"})).returncode != 0
        assert not invalid.exists()
    print("Offline outbox retention, failure, retry and single delivery passed")


if __name__ == "__main__":
    main()
