#!/usr/bin/env python3
"""Record recipient-state transitions without fabricating old event times."""
from pathlib import Path
import sqlite3
from support import Service, Terminal, remove_post_v24_schema
from terminal_reconnect import stop, restart


def main():
    with Service() as service:
        service.call({"op": "create_channel", "channel": {"name": "team", "members": ["a", "b", "c", "operator"]}})
        message = service.call({"op": "send_message", "message": {"identity": "timeline-recipient", "channel": "team", "sender": "a", "target": {"kind": "group"}, "body": "Review"}})["id"]
        def mark(who, state):
            return service.call({"op": "set_message_state", "id": message, "participant": who, "state": state})
        mark("b", "read")
        mark("c", "handled")
        mark("b", "handled")
        mark("b", "read")  # State does not move backward or create an event.
        handling = {"op": "handle_message", "identity": "timeline-handle", "id": message, "participant": "operator", "reply": "Done"}
        handled = service.call(handling)
        assert service.call(handling) == handled
        # Force equal timestamps to verify durable sequence breaks ties.
        with sqlite3.connect(Path(service.directory.name) / "state.sqlite") as db:
            db.execute("UPDATE timeline_records SET recorded_at=123 WHERE kind='message' AND record_id=?", (message,))
        action = {"op": "activity_timeline_page", "kind": "message", "id": message, "include_transitions": True, "include_corrections": True}
        old = service.call(action)
        assert "includes_recipient_states" not in old
        assert not any(item["event_type"].startswith("recipient_") for item in old["items"])
        timeline = service.call(dict(action, include_recipient_states=True))
        assert timeline["includes_recipient_states"] is True
        states = [(item["event_type"], item["record"]["recipient_state"]["participant"]) for item in timeline["items"] if item["event_type"].startswith("recipient_")]
        assert states == [("recipient_read", "b"), ("recipient_handled", "c"), ("recipient_handled", "b"), ("recipient_handled", "operator")]
        assert service.run({"op": "activity_timeline_page", "kind": "message", "id": message, "include_recipient_states": True}).returncode != 0
        with Terminal(service) as terminal:
            terminal.expect("No decisions")
            terminal.send(f"gm{message}\r")
            terminal.expect("History | decisions")
            terminal.send("5")
            terminal.expect("History | timeline")
            terminal.send("]" * 35)
            terminal.expect("operator recorded as handled")
            terminal.expect("Recipient state is a participant claim")
            terminal.send("q")
            terminal.expect("No decisions")
            terminal.quit()
        stop(service)
        restart(service)
        assert service.call(dict(action, include_recipient_states=True))["items"] == timeline["items"]
        assert service.call(handling) == handled
    with Service() as service:
        service.call({"op": "create_channel", "channel": {"name": "team", "members": ["a", "b"]}})
        message = service.call({"op": "send_message", "message": {"identity": "recipient-rollback", "channel": "team", "sender": "a", "target": {"kind": "participant", "name": "b"}, "body": "Review"}})["id"]
        with sqlite3.connect(Path(service.directory.name) / "state.sqlite") as db:
            db.execute("CREATE TRIGGER reject_recipient_event BEFORE INSERT ON timeline_records WHEN NEW.event_type LIKE 'recipient_%' BEGIN SELECT RAISE(ABORT, 'injected timeline failure'); END")
        assert service.run({"op": "set_message_state", "id": message, "participant": "b", "state": "read"}).returncode != 0
        assert service.call({"op": "message_state", "id": message, "participant": "b"})["state"] == "unread"
        with sqlite3.connect(Path(service.directory.name) / "state.sqlite") as db:
            db.execute("DROP TRIGGER reject_recipient_event")
        service.call({"op": "set_message_state", "id": message, "participant": "b", "state": "read"})
        with sqlite3.connect(Path(service.directory.name) / "state.sqlite") as db:
            db.execute("CREATE TRIGGER reject_recipient_update BEFORE INSERT ON timeline_records WHEN NEW.event_type='recipient_handled' BEGIN SELECT RAISE(ABORT, 'injected update failure'); END")
        assert service.run({"op": "set_message_state", "id": message, "participant": "b", "state": "handled"}).returncode != 0
        assert service.call({"op": "message_state", "id": message, "participant": "b"})["state"] == "read"
        with sqlite3.connect(Path(service.directory.name) / "state.sqlite") as db:
            db.execute("DROP TRIGGER reject_recipient_update")
        reply_message = service.call({"op": "send_message", "message": {"identity": "recipient-rollback-reply", "channel": "team", "sender": "a", "target": {"kind": "participant", "name": "b"}, "body": "Reply"}})["id"]
        action_with_reply = {"op": "handle_message", "identity": "recipient-handle-retry", "id": reply_message, "participant": "b", "reply": "Done"}
        with sqlite3.connect(Path(service.directory.name) / "state.sqlite") as db:
            db.execute("CREATE TRIGGER reject_handling_event BEFORE INSERT ON timeline_records WHEN NEW.event_type='recipient_handled' BEGIN SELECT RAISE(ABORT, 'injected handling failure'); END")
        assert service.run(action_with_reply).returncode != 0
        assert service.call({"op": "message_state", "id": reply_message, "participant": "b"})["state"] == "unread"
        assert service.call({"op": "inbox_page", "participant": "a", "offset": 0})["messages"] == []
        with sqlite3.connect(Path(service.directory.name) / "state.sqlite") as db:
            db.execute("DROP TRIGGER reject_handling_event")
        accepted = service.call(action_with_reply)
        assert accepted["reply_id"] > 0 and service.call(action_with_reply) == accepted
        assert len(service.call({"op": "inbox_page", "participant": "a", "offset": 0})["messages"]) == 1
        decision = service.call({"op": "submit", "request": {"identity": "recipient-migration-decision", "agent": "a", "question": "Proceed?", "options": []}})["id"]
        service.call({"op": "answer_custom", "id": decision, "value": "Yes"})
        correction = service.call({"op": "submit_correction", "identity": "recipient-migration-correction", "decision_id": decision, "text": "Updated"})["id"]
        service.call({"op": "acknowledge_correction", "identity": "recipient-migration-ack", "id": correction, "participant": "a"})
        stop(service)
        # Recreate schema 23 with the old trigger definitions to model a pre-upgrade store.
        with sqlite3.connect(Path(service.directory.name) / "state.sqlite") as db:
            preserved = list(db.execute("SELECT sequence,kind,record_id,recorded_at,event_type,event_ref,event_payload FROM timeline_records WHERE event_type NOT LIKE 'recipient_%' ORDER BY sequence"))
            triggers = dict(db.execute("SELECT name, sql FROM sqlite_master WHERE type='trigger' AND name LIKE 'timeline_%'"))
            for name in triggers:
                db.execute(f'DROP TRIGGER "{name}"')
            db.execute("ALTER TABLE timeline_records RENAME TO timeline_records_v24")
            db.execute("CREATE TABLE timeline_records (sequence INTEGER PRIMARY KEY, kind TEXT NOT NULL CHECK(kind IN ('decision','message','notice')), record_id INTEGER NOT NULL, recorded_at INTEGER, event_type TEXT NOT NULL CHECK(event_type IN ('created','answered','superseded','dismissed','correction_created','correction_acknowledged')), event_ref INTEGER NOT NULL DEFAULT 0, event_payload TEXT, UNIQUE(kind,record_id,event_type,event_ref))")
            db.execute("INSERT INTO timeline_records(sequence,kind,record_id,recorded_at,event_type,event_ref,event_payload) SELECT sequence,kind,record_id,recorded_at,event_type,event_ref,event_payload FROM timeline_records_v24 WHERE event_type NOT LIKE 'recipient_%'")
            db.execute("DROP TABLE timeline_records_v24")
            for name, sql in triggers.items():
                if name not in ("timeline_recipient_insert", "timeline_recipient_update"): db.execute(sql)
            remove_post_v24_schema(db)
            db.execute("PRAGMA user_version=23")
        restart(service)
        with sqlite3.connect(Path(service.directory.name) / "state.sqlite") as db:
            assert list(db.execute("SELECT sequence,kind,record_id,recorded_at,event_type,event_ref,event_payload FROM timeline_records ORDER BY sequence")) == preserved
        assert service.call({"op": "message_state", "id": message, "participant": "b"})["state"] == "read"
        action = {"op": "activity_timeline_page", "kind": "message", "id": message, "include_transitions": True, "include_recipient_states": True}
        before = service.call(action)
        assert [item["event_type"] for item in before["items"]] == ["created"]
        service.call({"op": "set_message_state", "id": message, "participant": "b", "state": "handled"})
        after = service.call(action)
        assert [item["event_type"] for item in after["items"]] == ["created", "recipient_handled"]
    with Service() as service:
        members = ["sender", 'recipient "🌱"'] + [f"recipient-{n}" for n in range(1, 105)]
        service.call({"op": "create_channel", "channel": {"name": "many", "members": members}})
        message = service.call({"op": "send_message", "message": {"identity": "recipient-pages", "channel": "many", "sender": "sender", "target": {"kind": "group"}, "body": "Review"}})["id"]
        for participant in members[1:]:
            service.call({"op": "set_message_state", "id": message, "participant": participant, "state": "handled"})
        query = {"op": "activity_timeline_page", "kind": "message", "id": message, "include_transitions": True, "include_recipient_states": True}
        first = service.call(query)
        second = service.call(dict(query, offset=first["next_offset"]))
        items = first["items"] + second["items"]
        assert len(first["items"]) == 100 and len(second["items"]) == 6 and second["next_offset"] is None
        assert len({item["sequence"] for item in items}) == 106
        assert {item["record"]["recipient_state"]["participant"] for item in items if item["event_type"] == "recipient_handled"} == set(members[1:])
    print("Recipient timeline records durable claims, rollback, retry and schema-23 migration")


if __name__ == "__main__":
    main()
