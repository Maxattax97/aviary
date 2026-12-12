#!/usr/bin/env python3
"""Verify per-recipient message lifecycle and restart discovery."""
import sqlite3
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from support import Service, remove_post_v9_schema
from terminal_reconnect import restart, stop


def main():
    with Service() as service:
        service.call({"op": "create_channel", "channel": {"name": "team", "members": ["sender", "a", "b"]}})
        message = service.call({"op": "send_message", "message": {"identity": "state-message", "channel": "team",
            "sender": "sender", "target": {"kind": "group"}, "body": "Do work"}})["id"]
        def get(participant):
            return service.call({"op": "message_state", "id": message, "participant": participant})["state"]
        def set_state(participant, state):
            return service.call({"op": "set_message_state", "id": message, "participant": participant, "state": state})["state"]
        assert get("a") == get("b") == "unread"
        assert set_state("a", "read") == "read"
        assert set_state("a", "read") == "read"
        assert get("b") == "unread"
        assert service.run({"op": "set_message_state", "id": message, "participant": "sender", "state": "handled"}).returncode != 0
        assert service.call({"op": "pending_inbox_page", "participant": "a"})["messages"][0]["state"] == "read"
        other = service.call({"op": "pending_inbox_page", "participant": "a", "include_seen": True})["messages"][0]
        assert "operator_seen" not in other
        stop(service)
        restart(service)
        assert get("a") == "read" and get("b") == "unread"
        assert set_state("a", "handled") == "handled"
        assert set_state("a", "read") == "handled"
        assert service.call({"op": "pending_inbox_page", "participant": "a"})["messages"] == []
        assert service.call({"op": "pending_inbox_page", "participant": "b"})["messages"][0]["id"] == message
        stop(service)
        restart(service)
        assert get("a") == "handled" and get("b") == "unread"
        with ThreadPoolExecutor(max_workers=2) as executor:
            results = list(executor.map(lambda state: set_state("b", state), ["read", "handled"]))
        assert all(state in ("read", "handled") for state in results)
        assert get("b") == "handled"
    with Service() as service:
        service.call({"op": "create_channel", "channel": {"name": "team", "members": ["sender", "a"]}})
        message = service.call({"op": "send_message", "message": {"identity": "legacy-state", "channel": "team", "sender": "sender", "target": {"kind": "participant", "name": "a"}, "body": "old"}})["id"]
        stop(service)
        with sqlite3.connect(Path(service.directory.name) / "state.sqlite") as db:
            remove_post_v9_schema(db)
            db.execute("DROP TABLE work_claims")
            db.execute("DROP TABLE work_item_policy")
            db.execute("DROP TABLE work_settings")
            db.execute("DROP TABLE message_followups")
            db.execute("DROP TABLE message_handlings")
            db.execute("DROP TABLE message_recipient_state")
            db.execute("PRAGMA user_version = 5")
        restart(service)
        assert service.call({"op": "message_state", "id": message, "participant": "a"})["state"] == "unread"
        assert service.call({"op": "pending_inbox_page", "participant": "a"})["messages"][0]["message"]["body"] == "old"
    print("Recipient state transitions, discovery, retries and schema upgrade passed")


if __name__ == "__main__":
    main()
