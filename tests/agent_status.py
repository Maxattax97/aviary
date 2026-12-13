#!/usr/bin/env python3
"""Verify durable independent status reports and the operator view."""
import sqlite3
import os
import re
import time
from datetime import datetime
from pathlib import Path

from support import Service, Terminal, remove_post_v9_schema
from terminal_reconnect import restart, stop


def local_report_time(timestamp):
    value = datetime.fromtimestamp(timestamp).astimezone().strftime("%Y-%m-%d %H:%M:%S %z")
    return value[:-2] + ":" + value[-2:]


def expect_agent_status(terminal, name, status):
    screen = " ".join(terminal.expect(status).decode().split())
    assert re.search(rf"{re.escape(name)}: age (?:\d+[dhms] ?)+ · {re.escape(status)}", screen), screen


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
            expect_agent_status(terminal, "alpha", "building")
            terminal.expect("Reported: " + local_report_time(original["reported_at"]))
            expect_agent_status(terminal, "beta", "blocked")
            terminal.expect("quiet: unknown")
            time.sleep(1.1)  # Reports use whole seconds; make the displayed update distinguishable.
            second = service.call({"op": "report_agent_status", "identity": "status-alpha-2", "agent": "alpha", "status": "testing"})
            expect_agent_status(terminal, "alpha", "testing")
            terminal.expect("Reported: " + local_report_time(second["reported_at"]))
            assert second["id"] > original["id"] and second["reported_at"] > original["reported_at"]
            assert service.call(first) == original
            conflict = service.run({"op": "report_agent_status", "identity": "status-alpha-1", "agent": "alpha", "status": "other"})
            assert conflict.returncode != 0 and "identity conflict" in conflict.stderr
            terminal.send("q")
            terminal.expect("No decisions")
            terminal.quit()
        with Terminal(service, columns=40, env=dict(os.environ, NO_COLOR="1")) as terminal:
            terminal.expect("No decisions")
            terminal.send("v")
            terminal.expect("Pending decisions")
            terminal.send("a")
            expect_agent_status(terminal, "alpha", "testing")
            terminal.expect("Reported: " + local_report_time(second["reported_at"]))
            expect_agent_status(terminal, "beta", "blocked")
            terminal.expect("quiet: unknown (no status report)")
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
    # Exercise the documented known-label sources through the service and TUI,
    # including a label appearing in more than one source.
    with Service() as service:
        service.call({"op": "create_channel", "channel": {"name": "sources", "members": ["operator", "channel-only", "overlap"]}})
        service.call({"op": "submit", "request": {"identity": "sources-decision", "agent": "request-only", "question": "Sources", "options": []}})
        notice = service.call({"op": "submit_notice", "notice": {"identity": "sources-notice", "agent": "notice-only", "work": "Review", "result": "Done"}})["id"]
        service.call({"op": "create_project", "id": "sources-project", "description": "Work", "status": "in_progress", "priority": 1})
        service.call({"op": "report_project_work", "identity": "sources-work", "project_id": "sources-project", "owners": ["project-only", "overlap"], "update": "Working"})
        service.call({"op": "report_agent_status", "identity": "sources-report", "agent": "report-only", "status": "ready"})
        work_id = service.call({"op": "submit_work", "work": {"identity": "sources-shared", "body": "Work"}})["id"]
        service.call({"op": "report_shared_work", "identity": "sources-shared-report", "id": work_id, "owners": ["shared-only", "overlap"], "status": "in_progress", "update": "Working"})
        service.call({"op": "report_independent_work", "identity": "sources-independent", "work_key": "sources", "description": "Work", "owners": ["independent-only", "overlap"], "status": "in_progress", "update": "Working"})
        # Earlier reported owners remain known after replacement or an omitted owner list.
        service.call({"op": "report_shared_work", "identity": "sources-shared-later", "id": work_id, "owners": ["overlap"], "status": "in_progress", "update": "Continuing"})
        service.call({"op": "report_independent_work", "identity": "sources-independent-later", "work_key": "sources", "description": "Work", "update": "Continuing"})
        page = service.call({"op": "agent_status_page"})
        assert [item["agent"] for item in page["agents"]] == ["channel-only", "independent-only", "notice-only", "overlap", "project-only", "report-only", "request-only", "shared-only"]
        assert all(item["status"] is None and item["reported_at"] is None for item in page["agents"] if item["agent"] != "report-only")
        with Terminal(service) as terminal:
            terminal.expect("Sources")
            terminal.send("v")
            terminal.expect("Pending decisions")
            terminal.send("a")
            for label in ["channel-only: unknown", "independent-only: unknown", "notice-only: unknown", "overlap: unknown", "project-only: unknown", "request-only: unknown", "shared-only: unknown"]:
                terminal.expect(label)
            expect_agent_status(terminal, "report-only", "ready")
            service.call({"op": "submit_notice", "notice": {"identity": "live-sources-notice", "agent": "live-notice-only", "work": "Build", "result": "Done"}})
            terminal.expect("live-notice-only: unknown")
            terminal.send("q")
            terminal.expect("Sources")
            terminal.quit()
        service.call({"op": "dismiss_notice", "id": notice})
        stop(service)
        restart(service)
        labels = {item["agent"]: item for item in service.call({"op": "agent_status_page"})["agents"]}
        assert labels["notice-only"]["status"] is None
    print("Independent status reports, unknown state, retry and restart passed")


if __name__ == "__main__":
    main()
