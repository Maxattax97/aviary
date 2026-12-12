#!/usr/bin/env python3
"""Demonstrate the independent reference operator client against the service."""
import json
from pathlib import Path
import subprocess
import sys
from support import Service

CLIENT = Path(__file__).resolve().parent.parent / "examples" / "operator_client.py"


def invoke(address, *args):
    return subprocess.run([sys.executable, str(CLIENT), address, *map(str, args)], capture_output=True, text=True, timeout=15)


def main():
    with Service() as service:
        request = {"identity": "reference-operator", "agent": "requester", "question": "Publish?", "options": ["Wait", "Publish"], "context": "Review was completed", "reason": "Ready", "recommendation": 1}
        request_id = service.call({"op": "submit", "request": request})["id"]
        listed = invoke(service.address, "list")
        assert listed.returncode == 0, listed.stderr
        assert request_id in [item["id"] for item in json.loads(listed.stdout)["requests"]]
        inspected = invoke(service.address, "inspect", request_id)
        assert inspected.returncode == 0, inspected.stderr
        shown = json.loads(inspected.stdout)["request"]
        assert shown["context"] == request["context"] and shown["options"] == request["options"]
        answered = invoke(service.address, "answer", request_id, 1)
        assert answered.returncode == 0, answered.stderr
        assert service.call({"op": "get", "id": request_id})["answer"]["value"] == "Publish"
        assert invoke(service.address, "answer", request_id, 0).returncode != 0
        assert service.call({"op": "get", "id": request_id})["answer"]["value"] == "Publish"
    print("Independent operator client listed, inspected and answered a decision")


if __name__ == "__main__":
    main()
