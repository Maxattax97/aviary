#!/usr/bin/env python3
"""Show recipient-state changes in an open timeline and after restart."""
from support import Service, Terminal
from terminal_reconnect import restart, stop


def main():
    with Service() as service:
        service.call({"op": "create_channel", "channel": {"name": "team", "members": ["a", "b"]}})
        message = service.call({"op": "send_message", "message": {"identity": "timeline-recipient-live", "channel": "team", "sender": "a", "target": {"kind": "participant", "name": "b"}, "body": "Review"}})["id"]
        with Terminal(service) as terminal:
            terminal.expect("No decisions")
            terminal.send(f"gm{message}\r")
            terminal.expect("History | decisions")
            terminal.send("5")
            terminal.expect("History | timeline")
            service.call({"op": "set_message_state", "id": message, "participant": "b", "state": "read"})
            terminal.expect("b recorded as read", timeout=10)
            service.call({"op": "set_message_state", "id": message, "participant": "b", "state": "handled"})
            terminal.expect("b recorded as handled", timeout=10)
            stop(service)
            terminal.expect("History unavailable", timeout=8)
            restart(service)
            terminal.expect("b recorded as handled", timeout=10)
            terminal.send("q")
            terminal.expect("No decisions")
            terminal.quit()
    print("Open timeline refreshed recipient states and recovered after restart")


if __name__ == "__main__":
    main()
