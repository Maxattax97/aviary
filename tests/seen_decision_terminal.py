#!/usr/bin/env python3
"""Exercise durable decision seen markers through the operator terminal."""
from support import Service, Terminal


def main():
    with Service() as service:
        first = service.call({"op": "submit", "request": {"identity": "seen-ui-first", "agent": "a", "question": "First seen item", "options": [], "importance": 5}})["id"]
        second = service.call({"op": "submit", "request": {"identity": "seen-ui-second", "agent": "b", "question": "Second unseen item", "options": [], "importance": 1}})["id"]
        with Terminal(service) as terminal:
            terminal.expect("[U]")
            terminal.expect("First seen item")
            terminal.send("c")
            terminal.expect("Decision details")
            service.wait_for(lambda: service.call({"op": "operator_seen_state", "kind": "decision", "id": first})["state"] == "seen", "first decision seen")
            assert service.call({"op": "operator_seen_state", "kind": "decision", "id": second})["state"] == "unseen"
            terminal.send("q")
            terminal.expect("[S]")
            service.call({"op": "set_importance", "id": first, "importance": 4})
            terminal.expect("[C]")
            terminal.quit()
        with Terminal(service) as terminal:
            terminal.expect("[C]")
            terminal.expect("[U]")
            terminal.send("l")
            terminal.expect("Second unseen item")
            terminal.send("h")
            terminal.send("c")
            terminal.expect("Decision details")
            service.wait_for(lambda: service.call({"op": "operator_seen_state", "kind": "decision", "id": first})["state"] == "seen", "changed decision seen")
            terminal.send("q")
            terminal.quit()
    print("Decision seen, changed and restart markers passed")


if __name__ == "__main__":
    main()
