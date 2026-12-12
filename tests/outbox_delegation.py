#!/usr/bin/env python3
"""Retain both sides of structured delegation through service outages."""
import json
from pathlib import Path
from outbox import command
from support import Service
from terminal_reconnect import stop, restart


def stage(path, address, operation):
    result = command("outbox-stage", path, address, json.dumps(operation))
    assert result.returncode == 0, result.stderr
    return path.read_bytes()


def send(path, original):
    result = command("outbox-send", path)
    assert result.returncode == 0, result.stderr
    receipt = json.loads(result.stdout)
    assert receipt["state"] == "accepted" and receipt["receipt"]["id"] > 0
    assert json.loads(command("outbox-send", path).stdout) == receipt
    assert path.read_bytes() == original
    return receipt["receipt"]


def main():
    with Service() as service:
        service.call({"op": "create_channel", "channel": {"name": "team", "members": ["a", "b"]}})
        path = Path(service.directory.name) / "delegation.json"
        operation = {"op": "delegate_work", "observe_listener": True, "delegation": {"identity": "offline-delegation", "channel": "team", "sender": "a", "recipient": "b", "work_key": "issue-42", "capability": "review", "task": "Review"}}
        stop(service)
        original = stage(path, service.address, operation)
        assert command("outbox-send", path).returncode != 0 and path.read_bytes() == original
        restart(service)
        request = send(path, original)
        assert request["listener_observation"] == "unknown" and request["listener_observed_recipients"] == 0
        inbox = service.call({"op": "inbox_page", "participant": "b", "offset": 0})["messages"]
        assert len(inbox) == 1 and inbox[0]["id"] == request["id"]
        response = {"op": "respond_delegation", "observe_listener": True, "response": {"identity": "offline-response", "request_id": request["id"], "sender": "b", "work_key": "issue-42", "status": "completed", "result": "Reviewed"}}
        response_path = Path(service.directory.name) / "response.json"
        stop(service)
        response_original = stage(response_path, service.address, response)
        assert command("outbox-send", response_path).returncode != 0 and response_path.read_bytes() == response_original
        restart(service)
        accepted = send(response_path, response_original)
        assert accepted["request_id"] == request["id"] and accepted["listener_observation"] == "unknown" and accepted["listener_observed_recipients"] == 0
        replies = service.call({"op": "inbox_page", "participant": "a", "offset": 0})["messages"]
        assert len(replies) == 1 and replies[0]["id"] == accepted["id"]
        body = json.loads(replies[0]["message"]["body"])
        assert body["work_key"] == "issue-42" and body["status"] == "completed" and body["result"] == "Reviewed"
        invalid = {"op": "delegate_work", "delegation": dict(operation["delegation"], recipient="a")}
        invalid_path = Path(service.directory.name) / "invalid.json"
        assert command("outbox-stage", invalid_path, service.address, json.dumps(invalid)).returncode != 0 and not invalid_path.exists()
    print("Offline delegation and response retained, retried and correlated")


if __name__ == "__main__":
    main()
