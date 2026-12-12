#!/usr/bin/env python3
"""Compare a pre-supersession binary with the current client and service."""
import json
import socket
import subprocess
import sys
import tempfile
import time
from pathlib import Path


def main(old: str, new: str):
    with tempfile.TemporaryDirectory(prefix="aviary-supersession-compat-") as directory:
        root = Path(directory)
        def start(binary, name):
            with socket.socket() as sock:
                sock.bind(("127.0.0.1", 0))
                port = sock.getsockname()[1]
            address = f"127.0.0.1:{port}"
            db = root / f"{name}.sqlite"
            process = subprocess.Popen([binary, "serve", str(db), address], stderr=subprocess.PIPE, text=True)
            for _ in range(100):
                if process.poll() is not None:
                    raise AssertionError(process.stderr.read())
                try:
                    with socket.create_connection(("127.0.0.1", port), timeout=.1):
                        return process, address, db
                except OSError:
                    time.sleep(.05)
            raise AssertionError("service did not start")
        def call(binary, address, operation):
            result = subprocess.run([binary, "call", address, json.dumps(operation)], text=True, capture_output=True, timeout=10, check=True)
            return json.loads(result.stdout)
        process, address, db = start(new, "new")
        try:
            call(new, address, {"op": "create_channel", "channel": {"name": "all", "members": ["operator", "agent"]}})
            decision = call(new, address, {"op": "submit", "request": {"identity": "compat-decision", "agent": "agent", "question": "Question", "options": []}})["id"]
            call(new, address, {"op": "supersede_decision", "identity": "compat-supersede", "decision_id": decision, "recipient": "agent", "body": "Proceed"})
            legacy = subprocess.run([old, "wait", address, str(decision)], text=True, capture_output=True, timeout=10)
            assert legacy.returncode != 0 and "decision superseded" in legacy.stderr, legacy
        finally:
            process.terminate(); process.wait(timeout=5)
        incompatible = subprocess.run([old, "serve", str(db), "127.0.0.1:0"], text=True, capture_output=True, timeout=10)
        assert incompatible.returncode != 0 and "newer than supported" in incompatible.stderr, incompatible
        process, address, _ = start(old, "old")
        try:
            decision = call(old, address, {"op": "submit", "request": {"identity": "old-decision", "agent": "agent", "question": "Question", "options": []}})["id"]
            call(old, address, {"op": "answer_custom", "id": decision, "value": "done"})
            result = subprocess.run([new, "wait", address, str(decision)], text=True, capture_output=True, timeout=10, check=True)
            assert json.loads(result.stdout)["answer"]["value"] == "done"
        finally:
            process.terminate(); process.wait(timeout=5)
    print("Legacy wait rejects supersession; upgraded wait handles old service; old service rejects the upgraded schema")


if __name__ == "__main__":
    if len(sys.argv) != 3:
        raise SystemExit("usage: supersession_compat.py OLD_BINARY NEW_BINARY")
    main(str(Path(sys.argv[1]).resolve()), str(Path(sys.argv[2]).resolve()))
