#!/usr/bin/env python3
"""Verify durable independent status reports and the operator view."""
import sqlite3
import time
from pathlib import Path

from support import Service, Terminal, remove_post_v9_schema
from terminal_reconnect import restart, stop


def main():
    with Service() as service:
        service.call({"op": "create_channel", "channel": {"name": "team", "members": ["operator", "alpha", "beta", "quiet"]}})
        first = {"op": "report_agent_status", "identity": "status-alpha-1", "agent": "alpha", "status": "building"}
        original = service.call(first)
        assert isinstance(original["reported_at"], int) and original["reported_at"] > 0
        service.call({"op": "report_agent_status", "identity": "status-beta-1", "agent": "beta", "status": "blocked"})
        with Terminal(service) as terminal:
            terminal.expect("No decisions")
            terminal.send("v")
            terminal.expect("Pending decisions")
            terminal.send("a")
            terminal.expect("alpha: building")
            terminal.expect("beta: blocked")
            terminal.expect("quiet: unknown")
            terminal.expect(f"reported at Unix {original['reported_at']}")
            time.sleep(1.1)  # Reports use whole seconds; make the displayed update distinguishable.
            second = service.call({"op": "report_agent_status", "identity": "status-alpha-2", "agent": "alpha", "status": "testing"})
            terminal.expect("alpha: testing")
            assert second["id"] > original["id"] and second["reported_at"] > original["reported_at"]
            terminal.expect(f"reported at Unix {second['reported_at']}")
            assert service.call(first) == original
            conflict = service.run({"op": "report_agent_status", "identity": "status-alpha-1", "agent": "alpha", "status": "other"})
            assert conflict.returncode != 0 and "identity conflict" in conflict.stderr
            terminal.send("q")
            terminal.expect("No decisions")
            terminal.quit()
        stop(service)
        with sqlite3.connect(Path(service.directory.name) / "state.sqlite") as db:
            remove_post_v9_schema(db)
            db.execute("DROP TABLE work_claims")
            db.execute("DROP TABLE work_item_policy")
            db.execute("DROP TABLE work_settings")
            db.execute("DROP TABLE message_followups")
            db.execute("DROP TABLE message_handlings")
            db.execute("DROP TABLE message_recipient_state")
            db.execute("DROP TABLE project_work_reports")
            db.execute("PRAGMA user_version = 4")
        restart(service)
        agents = service.call({"op": "agent_status_page"})["agents"]
        by_name = {agent["agent"]: agent for agent in agents}
        assert by_name["alpha"]["status"] == "testing"
        assert by_name["alpha"]["reported_at"] == second["reported_at"]
        assert by_name["beta"]["status"] == "blocked"
        assert by_name["quiet"]["status"] is None and by_name["quiet"]["reported_at"] is None
        assert service.call(first) == original
    with Service() as service:
        service.call({"op": "create_channel", "channel": {"name": "many", "members": ["operator"] + [f"agent-{i:03}" for i in range(105)]}})
        decision = service.call({"op": "submit", "request": {"identity": "migration-decision", "agent": "agent-000", "question": "Existing", "options": []}})["id"]
        stop(service)
        with sqlite3.connect(Path(service.directory.name) / "state.sqlite") as db:
            remove_post_v9_schema(db)
            db.execute("DROP TABLE work_claims")
            db.execute("DROP TABLE work_item_policy")
            db.execute("DROP TABLE work_settings")
            db.execute("DROP TABLE message_followups")
            db.execute("DROP TABLE message_handlings")
            db.execute("DROP TABLE message_recipient_state")
            db.execute("DROP TABLE project_work_reports")
            db.execute("DROP TABLE agent_status_reports")
            db.execute("PRAGMA user_version = 3")
        restart(service)
        assert service.call({"op": "get", "id": decision})["answer"] is None
        first_page = service.call({"op": "agent_status_page", "offset": 0})
        assert len(first_page["agents"]) == 100 and first_page["next_offset"] == 100
        last_page = service.call({"op": "agent_status_page", "offset": 100})
        assert len(last_page["agents"]) == 5 and last_page["next_offset"] is None
        assert all(item["status"] is None for item in first_page["agents"] + last_page["agents"])
    print("Independent status reports, unknown state, retry and restart passed")


if __name__ == "__main__":
    main()
