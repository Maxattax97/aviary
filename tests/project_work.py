#!/usr/bin/env python3
"""Exercise work-first project reports and the in-flight terminal view."""
from support import Service, Terminal
from terminal_reconnect import restart, stop


def main():
    with Service() as service:
        for name, state, priority in [("blocked", "blocked", 3), ("active", "in_progress", 2), ("finished", "completed", 3), ("unknown", "in_progress", 1)]:
            service.call({"op": "create_project", "id": name, "description": f"Work {name}", "status": state, "priority": priority})
        decision = service.call({"op": "submit", "request": {"identity": "work-decision", "agent": "alpha", "question": "Choose", "options": []}})["id"]
        service.call({"op": "associate_decision", "id": decision, "project_id": "blocked"})
        first = {"op": "report_project_work", "identity": "work-report-1", "project_id": "blocked",
                 "owners": ["alpha", "beta"], "update": "Waiting for input"}
        saved = service.call(first)
        assert service.call(first) == saved
        service.call({"op": "report_project_work", "identity": "work-report-2", "project_id": "active",
                      "owners": ["gamma"], "update": "Building"})
        conflict = dict(first, update="different")
        assert "identity conflict" in service.run(conflict).stderr
        invalid = {"op": "report_project_work", "identity": "reusable", "project_id": "missing", "owners": ["alpha"], "update": "x"}
        assert service.run(invalid).returncode != 0
        service.call(dict(invalid, project_id="active"))
        with Terminal(service) as terminal:
            terminal.expect("Choose")
            terminal.send("v")
            terminal.expect("Pending decisions")
            terminal.expect("Projects: managed work with status and priority")
            terminal.expect("Shared work: claimable queue items")
            terminal.expect("Independent work: reports outside projects and the queue")
            terminal.send("p")
            terminal.expect("blocked — blocked")
            terminal.expect("Owners: alpha, beta")
            terminal.expect("Latest update: Waiting for input")
            terminal.expect(f"Pending decision: #{decision}")
            terminal.send("H")
            terminal.expect("History")
            terminal.expect("Choose")
            # Insert a higher-ranked project while history is open. The
            # selected project must follow its identity when the list shifts.
            service.call({"op": "create_project", "id": "a-before", "description": "Higher-ranked project", "status": "blocked", "priority": 4})
            terminal.send("q")
            screen = terminal.expect("a-before — blocked")
            assert b">   3     blocked" in screen and b"Owners: alpha, beta" in screen
            terminal.expect(f"Pending decision: #{decision}")
            screen = terminal.expect("active — in progress")
            assert b"finished" not in screen
            terminal.send("j")
            terminal.expect("Owners: alpha")
            terminal.expect("Latest update: x")
            terminal.send("j")
            terminal.expect("Owners: unknown")
            terminal.expect("Latest update: unknown")
            terminal.send("k")
            terminal.send("k")
            terminal.expect("Owners: alpha, beta")
            service.call({"op": "answer_custom", "id": decision, "value": "resolved"})
            terminal.expect("Pending decision: none")
            service.call({"op": "update_project", "id": "active", "description": "Work active", "status": "completed", "priority": 3})
            service.call(dict(first, identity="work-report-completion", update="Completion observed"))
            screen = terminal.expect("Latest update: Completion observed")
            assert b"active \xe2\x80\x94 in progress" not in screen
            terminal.send("q")
            terminal.expect("No decisions")
            terminal.quit()
        newer = service.call(dict(first, identity="work-report-3", update="Unblocked"))
        assert service.call(first) == saved
        stop(service)
        restart(service)
        projects = {p["id"]: p for p in service.call({"op": "list_projects"})["projects"]}
        assert projects["blocked"]["latest_update"] == "Unblocked"
        assert projects["blocked"]["reported_at"] == newer["reported_at"]
        assert projects["blocked"]["pending_decision"] is None
        agents = {a["agent"]: a for a in service.call({"op": "agent_status_page"})["agents"]}
        assert agents["beta"]["status"] is None
    print("Project owners, updates, pending decision, retries and restart passed")


if __name__ == "__main__":
    main()
