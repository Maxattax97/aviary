#!/usr/bin/env python3
"""Exercise objective weighting, override precedence and the operator control."""
import time

from support import Service, Terminal
from terminal_reconnect import stop, restart


def main():
    with Service() as service:
        service.call({"op": "create_project", "id": "focus", "description": "Primary work", "status": "in_progress", "priority": 2})
        first = service.call({"op": "submit", "request": {"identity": "objective-first", "agent": "a", "question": "Other work", "importance": 2, "options": []}})["id"]
        focused = service.call({"op": "submit", "request": {"identity": "objective-focused", "agent": "a", "question": "Focused work", "importance": 0, "options": []}})["id"]
        service.call({"op": "associate_decision", "id": focused, "project_id": "focus"})
        def queue(op):
            return service.call({"op": op})["requests"]
        assert [x["id"] for x in queue("decision_queue")] == [first, focused]
        before = service.call({"op": "operator_record_snapshot", "kind": "decision", "id": focused})
        with Terminal(service) as terminal:
            terminal.expect("Other work")
            terminal.send("vp")
            terminal.expect("Primary work")
            terminal.expect("Objective: none")
            terminal.send("o")
            terminal.expect("Objective: focus", timeout=10)
            terminal.expect("Action accepted", timeout=10)
            weighted = service.call({"op": "operator_record_snapshot", "kind": "decision", "id": focused})
            assert weighted["record"]["importance"] == 3 and weighted["revision"] > before["revision"]
            service.wait_for(lambda: queue("decision_queue")[0]["id"] == focused, "objective queue order")
            for op in ("decision_queue", "grouped_decision_queue", "list", "list_page"):
                page = queue(op)
                assert [x["id"] for x in page] == [focused, first], (op, page)
                assert page[0]["importance"] == 3
            filtered = service.call({"op":"filtered_grouped_decision_queue", "max_importance": 2})["requests"]
            assert [x["id"] for x in filtered] == [first]
            service.call({"op": "set_importance", "id": focused, "importance": 2})
            overridden = service.call({"op": "operator_record_snapshot", "kind": "decision", "id": focused})
            assert overridden["record"]["importance"] == 2 and overridden["revision"] > weighted["revision"]
            service.call({"op": "set_importance", "id": focused, "importance": 1})
            assert [x["id"] for x in queue("decision_queue")] == [first, focused]
            assert service.call({"op":"clear_importance", "id":focused})["importance"] == 3
            assert service.run({"op":"set_primary_objective", "project_id": None, "expected_revision": 0}).returncode != 0
            stop(service)
            terminal.expect("Unavailable: live connection disconnected", timeout=8)
            restart(service)
            terminal.expect("Objective: focus", timeout=12)
            time.sleep(0.5)
            terminal.send("o")
            terminal.expect("Objective: none", timeout=10)
            service.wait_for(lambda: [x["id"] for x in queue("decision_queue")] == [first, focused], "cleared objective")
            terminal.send("o")
            terminal.expect("Objective: focus", timeout=10)
            service.call({"op": "update_project", "id": "focus", "description": "Primary work", "status": "completed", "priority": 2})
            terminal.expect("No in-flight projects", timeout=10)
            terminal.expect("Objective: focus")
            terminal.send("o")
            terminal.expect("Objective: none", timeout=10)
            terminal.send("q")
            terminal.expect("Other work")
            terminal.quit()
    print("Objective selection, weighting, override, stale update and restart passed")


if __name__ == "__main__":
    main()
