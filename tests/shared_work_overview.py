#!/usr/bin/env python3
"""Exercise shared-work reporting and freshness in the live overview."""
import sqlite3
from pathlib import Path

from support import Service, Terminal


def main():
    with Service() as service:
        reported = service.call({"op": "submit_work", "work": {"identity": "overview-reported", "body": "Reported task"}})["id"]
        service.call({"op": "submit_work", "work": {"identity": "overview-unknown", "body": "Unknown task"}})
        decision = service.call({"op": "submit", "request": {"identity": "overview-decision", "agent": "a", "question": "Linked?", "options": []}})["id"]
        report = {"op": "report_shared_work", "identity": "overview-report-1", "id": reported, "owners": ["a", "b"], "status": "blocked", "update": "Waiting", "decision_id": decision}
        service.call(report)
        with Terminal(service, args=["--stale-after", "4"]) as terminal:
            terminal.expect("Linked?")
            terminal.send("v")
            terminal.expect("Pending decisions")
            terminal.send("s")
            terminal.expect("In-flight shared work")
            terminal.expect(f"blocked · fresh #{reported} Reported task")
            terminal.expect("unknown · unknown")
            terminal.expect("Owners: a, b")
            terminal.expect("Latest update: Waiting")
            terminal.expect(f"Pending decision: #{decision}")
            terminal.send("B")
            terminal.expect("Blocked/unknown")
            terminal.expect(f"#{reported} Reported task")
            terminal.expect("unknown · unknown")
            terminal.send("B")
            terminal.expect("In-flight shared work")
            terminal.expect(f"Pending decision: #{decision}")
            terminal.send("H")
            terminal.expect("History")
            terminal.expect("Linked?")
            terminal.send("q")
            terminal.expect("In-flight shared work")
            terminal.expect("Owners: a, b")
            terminal.expect(f"Pending decision: #{decision}")
            terminal.expect(f"blocked · stale #{reported} Reported task", timeout=8)
            terminal.send("t")
            terminal.expect("Stale/unknown")
            terminal.expect(f"blocked · stale #{reported} Reported task")
            terminal.expect("unknown · unknown")
            terminal.send("t")
            terminal.expect("In-flight shared work")
            service.call(dict(report, identity="overview-report-2", status="in_progress", update="Progress"))
            terminal.expect(f"in_progress · fresh #{reported} Reported task")
            terminal.expect("Latest update: Progress")
            service.call({"op": "answer_custom", "id": decision, "value": "done"})
            terminal.expect("Pending decision: none reported or pending")
            terminal.send("j")
            terminal.expect("Owners: unknown")
            terminal.send("q")
            terminal.expect("No decisions")
            terminal.quit()
    with Service() as service:
        service.call({"op": "submit_work", "work": {"identity": "partial-work", "body": "Independent shared work"}})
        with Terminal(service) as terminal:
            terminal.expect("No decisions")
            terminal.send("v")
            terminal.expect("Pending decisions")
            terminal.send("s")
            terminal.expect("Independent shared work")
            with sqlite3.connect(Path(service.directory.name) / "state.sqlite") as db:
                db.execute("DROP TABLE projects")
            terminal.send("s")
            terminal.expect("Overview")
            terminal.send("R")
            terminal.expect("Pending decisions: 0")
            terminal.send("p")
            terminal.expect("Unavailable:")
            terminal.send("p")
            terminal.expect("Pending decisions: 0")
            terminal.send("s")
            terminal.expect("Independent shared work")
            terminal.send("q")
            terminal.quit()
    print("Shared-work reports, freshness, unknown fields and linked decision passed")


if __name__ == "__main__":
    main()
