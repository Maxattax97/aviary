#!/usr/bin/env python3
"""Exercise source counts, explicit feedback, retry and schema upgrade."""
import sqlite3
from pathlib import Path
from support import Service, remove_post_v24_schema
from terminal_reconnect import restart, stop


def main():
    with Service() as service:
        service.call({"op": "create_channel", "channel": {"name": "team", "members": ["a", "b"]}})
        for i in range(2):
            service.call({"op": "send_message", "message": {"identity": f"msg-{i}", "channel": "team", "sender": "a", "target": {"kind": "participant", "name": "b"}, "body": "Hello"}})
        service.call({"op": "send_message", "message": {"identity": "msg-b", "channel": "team", "sender": "b", "target": {"kind": "participant", "name": "a"}, "body": "Hi"}})
        service.call({"op": "submit", "request": {"identity": "d", "agent": "b", "question": "Choose", "options": []}})
        service.call({"op": "submit_notice", "notice": {"identity": "n", "agent": "a", "work": "Work", "result": "Done"}})
        report = {"op": "set_source_feedback", "identity": "feedback-1", "source": "b", "unhelpful": True, "note": "Duplicates"}
        receipt = service.call(report)
        assert service.call(report) == receipt
        assert service.run(dict(report, note="different")).returncode != 0
        sources = service.call({"op": "source_attention_page"})["sources"]
        assert [(s["source"], s["messages"], s["decisions"], s["notices"]) for s in sources] == [("a", 2, 0, 1), ("b", 1, 1, 0)]
        assert [(s["recent_24h"], s["unknown_time"]) for s in sources] == [(3, 0), (2, 0)]
        assert sources[1]["feedback"]["note"] == "Duplicates"
        clear = dict(report, identity="feedback-2", unhelpful=False, note="Reviewed")
        service.call(clear)
        assert service.call(report) == receipt  # Old retry must not reverse newer feedback.
        assert not service.call({"op": "source_attention_page"})["sources"][1]["feedback"]["unhelpful"]
        stop(service)
        with sqlite3.connect(Path(service.directory.name) / "state.sqlite") as db:
            db.execute("UPDATE timeline_records SET recorded_at=unixepoch()-90000 WHERE kind='message' AND record_id=(SELECT id FROM messages WHERE identity='msg-0') AND event_type='created'")
            db.execute("UPDATE timeline_records SET recorded_at=NULL WHERE kind='message' AND record_id=(SELECT id FROM messages WHERE identity='msg-1') AND event_type='created'")
            db.execute("UPDATE timeline_records SET recorded_at=unixepoch()+3600 WHERE kind='notice' AND record_id=(SELECT id FROM completion_notices WHERE identity='n') AND event_type='created'")
        restart(service)
        assert service.call(clear)["unhelpful"] is False
        sources = service.call({"op": "source_attention_page"})["sources"]
        assert [(s["source"], s["recent_24h"], s["unknown_time"]) for s in sources] == [("b", 2, 0), ("a", 0, 2)]
    with Service() as service:
        for i in range(101):
            service.call({"op": "set_source_feedback", "identity": f"page-feedback-{i}", "source": f"agent-{i:03}", "unhelpful": True, "note": "Needs review"})
        first = service.call({"op": "source_attention_page"})
        assert len(first["sources"]) == 100 and first["next_offset"] == 100
        second = service.call({"op": "source_attention_page", "offset": first["next_offset"]})
        assert len(second["sources"]) == 1 and second["next_offset"] is None
        assert second["sources"][0]["source"] == "agent-100"
    with Service() as service:
        decision = service.call({"op": "submit", "request": {"identity": "legacy", "agent": "legacy-agent", "question": "Retain?", "options": []}})["id"]
        stop(service)
        with sqlite3.connect(Path(service.directory.name) / "state.sqlite") as db:
            db.execute("DROP TRIGGER IF EXISTS timeline_recipient_insert")
            db.execute("DROP TRIGGER IF EXISTS timeline_recipient_update")
            db.execute("DROP TRIGGER timeline_correction")
            db.execute("DROP TRIGGER timeline_correction_ack")
            db.execute("DROP TRIGGER timeline_answer")
            db.execute("DROP TRIGGER timeline_dismiss")
            db.execute("DROP TRIGGER timeline_decision")
            db.execute("DROP TRIGGER timeline_message")
            db.execute("DROP TRIGGER timeline_notice")
            db.execute("DROP TABLE timeline_records")
            db.execute("DROP TABLE source_feedback")
            remove_post_v24_schema(db)
            db.execute("PRAGMA user_version=19")
        restart(service)
        assert service.call({"op": "get", "id": decision})["answer"] is None
        legacy = service.call({"op": "source_attention_page"})["sources"][0]
        assert legacy["source"] == "legacy-agent" and legacy["recent_24h"] == 0 and legacy["unknown_time"] == 1
    print("Source counts, feedback, retry, restart and schema 19 upgrade passed")


if __name__ == "__main__":
    main()
