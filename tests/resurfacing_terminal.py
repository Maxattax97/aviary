#!/usr/bin/env python3
"""Exercise live resurfacing and acknowledgment in the real terminal."""
from support import Service, Terminal
from terminal_reconnect import restart, stop


def main():
    with Service() as service:
        request = {"identity": "terminal-resurface", "agent": "a", "question": "Review this later", "options": ["yes"]}
        identifier = service.call({"op": "submit", "request": request})["id"]
        with Terminal(service) as terminal:
            terminal.expect("Review this later")
            terminal.send("r")
            terminal.expect("Policy: disabled")
            terminal.expect("No due decisions")
            service.call({"op": "set_resurfacing_policy", "interval_seconds": 4, "max_importance": 0})
            terminal.expect("Policy: every 4s")
            terminal.expect("Review this later", timeout=10)
            terminal.expect("[U]")
            terminal.send("c")
            terminal.expect("Decision details")
            service.wait_for(lambda: service.call({"op": "operator_seen_state", "kind": "decision", "id": identifier})["state"] == "seen", "resurfaced decision seen")
            terminal.send("q")
            terminal.expect("[S]")
            terminal.send("j\rdraft\x0f")
            terminal.expect("Answer draft suspended")
            terminal.send("q")
            terminal.expect("Resume or discard the held answer")
            terminal.send("\x0f")
            terminal.expect("draft")
            terminal.send("\x1b")
            terminal.expect("a acknowledges")
            terminal.send("a")
            terminal.expect("decision remains pending")
            terminal.expect("No due decisions")
            assert service.call({"op": "get", "id": identifier})["answer"] is None
            terminal.expect("Review this later", timeout=10)
            stop(service)
            terminal.expect("Policy: unavailable")
            restart(service)
            terminal.expect("Policy: every 4s")
            terminal.expect("Review this later")
            terminal.send("\r")
            terminal.expect("Action accepted")
            assert service.call({"op": "get", "id": identifier})["answer"]["value"] == "yes"
            terminal.expect("No due decisions")
            terminal.send("r")
            terminal.expect("Decisions")
            terminal.expect("No decisions")
            terminal.quit()
    print("Resurfacing policy, live due boundary, acknowledgment and return passed")


if __name__ == "__main__":
    main()
