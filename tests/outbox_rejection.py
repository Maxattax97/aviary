#!/usr/bin/env python3
"""Retain a known rejection report through a service outage and retry."""
import json
from pathlib import Path
from outbox import command
from support import Service
from terminal_reconnect import restart, stop


def main():
    with Service() as service:
        report = {"op": "report_delivery_rejection", "report": {"identity": "report-offline", "sender": "a", "recipient": "b", "submission_identity": "rejected-request", "context": "work-43", "reason": "Explicit channel rejection"}}
        path = Path(service.directory.name) / "report.json"
        invalid = Path(service.directory.name) / "invalid.json"
        for change in ({"identity": "rejected-request"}, {"reason": " "}, {"sender": "a" * 257}):
            operation = {"op": report["op"], "report": dict(report["report"], **change)}
            assert command("outbox-stage", invalid, service.address, json.dumps(operation)).returncode != 0
            assert not invalid.exists()
        stop(service)
        staged = command("outbox-stage", path, service.address, json.dumps(report))
        assert staged.returncode == 0, staged.stderr
        original = path.read_bytes()
        assert command("outbox-send", path).returncode != 0
        assert path.read_bytes() == original
        restart(service)
        accepted = command("outbox-send", path)
        assert accepted.returncode == 0, accepted.stderr
        receipt = json.loads(accepted.stdout)
        assert receipt["state"] == "accepted"
        assert json.loads(command("outbox-send", path).stdout) == receipt
        notices = service.call({"op": "notices_page"})["notices"]
        assert len(notices) == 1 and notices[0]["id"] == receipt["receipt"]["id"]
        assert "work-43" in notices[0]["notice"]["result"]
        assert "Explicit channel rejection" in notices[0]["notice"]["result"]
        assert path.read_bytes() == original
    print("Retained rejection report, recovery and identical retry passed")


if __name__ == "__main__":
    main()
