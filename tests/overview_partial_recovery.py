#!/usr/bin/env python3
"""Keep independent overview sections usable when project reads fail."""
import sqlite3
from pathlib import Path
from support import Service, Terminal


def main():
    with Service() as service:
        database = Path(service.directory.name) / "state.sqlite"
        for name, priority in [("first", 4), ("second", 3)]:
            service.call({"op": "create_project", "id": name, "description": f"Description {name}", "status": "in_progress", "priority": priority})
        service.call({"op": "report_agent_status", "identity": "overview-agent", "agent": "worker", "status": "building"})
        service.call({"op": "submit_work", "work": {"identity": "overview-task", "body": "Independent shared task"}})
        with Terminal(service) as terminal:
            terminal.expect("No decisions")
            terminal.send("v")
            terminal.expect("Pending decisions: 0")
            terminal.send("p")
            terminal.expect("Description first")
            terminal.send("j")
            terminal.expect("Project: second")
            with sqlite3.connect(database) as db:
                db.execute("ALTER TABLE projects RENAME TO projects_temporarily_unavailable")
            terminal.send("R")
            terminal.expect("Unavailable:")
            terminal.send("p")
            terminal.expect("Pending decisions: 0")
            terminal.send("a")
            terminal.expect("worker: building")
            terminal.send("s")
            terminal.expect("Independent shared task")
            with sqlite3.connect(database) as db:
                db.execute("ALTER TABLE projects_temporarily_unavailable RENAME TO projects")
            terminal.send("s")
            terminal.expect("Pending decisions: 0")
            terminal.send("p")
            terminal.expect("Unavailable:")
            terminal.send("R")
            terminal.expect("Project: second")
            with sqlite3.connect(database) as db:
                db.execute("ALTER TABLE agent_status_reports RENAME TO status_temporarily_unavailable")
            terminal.send("R")
            terminal.expect("Project: second")
            terminal.send("a")
            terminal.expect("Unavailable:")
            terminal.send("a")
            terminal.expect("Pending decisions: 0")
            with sqlite3.connect(database) as db:
                db.execute("ALTER TABLE status_temporarily_unavailable RENAME TO agent_status_reports")
            terminal.send("R")
            terminal.expect("Pending decisions: 0")
            terminal.send("a")
            terminal.expect("worker: building")
            terminal.send("q")
            terminal.expect("No decisions")
            terminal.quit()
    print("Project read recovery preserved selection and independent overview views")


if __name__ == "__main__":
    main()
