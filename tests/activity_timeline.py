#!/usr/bin/env python3
"""Cross-kind activity timeline, timestamps, stable ties, restart and migration."""
import sqlite3
from pathlib import Path
from support import Service, Terminal, remove_post_v24_schema
from terminal_reconnect import stop, restart


def main():
    with Service() as service:
        service.call({"op": "create_channel", "channel": {"name": "team", "members": ["a", "b"]}})
        decision = service.call({"op": "submit", "request": {"identity": "timeline-d", "agent": "a", "question": "Proceed?", "activity": "work-1", "options": []}})["id"]
        message = service.call({"op": "send_message", "message": {"identity": "timeline-m", "channel": "team", "sender": "a", "target": {"kind": "participant", "name": "b"}, "body": "First", "activity": "work-1"}})["id"]
        stop(service)
        restart(service)
        notice = service.call({"op": "submit_notice", "notice": {"identity": "timeline-n", "agent": "b", "work": "Work", "result": "Done", "activity": "work-1"}})["id"]
        # Force equal service timestamps to exercise the stable sequence tiebreaker.
        with sqlite3.connect(Path(service.directory.name) / "state.sqlite") as db:
            db.execute("UPDATE timeline_records SET recorded_at=123 WHERE (kind='decision' AND record_id=?) OR (kind='message' AND record_id=?) OR (kind='notice' AND record_id=?)", (decision, message, notice))
        action = {"op": "activity_timeline_page", "kind": "decision", "id": decision}
        page = service.call(action)
        assert [item["kind"] for item in page["items"]] == ["decision", "message", "notice"]
        assert [item["record"]["id"] for item in page["items"]] == [decision, message, notice]
        assert all(item["recorded_at"] == 123 for item in page["items"])
        seq = [item["sequence"] for item in page["items"]]
        assert seq == sorted(seq) and len(set(seq)) == 3
        assert service.call({"op": "activity_timeline_page", "kind": "message", "id": message})["items"] == page["items"]
        with Terminal(service) as terminal:
            terminal.expect("Proceed?")
            terminal.send("H")
            terminal.expect("History | decisions")
            terminal.send("5")
            terminal.expect("History | timeline")
            terminal.expect("Service receipt time: 123")
            terminal.expect("Decision #")
            terminal.send("]")
            terminal.expect("Message #")
            terminal.send("]")
            terminal.expect("Notice #")
            terminal.send("q")
            terminal.expect("Proceed?")
            terminal.quit()
        assert service.run({"op": "activity_timeline_page", "kind": "decision", "id": 99999}).returncode != 0
        stop(service)
        restart(service)
        assert service.call(action)["items"] == page["items"]
    with Service() as service:
        root = service.call({"op": "submit", "request": {"identity": "old", "agent": "a", "question": "Old", "options": [], "activity": "legacy"}})["id"]
        stop(service)
        with sqlite3.connect(Path(service.directory.name) / "state.sqlite") as db:
            for trigger in ("timeline_decision", "timeline_message", "timeline_notice", "timeline_answer", "timeline_dismiss", "timeline_correction", "timeline_correction_ack", "timeline_recipient_insert", "timeline_recipient_update"):
                db.execute(f"DROP TRIGGER {trigger}")
            db.execute("DROP TABLE timeline_records")
            remove_post_v24_schema(db)
            db.execute("PRAGMA user_version=20")
        restart(service)
        page = service.call({"op": "activity_timeline_page", "kind": "decision", "id": root})
        assert page["items"][0]["recorded_at"] is None
        assert page["items"][0]["record"]["request"]["question"] == "Old"
        with Terminal(service) as terminal:
            terminal.expect("Old")
            terminal.send("H")
            terminal.expect("History | decisions")
            terminal.send("5")
            terminal.expect("Legacy order and time unknown")
            terminal.send("q")
            terminal.expect("Old")
            terminal.quit()
        new = {"op": "submit_notice", "notice": {"identity": "new-after-upgrade", "agent": "b", "work": "New", "result": "Done", "activity": "legacy"}}
        first = service.call(new)
        assert service.call(new) == first
        items = service.call({"op": "activity_timeline_page", "kind": "decision", "id": root})["items"]
        assert len(items) == 2 and items[0]["recorded_at"] is None and isinstance(items[1]["recorded_at"], int)
    with Service() as service:
        root = service.call({"op": "submit", "request": {"identity": "pages-root", "agent": "a", "question": "Page root", "options": [], "activity": "pages"}})["id"]
        for i in range(101):
            service.call({"op": "submit_notice", "notice": {"identity": f"page-notice-{i}", "agent": "b", "work": str(i), "result": "Done", "activity": "pages"}})
        first = service.call({"op": "activity_timeline_page", "kind": "decision", "id": root})
        assert len(first["items"]) == 100 and first["next_offset"] == 100
        second = service.call({"op": "activity_timeline_page", "kind": "decision", "id": root, "offset": 100})
        assert len(second["items"]) == 2 and second["next_offset"] is None
        seq = [item["sequence"] for item in first["items"] + second["items"]]
        assert len(seq) == len(set(seq)) == 102
    with Service() as service:
        service.call({"op": "service_info"})  # The listener binds before storage migration completes.
        with sqlite3.connect(Path(service.directory.name) / "state.sqlite") as db:
            db.execute("CREATE TRIGGER reject_timeline BEFORE INSERT ON timeline_records BEGIN SELECT RAISE(ABORT, 'injected timeline failure'); END")
        submission = {"op": "submit", "request": {"identity": "timeline-rollback", "agent": "a", "question": "Retry safely", "options": []}}
        assert service.run(submission).returncode != 0
        with sqlite3.connect(Path(service.directory.name) / "state.sqlite") as db:
            db.execute("DROP TRIGGER reject_timeline")
        root = service.call(submission)["id"]
        assert service.call(submission)["id"] == root
        assert len(service.call({"op": "activity_timeline_page", "kind": "decision", "id": root})["items"]) == 1
    print("Activity timeline, stable ties, restart and legacy unknown-order migration passed")


if __name__ == "__main__":
    main()
