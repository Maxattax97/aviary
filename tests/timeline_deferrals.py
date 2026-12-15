#!/usr/bin/env python3
"""Timeline deferrals are durable, opt-in, and atomic with queue updates."""
import sqlite3
from pathlib import Path
from support import Service, Terminal
from terminal_reconnect import restart, stop


def main():
    with Service() as service:
        decision = service.call({"op":"submit", "request":{"identity":"timeline-defer", "agent":"worker", "question":"Defer this?", "options":[]}})["id"]
        first = {"op":"defer_decision", "id":decision, "identity":"timeline-defer-one"}
        receipt = service.call(first)
        assert service.call(first) == receipt
        service.call({"op":"defer_decision", "id":decision, "identity":"timeline-defer-two"})
        legacy = {"op":"activity_timeline_page", "kind":"decision", "id":decision, "include_transitions":True, "include_corrections":True, "include_recipient_states":True}
        assert [item["event_type"] for item in service.call(legacy)["items"]] == ["created"]
        expanded = dict(legacy, include_deferrals=True)
        page = service.call(expanded)
        assert page["includes_deferrals"] is True
        assert [item["event_type"] for item in page["items"]] == ["created", "deferred", "deferred"]
        assert page["items"][1]["record"]["deferral"] == {"event_id":receipt["event_id"], "recipient":"worker"}
        assert service.run({"op":"activity_timeline_page", "kind":"decision", "id":decision, "include_deferrals":True}).returncode != 0
        with Terminal(service) as terminal:
            terminal.expect("Defer this?")
            terminal.send("H")
            terminal.expect("History | decisions")
            terminal.send("5")
            terminal.expect("requester notice recorded for worker")
            terminal.send("q")
            terminal.expect("Defer this?")
            terminal.quit()
        with sqlite3.connect(Path(service.directory.name) / "state.sqlite") as db:
            db.execute("CREATE TRIGGER reject_deferral_timeline BEFORE INSERT ON timeline_records WHEN NEW.event_type='deferred' BEGIN SELECT RAISE(ABORT, 'injected deferral failure'); END")
        failed = {"op":"defer_decision", "id":decision, "identity":"timeline-defer-rollback"}
        before_queue = service.call({"op":"decision_queue"})["requests"]
        assert service.run(failed).returncode != 0
        assert service.call({"op":"decision_queue"})["requests"] == before_queue
        assert len(service.call({"op":"decision_events", "agent":"worker"})["events"]) == 2
        with sqlite3.connect(Path(service.directory.name) / "state.sqlite") as db:
            db.execute("DROP TRIGGER reject_deferral_timeline")
        service.call(failed)
        assert len(service.call(expanded)["items"]) == 4
        stop(service)
        restart(service)
        assert len(service.call(expanded)["items"]) == 4
        assert service.call(first) == receipt
    with Service() as service:
        service.call({"op":"create_channel", "channel":{"name":"team", "members":["sender", "a", "b"]}})
        message = service.call({"op":"send_message", "message":{"identity":"before-upgrade-message", "channel":"team", "sender":"sender", "target":{"kind":"group"}, "body":"Group"}})["id"]
        for participant in ("a", "b"):
            service.call({"op":"set_message_state", "id":message, "participant":participant, "state":"read"})
        decision = service.call({"op":"submit", "request":{"identity":"before-upgrade-decision", "agent":"worker", "question":"Old deferral", "options":[]}})["id"]
        with sqlite3.connect(Path(service.directory.name) / "state.sqlite") as db:
            db.execute("DROP TRIGGER timeline_deferral")
        service.call({"op":"defer_decision", "id":decision, "identity":"pre-upgrade-deferral"})
        stop(service)
        with sqlite3.connect(Path(service.directory.name) / "state.sqlite") as db:
            before = list(db.execute("SELECT sequence,kind,record_id,recorded_at,event_type,event_ref,event_actor,event_payload FROM timeline_records ORDER BY sequence"))
            triggers = dict(db.execute("SELECT name,sql FROM sqlite_master WHERE type='trigger' AND name LIKE 'timeline_%'"))
            for name in triggers:
                db.execute(f'DROP TRIGGER "{name}"')
            db.execute("ALTER TABLE timeline_records RENAME TO timeline_records_v27")
            db.execute("CREATE TABLE timeline_records (sequence INTEGER PRIMARY KEY, kind TEXT NOT NULL CHECK(kind IN ('decision','message','notice')), record_id INTEGER NOT NULL, recorded_at INTEGER, event_type TEXT NOT NULL CHECK(event_type IN ('created','answered','superseded','dismissed','correction_created','correction_acknowledged','recipient_read','recipient_handled')), event_ref INTEGER NOT NULL DEFAULT 0, event_actor TEXT NOT NULL DEFAULT '', event_payload TEXT, UNIQUE(kind,record_id,event_type,event_ref,event_actor))")
            db.execute("INSERT INTO timeline_records SELECT * FROM timeline_records_v27")
            db.execute("DROP TABLE timeline_records_v27")
            for sql in triggers.values():
                db.execute(sql)
            db.execute("PRAGMA user_version=26")
        restart(service)
        with sqlite3.connect(Path(service.directory.name) / "state.sqlite") as db:
            after = list(db.execute("SELECT sequence,kind,record_id,recorded_at,event_type,event_ref,event_actor,event_payload FROM timeline_records ORDER BY sequence"))
            assert before == after and db.execute("PRAGMA user_version").fetchone()[0] == 28
        request = {"op":"activity_timeline_page", "kind":"decision", "id":decision, "include_transitions":True, "include_deferrals":True}
        assert [item["event_type"] for item in service.call(request)["items"]] == ["created"]
        assert len(service.call({"op":"decision_events", "agent":"worker"})["events"]) == 1
        service.call({"op":"defer_decision", "id":decision, "identity":"post-upgrade-deferral"})
        assert [item["event_type"] for item in service.call(request)["items"]] == ["created", "deferred"]
        assert len(service.call({"op":"decision_events", "agent":"worker"})["events"]) == 2
    print("Timeline deferrals preserve compatibility, atomicity, retry, restart and upgrade")


if __name__ == "__main__":
    main()
