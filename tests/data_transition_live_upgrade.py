#!/usr/bin/env python3
"""Exercise the documented backup, then upgrade the same copy via the service.

Pass --offline-only to validate fixture creation and the documented backup when
loopback is unavailable; that mode does not establish live upgrade acceptance.
"""
import argparse
import json
import os
import re
import shlex
import socket
import sqlite3
import subprocess
import tempfile
import time
from pathlib import Path

from support import BINARY


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--binary", type=Path, default=BINARY)
    parser.add_argument("--offline-only", action="store_true")
    args = parser.parse_args()
    binary = args.binary.resolve(strict=True)
    with tempfile.TemporaryDirectory(prefix="aviary-transition-live-") as directory:
        root = Path(directory)
        env = {**os.environ, "PATH": f"{binary.parent}:{os.environ.get('PATH', '')}",
               "XDG_DATA_HOME": str(root / "data"), "XDG_STATE_HOME": str(root / "state")}
        source = root / "legacy source.sqlite"
        decision = json.dumps({"identity": "upgrade-decision", "agent": "agent-a",
                               "question": "Retained decision?", "options": ["Yes"]})
        notice = json.dumps({"identity": "upgrade-notice", "agent": "agent-a",
                             "work": "Existing work", "result": "done"})
        with sqlite3.connect(source) as db:
            db.execute("CREATE TABLE requests (id INTEGER PRIMARY KEY, identity TEXT NOT NULL UNIQUE, payload TEXT NOT NULL, answer TEXT)")
            db.execute("CREATE TABLE completion_notices (id INTEGER PRIMARY KEY, identity TEXT NOT NULL UNIQUE, payload TEXT NOT NULL, dismissed INTEGER NOT NULL DEFAULT 0)")
            db.execute("INSERT INTO requests VALUES (7,?,?,NULL)", ("upgrade-decision", decision))
            db.execute("INSERT INTO completion_notices VALUES (3,?,?,0)", ("upgrade-notice", notice))
        source_bytes = source.read_bytes()
        guide = subprocess.check_output([str(binary), "data-transition"], cwd=root, env=env, text=True)
        blocks = re.findall(r"```sh\n(.*?)\n```", guide, re.DOTALL)
        assert len(blocks) == 1
        command = blocks[0].replace("/absolute/path/to/aviary.sqlite", shlex.quote(str(source)))
        subprocess.run(["/bin/sh", "-eu", "-c", command], cwd=root, env=env, check=True, capture_output=True, text=True)
        paths = json.loads(subprocess.check_output([str(binary), "paths"], cwd=root, env=env, text=True))
        destination = Path(paths["database"])
        with sqlite3.connect(destination) as copied:
            assert copied.execute("PRAGMA user_version").fetchone() == (0,)
            assert copied.execute("SELECT id,identity,payload,answer FROM requests").fetchall() == [(7, "upgrade-decision", decision, None)]
            assert copied.execute("SELECT id,identity,payload,dismissed FROM completion_notices").fetchall() == [(3, "upgrade-notice", notice, 0)]
        assert source.read_bytes() == source_bytes
        if args.offline_only:
            print("Documented backup fixture passed; live service upgrade not run")
            return
        with socket.socket() as sock:
            sock.bind(("127.0.0.1", 0))
            port = sock.getsockname()[1]
        address = f"127.0.0.1:{port}"
        service = subprocess.Popen([str(binary), "serve", str(destination), address], cwd=root,
                                   env=env, stdout=subprocess.DEVNULL, stderr=subprocess.PIPE, text=True)
        try:
            deadline = time.monotonic() + 10
            while True:
                if service.poll() is not None:
                    raise RuntimeError(f"Service exited before listening: {service.stderr.read()}")
                try:
                    with socket.create_connection(("127.0.0.1", port), timeout=0.1):
                        break
                except OSError:
                    if time.monotonic() >= deadline:
                        raise TimeoutError("Service did not start")
                    time.sleep(0.05)
            def call(operation):
                result = subprocess.run([str(binary), "call", address, json.dumps(operation)],
                                        cwd=root, env=env, text=True, capture_output=True, timeout=15, check=True)
                return json.loads(result.stdout)
            requests = call({"op": "list"})["requests"]
            answer = call({"op": "get", "id": 7})
            notices = call({"op": "notices_page", "offset": 0})["notices"]
            assert len(requests) == 1 and requests[0]["id"] == 7
            assert requests[0]["request"]["identity"] == "upgrade-decision"
            assert requests[0]["request"]["question"] == "Retained decision?"
            assert answer["id"] == 7 and answer["answer"] is None
            assert len(notices) == 1 and notices[0]["id"] == 3
            assert notices[0]["notice"]["identity"] == "upgrade-notice"
            assert notices[0]["notice"]["result"] == "done"
            assert source.read_bytes() == source_bytes
        finally:
            if service.poll() is None:
                service.terminate()
            service.wait(timeout=10)
            service.stderr.close()
        print("Documented backup and live service upgrade retained both records")


if __name__ == "__main__":
    main()
