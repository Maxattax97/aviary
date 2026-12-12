#!/usr/bin/env python3
"""Inspect and explicitly mark retained history record snapshots."""
from support import Service, Terminal


def main():
    with Service() as service:
        decision = service.call({"op": "submit", "request": {"identity": "history-seen", "agent": "a", "question": "Historical decision", "options": []}})["id"]
        service.call({"op": "answer_custom", "id": decision, "value": "done"})
        with Terminal(service) as terminal:
            terminal.expect("No decisions")
            terminal.send(f"gd{decision}\r")
            terminal.expect("History | decisions")
            terminal.send("V")
            screen = terminal.expect("History | record")
            assert b"unseen" not in screen and b"seen" not in screen.split(b"\n", 1)[0]
            terminal.expect("Historical decision")
            terminal.send("S")
            service.wait_for(lambda: service.call({"op": "operator_seen_state", "kind": "decision", "id": decision})["state"] == "seen", "history record seen")
            terminal.expect("Historical decision")
            terminal.send("q")
            terminal.quit()
        with Terminal(service) as terminal:
            terminal.expect("No decisions")
            terminal.send(f"gd{decision}\r")
            terminal.expect("History | decisions")
            terminal.send("V")
            screen = terminal.expect("History | record")
            assert b"unseen" not in screen and b"seen" not in screen.split(b"\n", 1)[0]
            assert service.call({"op": "operator_seen_state", "kind": "decision", "id": decision})["state"] == "seen"
            terminal.send("q")
            terminal.quit()
    print("History record seen state and terminal restart passed")


if __name__ == "__main__":
    main()
