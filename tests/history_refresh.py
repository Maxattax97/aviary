#!/usr/bin/env python3
"""Refresh open history on change hints and after reconnection."""
from support import Service, Terminal
from terminal_reconnect import restart, stop


def main():
    with Service() as service:
        service.call({"op": "create_channel", "channel": {"name": "all", "members": ["operator", "agent"]}})
        service.call({"op": "submit", "request": {"identity": "refresh-history-d", "agent": "agent", "question": "History root", "activity": "refresh-history", "options": []}})
        def message(identity, body):
            return {"op": "send_message", "message": {"identity": identity, "channel": "all", "sender": "agent", "target": {"kind": "participant", "name": "operator"}, "body": body, "activity": "refresh-history"}}
        service.call(message("refresh-history-m1", "First linked message"))
        with Terminal(service) as terminal:
            terminal.expect("History root")
            terminal.send("H")
            terminal.expect("History | decisions")
            terminal.send("2")
            terminal.expect("First linked message")
            service.call(message("refresh-history-m2", "Arrived while history open"))
            terminal.expect("Arrived while history open", timeout=10)
            stop(service)
            terminal.expect("History unavailable", timeout=8)
            restart(service)
            terminal.expect("Arrived while history open", timeout=10)
            terminal.send("q")
            terminal.expect("History root")
            terminal.quit()
    print("Open history refreshed on change and recovered after service restart")


if __name__ == "__main__":
    main()
