#!/usr/bin/env python3
"""Exercise atomic handling, optional replies, retry and history."""
import sqlite3
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from support import Service, remove_post_v9_schema
from terminal_reconnect import restart, stop
from zeromq_interop import Dealer


def main():
    with Service() as service:
        service.call({"op": "create_channel", "channel": {"name": "team", "members": ["sender", "a", "b"]}})
        def send(identity, target, expects_reply=False):
            return service.call({"op": "send_message", "message": {"identity": identity, "channel": "team", "sender": "sender",
                "target": target, "body": identity, "expects_reply": expects_reply}})["id"]
        group = send("group-handle", {"kind": "group"})
        plain = {"op": "handle_message", "identity": "handle-a", "id": group, "participant": "a"}
        assert service.call(plain)["reply_id"] is None
        assert service.call(plain)["state"] == "handled"
        assert service.call({"op": "message_state", "id": group, "participant": "b"})["state"] == "unread"
        group_reply = {"op": "handle_message", "identity": "handle-b", "id": group, "participant": "b", "reply": "Group work done"}
        dealer = Dealer(service.address)
        try:
            dealer.send("unread-receipt", group_reply, version=2)
            service.wait_for(lambda: service.call({"op": "message_state", "id": group, "participant": "b"})["state"] == "handled", "handling commit")
            # Close without receiving the reply: the client has an unknown outcome.
        finally:
            dealer.close()
        receipt = service.call(group_reply)
        assert receipt["state"] == "handled" and receipt["reply_id"] > 0
        assert service.call(group_reply) == receipt
        assert service.run(dict(group_reply, reply="different")).returncode != 0
        assert service.run(dict(group_reply, identity="second-handling")).returncode != 0
        history = service.call({"op": "history_page", "kind": "message", "id": group, "section": "messages"})["messages"]
        assert [(item["id"], item["reply_to"]) for item in history] == [(group, None), (receipt["reply_id"], group)]
        reverse = service.call({"op": "history", "kind": "message", "id": receipt["reply_id"]})["messages"]
        assert [item["id"] for item in reverse] == [group, receipt["reply_id"]]
        inbox = service.call({"op": "inbox", "participant": "sender"})["messages"]
        assert [item["message"]["body"] for item in inbox] == ["Group work done"]

        multi = send("group-multi-reply", {"kind": "group"})
        for participant in ("a", "b"):
            service.call({"op": "handle_message", "identity": f"handle-multi-{participant}", "id": multi,
                          "participant": participant, "reply": f"done by {participant}"})
        linked = service.call({"op": "history", "kind": "message", "id": multi})["messages"]
        assert len(linked) == 3 and [item["reply_to"] for item in linked] == [None, multi, multi]

        raced = send("handling-race", {"kind": "participant", "name": "a"})
        actions = [{"op": "handle_message", "identity": f"race-{i}", "id": raced,
                    "participant": "a", "reply": f"race answer {i}"} for i in range(2)]
        with ThreadPoolExecutor(max_workers=2) as executor:
            results = list(executor.map(service.run, actions))
        assert sum(result.returncode == 0 for result in results) == 1
        linked = service.call({"op": "history", "kind": "message", "id": raced})["messages"]
        assert len(linked) == 2 and linked[1]["reply_to"] == raced

        direct = send("direct-handle", {"kind": "participant", "name": "a"}, True)
        direct_action = {"op": "handle_message", "identity": "handle-direct", "id": direct, "participant": "a", "reply": "Direct done"}
        direct_receipt = service.call(direct_action)
        assert service.call({"op": "get_message_response", "id": direct})["response"]["id"] == direct_receipt["reply_id"]

        failed = send("rollback-handle", {"kind": "participant", "name": "a"})
        action = {"op": "handle_message", "identity": "handle-rollback", "id": failed, "participant": "a", "reply": "retry safely"}
        with sqlite3.connect(Path(service.directory.name) / "state.sqlite") as db:
            db.execute("CREATE TRIGGER reject_handling BEFORE INSERT ON message_handlings BEGIN SELECT RAISE(ABORT, 'forced failure'); END")
        assert service.run(action).returncode != 0
        assert service.call({"op": "message_state", "id": failed, "participant": "a"})["state"] == "unread"
        assert all(item["message"]["body"] != "retry safely" for item in service.call({"op": "inbox", "participant": "sender"})["messages"])
        with sqlite3.connect(Path(service.directory.name) / "state.sqlite") as db:
            db.execute("DROP TRIGGER reject_handling")
        fixed = service.call(action)
        stop(service)
        restart(service)
        assert service.call(action) == fixed
        assert service.call(group_reply) == receipt
        assert service.call(direct_action) == direct_receipt
    with Service() as service:
        service.call({"op": "create_channel", "channel": {"name": "team", "members": ["sender", "a"]}})
        message = service.call({"op": "send_message", "message": {"identity": "old-message", "channel": "team", "sender": "sender", "target": {"kind": "participant", "name": "a"}, "body": "old"}})["id"]
        service.call({"op": "set_message_state", "id": message, "participant": "a", "state": "read"})
        stop(service)
        with sqlite3.connect(Path(service.directory.name) / "state.sqlite") as db:
            remove_post_v9_schema(db)
            db.execute("DROP TABLE work_claims")
            db.execute("DROP TABLE work_item_policy")
            db.execute("DROP TABLE work_settings")
            db.execute("DROP TABLE message_followups")
            db.execute("DROP TABLE message_handlings")
            db.execute("PRAGMA user_version = 6")
        restart(service)
        assert service.call({"op": "message_state", "id": message, "participant": "a"})["state"] == "read"
        assert service.call({"op": "handle_message", "identity": "old-handle", "id": message, "participant": "a"})["state"] == "handled"
    print("Atomic handling, group and direct replies, lost receipt, rollback and restart passed")


if __name__ == "__main__":
    main()
