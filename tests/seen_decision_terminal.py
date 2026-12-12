#!/usr/bin/env python3
"""Exercise durable decision seen state without queue or detail badges."""
from support import Service, Terminal


def no_badges(screen):
    for badge in (b"[U]", b"[S]", b"[C]", b"[?]", b"[unseen]", b"[seen]", b"[changed]"):
        assert badge not in screen, screen


def main(columns):
    with Service() as service:
        first = service.call({"op": "submit", "request": {"identity": "seen-ui-first", "agent": "a", "question": "First seen item", "options": [], "importance": 5}})["id"]
        second = service.call({"op": "submit", "request": {"identity": "seen-ui-second", "agent": "b", "question": "Second unseen item", "options": [], "importance": 1}})["id"]
        with Terminal(service, columns=columns) as terminal:
            no_badges(terminal.expect("First seen item"))
            terminal.send("c")
            no_badges(terminal.expect("Decision details"))
            service.wait_for(lambda: service.call({"op": "operator_seen_state", "kind": "decision", "id": first})["state"] == "seen", "first decision seen")
            assert service.call({"op": "operator_seen_state", "kind": "decision", "id": second})["state"] == "unseen"
            terminal.send("q")
            no_badges(terminal.expect("First seen item"))
            service.call({"op": "set_importance", "id": first, "importance": 4})
            service.wait_for(lambda: service.call({"op": "operator_seen_state", "kind": "decision", "id": first})["state"] == "changed", "decision changed")
            no_badges(terminal.expect("First seen item"))
            terminal.quit()
        with Terminal(service, columns=columns) as terminal:
            no_badges(terminal.expect("First seen item"))
            assert service.call({"op": "operator_seen_state", "kind": "decision", "id": first})["state"] == "changed"
            assert service.call({"op": "operator_seen_state", "kind": "decision", "id": second})["state"] == "unseen"
            terminal.send("l")
            terminal.expect("Second unseen item")
            terminal.send("h")
            terminal.send("c")
            no_badges(terminal.expect("Decision details"))
            service.wait_for(lambda: service.call({"op": "operator_seen_state", "kind": "decision", "id": first})["state"] == "seen", "changed decision seen")
            terminal.send("q")
            terminal.quit()
    print("Decision seen state persists without queue or detail badges")


if __name__ == "__main__":
    for columns in (40, 100):
        main(columns)
