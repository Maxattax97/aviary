#!/usr/bin/env python3
"""Test durable answer and dismissal events and old-client timeline compatibility."""
import sqlite3
from pathlib import Path
from support import Service, Terminal, remove_post_v24_schema
from terminal_reconnect import restart, stop


def main():
    with Service() as service:
        decision = service.call({"op": "submit", "request": {"identity": "event-d", "agent": "a", "question": "Proceed?", "options": [], "activity": "events"}})["id"]
        notice = service.call({"op": "submit_notice", "notice": {"identity": "event-n", "agent": "b", "work": "Build", "result": "Done", "activity": "events"}})["id"]
        service.call({"op": "answer_custom", "id": decision, "value": "Continue"})
        service.call({"op": "dismiss_notice", "id": notice})
        service.call({"op": "dismiss_notice", "id": notice})
        with sqlite3.connect(Path(service.directory.name) / "state.sqlite") as db:
            db.execute("UPDATE timeline_records SET recorded_at=123")
        action = {"op": "activity_timeline_page", "kind": "decision", "id": decision}
        legacy = service.call(action)
        assert "includes_transitions" not in legacy and len(legacy["items"]) == 2
        assert all("event_type" not in item for item in legacy["items"])
        timeline = service.call(dict(action, include_transitions=True))
        assert timeline["includes_transitions"] is True
        assert [item["event_type"] for item in timeline["items"]] == ["created", "created", "answered", "dismissed"]
        assert timeline["items"][2]["record"]["answer"]["value"] == "Continue"
        assert timeline["items"][3]["record"]["dismissed"] is True
        assert len({item["sequence"] for item in timeline["items"]}) == 4
        with Terminal(service) as terminal:
            terminal.expect("No decisions")
            terminal.send(f"gd{decision}\r")
            terminal.expect("History | decisions")
            terminal.send("5")
            terminal.expect("History | timeline")
            terminal.send("]" * 20)
            terminal.expect("Decision #" + str(decision) + " answered: Continue")
            terminal.expect("Notice #" + str(notice) + " dismissed")
            terminal.send("q")
            terminal.expect("No decisions")
            terminal.quit()
        stop(service)
        restart(service)
        assert service.call(dict(action, include_transitions=True))["items"] == timeline["items"]
    with Service() as service:
        service.call({"op": "create_channel", "channel": {"name": "all", "members": ["operator", "a"]}})
        decision = service.call({"op": "submit", "request": {"identity": "event-supersede", "agent": "a", "question": "Replace?", "options": []}})["id"]
        message = service.call({"op": "supersede_decision", "identity": "event-replacement", "decision_id": decision, "recipient": "a", "body": "New request"})["id"]
        events = service.call({"op": "activity_timeline_page", "kind": "decision", "id": decision, "include_transitions": True})["items"]
        assert [item["event_type"] for item in events] == ["created", "created", "superseded"]
        assert events[-1]["record"]["answer"]["message_id"] == message
        with Terminal(service) as terminal:
            terminal.expect("No decisions")
            terminal.send(f"gd{decision}\r")
            terminal.expect("History | decisions")
            terminal.send("5")
            terminal.expect("History | timeline")
            terminal.send("]" * 20)
            terminal.expect(f"Decision #{decision} superseded by message #{message}")
            terminal.send("q")
            terminal.expect("No decisions")
            terminal.quit()
    with Service() as service:
        decision = service.call({"op": "submit", "request": {"identity": "event-fail", "agent": "a", "question": "Safe?", "options": []}})["id"]
        with sqlite3.connect(Path(service.directory.name) / "state.sqlite") as db:
            db.execute("CREATE TRIGGER reject_outcome BEFORE INSERT ON timeline_records WHEN NEW.event_type='answered' BEGIN SELECT RAISE(ABORT, 'injected outcome failure'); END")
        operation = {"op": "answer_custom", "id": decision, "value": "Yes"}
        assert service.run(operation).returncode != 0
        assert service.call({"op": "get", "id": decision})["answer"] is None
        with sqlite3.connect(Path(service.directory.name) / "state.sqlite") as db:
            db.execute("DROP TRIGGER reject_outcome")
        service.call(operation)
        events = service.call({"op": "activity_timeline_page", "kind": "decision", "id": decision, "include_transitions": True})["items"]
        assert [item["event_type"] for item in events] == ["created", "answered"]
    with Service() as service:
        old = service.call({"op": "submit", "request": {"identity": "pre-v22", "agent": "a", "question": "Old answer", "options": []}})["id"]
        service.call({"op": "answer_custom", "id": old, "value": "Earlier"})
        stop(service)
        with sqlite3.connect(Path(service.directory.name) / "state.sqlite") as db:
            for trigger in ("timeline_decision", "timeline_message", "timeline_notice", "timeline_answer", "timeline_dismiss", "timeline_correction", "timeline_correction_ack", "timeline_recipient_insert", "timeline_recipient_update"):
                db.execute(f"DROP TRIGGER {trigger}")
            db.execute("ALTER TABLE timeline_records RENAME TO timeline_records_v22")
            db.execute("CREATE TABLE timeline_records (sequence INTEGER PRIMARY KEY, kind TEXT NOT NULL CHECK(kind IN ('decision','message','notice')), record_id INTEGER NOT NULL, recorded_at INTEGER, UNIQUE(kind,record_id))")
            db.execute("INSERT INTO timeline_records(sequence,kind,record_id,recorded_at) SELECT sequence,kind,record_id,recorded_at FROM timeline_records_v22 WHERE event_type='created'")
            db.execute("DROP TABLE timeline_records_v22")
            for name, table, kind in (("timeline_decision", "requests", "decision"), ("timeline_message", "messages", "message"), ("timeline_notice", "completion_notices", "notice")):
                db.execute(f"CREATE TRIGGER {name} AFTER INSERT ON {table} BEGIN INSERT INTO timeline_records(kind,record_id,recorded_at) VALUES ('{kind}',NEW.id,unixepoch()); END")
            remove_post_v24_schema(db)
            db.execute("PRAGMA user_version=21")
        restart(service)
        old_items = service.call({"op": "activity_timeline_page", "kind": "decision", "id": old, "include_transitions": True})["items"]
        assert [item["event_type"] for item in old_items] == ["created"]
        assert old_items[0]["record"]["answer"]["value"] == "Earlier"
        new = service.call({"op": "submit", "request": {"identity": "post-v22", "agent": "a", "question": "New answer", "options": []}})["id"]
        service.call({"op": "answer_custom", "id": new, "value": "Later"})
        new_items = service.call({"op": "activity_timeline_page", "kind": "decision", "id": new, "include_transitions": True})["items"]
        assert [item["event_type"] for item in new_items] == ["created", "answered"]
    print("Timeline answer and dismissal events, legacy response, rollback and restart passed")


if __name__ == "__main__":
    main()
