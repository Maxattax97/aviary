#!/usr/bin/env python3
"""Retain capability publications and withdrawals through service outages."""
import json
from pathlib import Path
from outbox import command
from support import Service
from terminal_reconnect import restart, stop


def main():
    with Service() as service:
        service.call({"op": "create_channel", "channel": {"name": "review-team", "members": ["a", "b"]}})
        reports = [
            {"op": "publish_capabilities", "identity": "cap-a", "kind": "participant", "name": "a", "capabilities": ["review", "rust"]},
            {"op": "publish_capabilities", "identity": "cap-team", "kind": "group", "name": "review-team", "capabilities": ["review"]},
        ]
        directory = Path(service.directory.name)
        assert command("outbox-stage", directory / "invalid", service.address, json.dumps(dict(reports[0], capabilities=["x", "x"]))).returncode != 0
        assert not (directory / "invalid").exists()
        stop(service)
        paths = []
        for i, report in enumerate(reports):
            path = directory / f"cap-{i}.json"
            result = command("outbox-stage", path, service.address, json.dumps(report))
            assert result.returncode == 0, result.stderr
            paths.append((path, path.read_bytes()))
        assert command("outbox-send", paths[0][0]).returncode != 0
        restart(service)
        for path, original in paths:
            result = command("outbox-send", path)
            assert result.returncode == 0, result.stderr
            receipt = json.loads(result.stdout)
            assert receipt["state"] == "accepted"
            assert json.loads(command("outbox-send", path).stdout) == receipt
            assert path.read_bytes() == original
        found = service.call({"op": "discover_capabilities", "capability": "review"})["matches"]
        assert {(item["kind"], item["name"]) for item in found} == {("participant", "a"), ("group", "review-team")}
        withdrawal = dict(reports[0], identity="cap-a-withdraw", capabilities=[])
        withdrawal_path = directory / "withdraw.json"
        assert command("outbox-stage", withdrawal_path, service.address, json.dumps(withdrawal)).returncode == 0
        assert command("outbox-send", withdrawal_path).returncode == 0
        assert command("outbox-send", paths[0][0]).returncode == 0
        found = service.call({"op": "discover_capabilities", "capability": "review"})["matches"]
        assert [(item["kind"], item["name"]) for item in found] == [("group", "review-team")]
    print("Retained capability reports recover without reviving withdrawn declarations")


if __name__ == "__main__":
    main()
