#!/usr/bin/env python3
"""Upgrade a real schema-1 service store; AVIARY_V1_BINARY selects the old build."""
import json
import os
from pathlib import Path
import socket
import sqlite3
import subprocess
import tempfile
import time

from support import BINARY


def main():
    old_binary = Path(os.environ["AVIARY_V1_BINARY"]).resolve(strict=True)
    with tempfile.TemporaryDirectory(prefix="aviary-v1-upgrade-") as directory:
        database = Path(directory) / "state.sqlite"
        with socket.socket() as port:
            port.bind(("127.0.0.1", 0))
            address = f"127.0.0.1:{port.getsockname()[1]}"

        def start(binary):
            process = subprocess.Popen([str(binary), "serve", str(database), address], stderr=subprocess.PIPE)
            deadline = time.monotonic() + 8
            while time.monotonic() < deadline:
                if process.poll() is not None:
                    raise RuntimeError(process.stderr.read().decode())
                try:
                    with socket.create_connection(("127.0.0.1", int(address.rsplit(":", 1)[1])), timeout=.1):
                        return process
                except OSError:
                    time.sleep(.02)
            process.kill()
            process.wait()
            raise TimeoutError("service did not start")

        def call(binary, operation):
            result = subprocess.run([str(binary), "call", address, json.dumps(operation)], text=True,
                                    capture_output=True, timeout=10, check=True)
            return json.loads(result.stdout)

        def stop(process):
            process.terminate()
            process.wait(timeout=10)
            assert process.returncode == 0

        decision = {"op": "submit", "request": {"identity": "upgrade-decision", "agent": "alpha", "question": "Retain?", "options": ["Yes"], "activity": "ticket-42"}}
        channel = {"op": "create_channel", "channel": {"name": "team", "members": ["alpha", "beta"]}}
        message = {"op": "send_message", "message": {"identity": "upgrade-message", "channel": "team", "sender": "alpha", "target": {"kind": "participant", "name": "beta"}, "body": "Original request", "expects_reply": True, "activity": "ticket-42"}}
        notice = {"op": "submit_notice", "notice": {"identity": "upgrade-notice", "agent": "alpha", "work": "Old work", "result": "Done", "activity": "ticket-42"}}
        old = start(old_binary)
        try:
            decision_result = call(old_binary, decision)
            pending = call(old_binary, {"op": "submit", "request": {"identity": "upgrade-pending", "agent": "alpha", "question": "Later?", "options": []}})["id"]
            call(old_binary, {"op": "set_importance", "id": pending, "importance": 4})
            call(old_binary, {"op": "defer_decision", "id": pending, "identity": "upgrade-deferral"})
            call(old_binary, channel)
            message_result = call(old_binary, message)
            reply = {"op": "reply_message", "reply": {"identity": "upgrade-reply", "request_id": message_result["id"], "sender": "beta", "body": "Old response"}}
            reply_result = call(old_binary, reply)
            notice_result = call(old_binary, notice)
            call(old_binary, {"op": "answer", "id": decision_result["id"], "index": 0})
        finally:
            stop(old)
        tables = ["requests", "submission_keys", "channels", "messages", "message_recipients", "message_responses", "completion_notices", "request_attention", "decision_queue_clock", "decision_queue_positions", "decision_events"]
        with sqlite3.connect(database) as db:
            assert db.execute("PRAGMA user_version").fetchone()[0] == 1
            present = {row[0] for row in db.execute("SELECT name FROM sqlite_master WHERE type='table' AND name NOT LIKE 'sqlite_%'")}
            assert present == set(tables), present
            columns = {table: [row[1] for row in db.execute(f'PRAGMA table_info("{table}")')] for table in tables}
            before = {table: sorted(db.execute(f'SELECT * FROM "{table}"').fetchall(), key=repr) for table in tables}
        current = start(BINARY)
        try:
            assert call(BINARY, decision) == decision_result
            assert call(BINARY, message)["id"] == message_result["id"]
            upgraded_reply = call(BINARY, reply)
            assert {key: upgraded_reply[key] for key in reply_result} == reply_result
            assert upgraded_reply["audience_size"] == 1
            assert call(BINARY, notice) == notice_result
            assert call(BINARY, {"op": "get", "id": decision_result["id"]})["answer"]["value"] == "Yes"
            assert call(BINARY, {"op": "decision_events", "agent": "alpha"})["events"][0]["request_id"] == pending
            assert call(BINARY, {"op": "get_message_response", "id": message_result["id"]})["response"]["message"]["body"] == "Old response"
            with sqlite3.connect(database) as db:
                assert db.execute("PRAGMA user_version").fetchone()[0] > 1
                for table in tables:
                    selected = ", ".join('"' + column + '"' for column in columns[table])
                    expected = before[table]
                    if table == "channels":
                        expected = sorted(expected + [("all", '["operator"]')], key=repr)
                    assert sorted(db.execute(f'SELECT {selected} FROM "{table}"').fetchall(), key=repr) == expected, table
        finally:
            stop(current)
    print("Real schema-1 decision, channel, message, reply, notice and retry identities survived upgrade")


if __name__ == "__main__":
    main()
