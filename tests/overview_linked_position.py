#!/usr/bin/env python3
"""Exercise linked history and overview position across a concurrent insertion."""
from support import Service, Terminal


def main():
    with Service() as service:
        decision = service.call({"op": "submit", "request": {"identity": "position-decision", "agent": "a", "question": "Position decision", "options": []}})["id"]
        description = "first " + "A" * 1120 + "READING-POSITION" + "B" * 400
        service.call({"op": "report_independent_work", "identity": "position-work", "work_key": "m-selected", "description": description, "update": "Waiting", "decision_id": decision})
        with Terminal(service) as terminal:
            terminal.expect("Position decision")
            terminal.send("v")
            terminal.expect("Pending decisions")
            terminal.send("i")
            screen = terminal.expect("@m-selected")
            assert b"READING-POSITION" not in screen
            terminal.send("\x1b[6~")  # Page Down in the selected work detail.
            terminal.expect("READING-POSITION")
            terminal.send("H")
            terminal.expect("History")
            terminal.expect("Position decision")
            service.call({"op": "report_independent_work", "identity": "position-before", "work_key": "a-new", "description": "New earlier work", "update": "Inserted"})
            terminal.send("q")
            screen = terminal.expect("@a-new")
            assert any(b"> " in line and b"@m-selected" in line for line in screen.splitlines())
            assert b"READING-POSITION" in screen
            terminal.send("q")
            terminal.expect("Position decision")
            terminal.quit()
    # The selected final item starts on page one and moves to page two.
    with Service() as service:
        decision = service.call({"op": "submit", "request": {"identity": "boundary-decision", "agent": "a", "question": "Boundary decision", "options": []}})["id"]
        for index in range(99):
            service.call({"op": "report_independent_work", "identity": f"boundary-{index}", "work_key": f"m-{index:03}", "description": "Earlier work", "update": "Active"})
        service.call({"op": "report_independent_work", "identity": "boundary-selected", "work_key": "z-selected", "description": "Selected boundary work", "update": "Waiting", "decision_id": decision})
        with Terminal(service) as terminal:
            terminal.expect("Boundary decision")
            terminal.send("v")
            terminal.expect("Pending decisions")
            terminal.send("i")
            terminal.expect("@m-000")
            terminal.send("k")  # Wrap to the final item on the only page.
            screen = terminal.expect("@z-selected")
            assert any(b"> " in line and b"@z-selected" in line for line in screen.splitlines())
            terminal.send("H")
            terminal.expect("History")
            service.call({"op": "report_independent_work", "identity": "boundary-inserted", "work_key": "a-inserted", "description": "Inserted before selected", "update": "Active"})
            # Require a post-insertion version of the selected item's detail;
            # its key alone is also present on the stale, pre-insertion screen.
            service.call({"op": "report_independent_work", "identity": "boundary-refreshed", "work_key": "z-selected", "description": "Selected boundary work", "update": "Post-insertion marker", "decision_id": decision})
            terminal.send("q")
            screen = terminal.expect("Post-insertion marker")
            assert any(b"> " in line and b"@z-selected" in line for line in screen.splitlines())
            terminal.send("b")
            terminal.expect("@a-inserted")
            terminal.send("n")
            terminal.expect("@z-selected")
            terminal.send("H")
            terminal.expect("Boundary decision")
            terminal.send("q")
            terminal.expect("@z-selected")
            terminal.send("q")
            terminal.quit()
    # Resolving an earlier shared item moves the selected item back a page.
    with Service() as service:
        decision = service.call({"op": "submit", "request": {"identity": "shared-boundary-decision", "agent": "a", "question": "Shared boundary decision", "options": []}})["id"]
        earlier = []
        for index in range(100):
            earlier.append(service.call({"op": "submit_work", "work": {"identity": f"shared-boundary-{index}", "body": f"Earlier work {index}"}})["id"])
        selected = service.call({"op": "submit_work", "work": {"identity": "shared-boundary-selected", "body": "Selected shared boundary"}})["id"]
        service.call({"op": "report_shared_work", "identity": "shared-boundary-report", "id": selected,
                      "owners": ["a"], "status": "blocked", "update": "Waiting", "decision_id": decision})
        with Terminal(service) as terminal:
            terminal.expect("Shared boundary decision")
            terminal.send("v")
            terminal.expect("Pending decisions")
            terminal.send("s")
            terminal.expect("Earlier work 0")
            terminal.send("n")
            terminal.expect("Selected shared boundary")
            terminal.send("H")
            terminal.expect("History")
            claim = service.call({"op": "claim_work", "id": earlier[0], "participant": "a", "identity": "shared-boundary-claim"})
            service.call({"op": "resolve_work", "id": earlier[0], "participant": "a", "generation": claim["generation"],
                          "identity": "shared-boundary-resolve", "result": "Done"})
            service.call({"op": "report_shared_work", "identity": "shared-boundary-refreshed", "id": selected,
                          "owners": ["a"], "status": "blocked", "update": "Shared post-removal marker", "decision_id": decision})
            terminal.send("q")
            screen = terminal.expect("Shared post-removal marker")
            assert any(b"> " in line and f"#{selected}".encode() in line for line in screen.splitlines()), screen
            terminal.send("q")
            terminal.quit()
    # A removed selected item in a multi-page view must not silently turn a
    # stale page into a different selection when absence cannot be confirmed.
    with Service() as service:
        decision = service.call({"op": "submit", "request": {"identity": "removed-decision", "agent": "a", "question": "Removed decision", "options": []}})["id"]
        service.call({"op": "report_independent_work", "identity": "removed-selected", "work_key": "a-selected",
                      "description": "Selected work", "update": "Waiting", "decision_id": decision})
        for index in range(101):
            service.call({"op": "report_independent_work", "identity": f"remaining-{index}", "work_key": f"z-{index:03}",
                          "description": "Remaining work", "update": "Active"})
        with Terminal(service) as terminal:
            terminal.expect("Removed decision")
            terminal.send("v")
            terminal.expect("Pending decisions")
            terminal.send("i")
            terminal.expect("@a-selected")
            terminal.send("H")
            terminal.expect("History")
            service.call({"op": "report_independent_work", "identity": "removed-completed", "work_key": "a-selected",
                          "description": "Selected work", "status": "completed", "update": "Done"})
            terminal.send("q")
            terminal.expect("Selected work could not be located")
            terminal.send("R")
            terminal.expect("Selected work could not be located")
            terminal.send("q")
            terminal.expect("Removed decision")
            terminal.quit()
    print("Linked history retained work position across insertion and removal; uncertain selection is explicit")


if __name__ == "__main__":
    main()
