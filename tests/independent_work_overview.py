#!/usr/bin/env python3
"""Exercise standalone reports and their terminal overview."""
from support import Service, Terminal


def main():
    with Service() as service:
        decision = service.call({"op": "submit", "request": {"identity": "independent-decision", "agent": "a", "question": "Linked decision", "options": []}})["id"]
        report = {"op": "report_independent_work", "identity": "independent-1", "work_key": "a-blocked", "description": "Blocked task", "owners": ["a", "b"], "status": "blocked", "update": "Waiting", "decision_id": decision}
        accepted = service.call(report)
        service.call({"op": "report_independent_work", "identity": "independent-unknown", "work_key": "b-unknown", "description": "Unknown task", "update": "Started"})
        with Terminal(service, args=["--stale-after", "5"]) as terminal:
            terminal.expect("Linked decision")
            terminal.send("v")
            terminal.expect("Pending decisions")
            terminal.send("i")
            terminal.expect("In-flight independent work")
            terminal.expect("blocked · fresh @a-blocked")
            terminal.expect("unknown · fresh @b-unknown")
            terminal.expect("Owners: a, b")
            terminal.expect(f"Pending decision: #{decision}")
            terminal.send("H")
            terminal.expect("History")
            terminal.expect("Linked decision")
            terminal.send("q")
            terminal.expect("In-flight independent work")
            terminal.expect("Owners: a, b")
            terminal.expect(f"Pending decision: #{decision}")
            terminal.expect("blocked · stale @a-blocked", timeout=9)
            service.call(dict(report, identity="independent-2", status="in_progress", update="Resumed"))
            terminal.expect("in_progress · fresh @a-blocked")
            service.call({"op": "answer_custom", "id": decision, "value": "done"})
            terminal.expect("Pending decision: none reported or pending")
            service.call({"op": "report_independent_work", "identity": "independent-done", "work_key": "a-blocked", "description": "Blocked task", "status": "completed", "update": "Done"})
            # This later update proves the screen has reconciled after completion;
            # the previous stale marker could already have been visible.
            service.call({"op": "report_independent_work", "identity": "independent-remaining", "work_key": "b-unknown", "description": "Unknown task", "update": "Remaining work"})
            screen = terminal.expect("Latest update: Remaining work")
            assert b"@b-unknown" in screen
            assert b"@a-blocked" not in screen
            assert service.call(report) == accepted
            assert [item["work_key"] for item in service.call({"op": "independent_work_page"})["items"]] == ["b-unknown"]
            terminal.send("q")
            terminal.expect("No decisions")
            terminal.quit()
    print("Independent work, unknown state, freshness, completion and retry passed")


if __name__ == "__main__":
    main()
