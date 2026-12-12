#!/usr/bin/env python3
"""Observe an outcome in an already open timeline and after reconnect."""
from support import Service, Terminal
from terminal_reconnect import restart, stop


def main():
    with Service() as service:
        decision = service.call({"op": "submit", "request": {"identity": "live-outcome", "agent": "a", "question": "Proceed?", "options": []}})["id"]
        with Terminal(service) as terminal:
            terminal.expect("Proceed?")
            terminal.send("H")
            terminal.expect("History | decisions")
            terminal.send("5")
            terminal.expect("History | timeline")
            service.call({"op": "answer_custom", "id": decision, "value": "Proceed now"})
            terminal.expect(f"Decision #{decision} answered: Proceed now", timeout=10)
            stop(service)
            terminal.expect("History unavailable", timeout=8)
            restart(service)
            terminal.expect(f"Decision #{decision} answered: Proceed now", timeout=10)
            terminal.send("q")
            terminal.expect("No decisions")
            terminal.quit()
    print("Open timeline refreshed outcome and recovered it after restart")


if __name__ == "__main__":
    main()
