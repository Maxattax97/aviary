#!/usr/bin/env python3
"""Exercise linked correction and acknowledgment events in activity history."""
from pathlib import Path
import sqlite3
from support import Service, Terminal, remove_post_v24_schema
from terminal_reconnect import restart, stop


def main():
    with Service() as service:
        decision = service.call({"op": "submit", "request": {"identity": "correction-events-d", "agent": "a", "question": "Proceed?", "options": []}})["id"]
        service.call({"op": "answer_custom", "id": decision, "value": "Continue"})
        correction = {"op": "submit_correction", "identity": "correction-events-1", "decision_id": decision, "text": "Use revised plan"}
        first = service.call(correction)
        assert service.call(correction) == first
        second = service.call(dict(correction, identity="correction-events-2", text="Another correction"))
        ack = {"op": "acknowledge_correction", "identity": "correction-events-ack", "id": first["id"], "participant": "a"}
        receipt = service.call(ack)
        assert service.call(ack) == receipt
        action = {"op": "activity_timeline_page", "kind": "decision", "id": decision, "include_transitions": True}
        old = service.call(action)
        assert "includes_corrections" not in old
        assert [item["event_type"] for item in old["items"]] == ["created", "answered"]
        result = service.call(dict(action, include_corrections=True))
        assert result["includes_corrections"] is True
        assert [item["event_type"] for item in result["items"]] == ["created", "answered", "correction_created", "correction_created", "correction_acknowledged"]
        assert [item["record"]["correction"]["correction_id"] for item in result["items"][2:]] == [first["id"], second["id"], first["id"]]
        assert result["items"][2]["record"]["correction"]["text"] == "Use revised plan"
        assert service.run({"op": "activity_timeline_page", "kind": "decision", "id": decision, "include_corrections": True}).returncode != 0
        with Terminal(service) as terminal:
            terminal.expect("No decisions")
            terminal.send(f"gd{decision}\r")
            terminal.expect("History | decisions")
            terminal.send("5")
            terminal.expect("History | timeline")
            terminal.send("]" * 35)
            terminal.expect(f"Correction #{first['id']} acknowledged by a")
            terminal.expect("Acknowledgment is a participant claim")
            terminal.send("q")
            terminal.expect("No decisions")
            terminal.quit()
        stop(service)
        restart(service)
        assert service.call(dict(action, include_corrections=True))["items"] == result["items"]
        assert service.call(ack) == receipt
        assert service.call(correction) == first
    with Service() as service:
        decision = service.call({"op": "submit", "request": {"identity": "correction-rollback-d", "agent": "a", "question": "Safe?", "options": []}})["id"]
        service.call({"op": "answer_custom", "id": decision, "value": "Yes"})
        with sqlite3.connect(Path(service.directory.name) / "state.sqlite") as db:
            db.execute("CREATE TRIGGER reject_correction_event BEFORE INSERT ON timeline_records WHEN NEW.event_type LIKE 'correction_%' BEGIN SELECT RAISE(ABORT, 'injected timeline error'); END")
        correction = {"op": "submit_correction", "identity": "correction-rollback", "decision_id": decision, "text": "Revised"}
        assert service.run(correction).returncode != 0
        assert service.call({"op": "decision_corrections_page", "decision_id": decision})["corrections"] == []
        with sqlite3.connect(Path(service.directory.name) / "state.sqlite") as db:
            db.execute("DROP TRIGGER reject_correction_event")
        correction_id = service.call(correction)["id"]
        with sqlite3.connect(Path(service.directory.name) / "state.sqlite") as db:
            db.execute("CREATE TRIGGER reject_correction_ack BEFORE INSERT ON timeline_records WHEN NEW.event_type='correction_acknowledged' BEGIN SELECT RAISE(ABORT, 'injected ack error'); END")
        ack = {"op": "acknowledge_correction", "identity": "ack-rollback", "id": correction_id, "participant": "a"}
        assert service.run(ack).returncode != 0
        assert service.call({"op": "get_correction", "id": correction_id})["acknowledged_at"] is None
        with sqlite3.connect(Path(service.directory.name) / "state.sqlite") as db:
            db.execute("DROP TRIGGER reject_correction_ack")
        assert service.call(ack)["acknowledged_at"] is not None
    with Service() as service:
        decision = service.call({"op": "submit", "request": {"identity": "correction-v22-d", "agent": "a", "question": "Old?", "options": []}})["id"]
        service.call({"op": "answer_custom", "id": decision, "value": "Earlier"})
        old = service.call({"op": "submit_correction", "identity": "correction-v22-old", "decision_id": decision, "text": "Old correction"})["id"]
        stop(service)
        with sqlite3.connect(Path(service.directory.name) / "state.sqlite") as db:
            for trigger in ("timeline_decision", "timeline_message", "timeline_notice", "timeline_answer", "timeline_dismiss", "timeline_correction", "timeline_correction_ack", "timeline_recipient_insert", "timeline_recipient_update"):
                db.execute(f"DROP TRIGGER {trigger}")
            db.execute("ALTER TABLE timeline_records RENAME TO timeline_records_v23")
            db.execute("CREATE TABLE timeline_records (sequence INTEGER PRIMARY KEY, kind TEXT NOT NULL CHECK(kind IN ('decision','message','notice')), record_id INTEGER NOT NULL, recorded_at INTEGER, event_type TEXT NOT NULL CHECK(event_type IN ('created','answered','superseded','dismissed')), event_payload TEXT, UNIQUE(kind,record_id,event_type))")
            db.execute("INSERT INTO timeline_records(sequence,kind,record_id,recorded_at,event_type,event_payload) SELECT sequence,kind,record_id,recorded_at,event_type,event_payload FROM timeline_records_v23 WHERE event_type NOT LIKE 'correction_%'")
            db.execute("DROP TABLE timeline_records_v23")
            for name, table, kind in (("timeline_decision", "requests", "decision"), ("timeline_message", "messages", "message"), ("timeline_notice", "completion_notices", "notice")):
                db.execute(f"CREATE TRIGGER {name} AFTER INSERT ON {table} BEGIN INSERT INTO timeline_records(kind,record_id,recorded_at,event_type) VALUES ('{kind}',NEW.id,unixepoch(),'created'); END")
            db.execute("CREATE TRIGGER timeline_answer AFTER UPDATE OF answer ON requests WHEN OLD.answer IS NULL AND NEW.answer IS NOT NULL BEGIN INSERT INTO timeline_records(kind,record_id,recorded_at,event_type,event_payload) VALUES ('decision',NEW.id,unixepoch(),CASE WHEN json_extract(NEW.answer,'$.type')='superseded' THEN 'superseded' ELSE 'answered' END,NEW.answer); END")
            db.execute("CREATE TRIGGER timeline_dismiss AFTER UPDATE OF dismissed ON completion_notices WHEN OLD.dismissed=0 AND NEW.dismissed=1 BEGIN INSERT INTO timeline_records(kind,record_id,recorded_at,event_type) VALUES ('notice',NEW.id,unixepoch(),'dismissed'); END")
            remove_post_v24_schema(db)
            db.execute("PRAGMA user_version=22")
        restart(service)
        assert service.call({"op": "get_correction", "id": old})["text"] == "Old correction"
        action = {"op": "activity_timeline_page", "kind": "decision", "id": decision, "include_transitions": True, "include_corrections": True}
        assert [item["event_type"] for item in service.call(action)["items"]] == ["created", "answered"]
        new = service.call({"op": "submit_correction", "identity": "correction-v23-new", "decision_id": decision, "text": "New correction"})["id"]
        events = service.call(action)["items"]
        assert events[-1]["event_type"] == "correction_created" and events[-1]["record"]["correction"]["correction_id"] == new
    with Service() as service:
        decision = service.call({"op": "submit", "request": {"identity": "correction-pages-d", "agent": "a", "question": "Paged?", "options": []}})["id"]
        service.call({"op": "answer_custom", "id": decision, "value": "Yes"})
        for i in range(105):
            service.call({"op": "submit_correction", "identity": f"correction-pages-{i}", "decision_id": decision, "text": f"Correction {i}"})
        action = {"op": "activity_timeline_page", "kind": "decision", "id": decision, "include_transitions": True, "include_corrections": True}
        first = service.call(action)
        assert len(first["items"]) == 100 and first["next_offset"] == 100
        second = service.call(dict(action, offset=100))
        assert len(second["items"]) == 7 and second["next_offset"] is None
        sequences = [item["sequence"] for item in first["items"] + second["items"]]
        assert len(sequences) == len(set(sequences)) == 107
    print("Correction creation and acknowledgment timeline, legacy view and retry passed")


if __name__ == "__main__":
    main()
