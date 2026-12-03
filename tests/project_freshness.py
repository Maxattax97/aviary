#!/usr/bin/env python3
"""Check time-driven stale indication in the live project view."""
from support import Service, Terminal


def main():
    with Service() as service:
        for name, state in [("blocked", "blocked"), ("unknown", "in_progress")]:
            service.call({"op": "create_project", "id": name, "description": name, "status": state, "priority": 3})
        report = {"op": "report_project_work", "identity": "freshness-1", "project_id": "blocked", "owners": ["agent"], "update": "Working"}
        service.call(report)
        with Terminal(service, args=["--stale-after", "3"]) as terminal:
            terminal.expect("No decisions")
            terminal.send("v")
            terminal.expect("Pending decisions")
            terminal.send("p")
            terminal.expect("blocked — blocked · fresh")
            terminal.expect("unknown — in_progress · unknown")
            terminal.expect("blocked — blocked · stale", timeout=6)
            service.call(dict(report, identity="freshness-2", update="Progress"))
            terminal.expect("blocked — blocked · fresh")
            terminal.expect("Latest update: Progress")
            terminal.expect("unknown — in_progress · unknown")
            terminal.send("q")
            terminal.expect("No decisions")
            terminal.quit()
    print("Blocked, unknown, time-driven stale and fresh update passed")


if __name__ == "__main__":
    main()
