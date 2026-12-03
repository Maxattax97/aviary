#!/usr/bin/env python3
"""Inspect recorded recipient state in message history, including failure and paging."""
from support import Service, Terminal
from terminal_reconnect import restart, stop


def open_history(terminal, message):
    terminal.send("g")
    terminal.expect("History lookup")
    terminal.send("m" + str(message) + "\r")
    terminal.expect("History | decisions")
    terminal.send("4")
    terminal.expect("History | recipients")


def main():
    with Service() as service:
        service.call({"op": "create_channel", "channel": {"name": "all", "members": ["operator", "reader", "handler", "quiet"]}})
        message = service.call({"op": "send_message", "message": {"identity": "receipt-ui", "channel": "all", "sender": "operator", "target": {"kind": "group"}, "body": "Group update"}})["id"]
        service.call({"op": "set_message_state", "id": message, "participant": "reader", "state": "read"})
        service.call({"op": "set_message_state", "id": message, "participant": "handler", "state": "handled"})
        with Terminal(service) as terminal:
            terminal.expect("No decisions")
            open_history(terminal, message)
            terminal.expect("audience 3")
            terminal.expect("Unacknowledged: no state recorded")
            terminal.expect("handler · handled")
            terminal.expect("quiet · unacknowledged")
            terminal.expect("reader · read")
            service.call({"op": "set_message_state", "id": message, "participant": "quiet", "state": "read"})
            terminal.send("R")
            terminal.expect("quiet · read")
            stop(service)
            terminal.send("R")
            terminal.expect("History unavailable", timeout=8)
            restart(service)
            terminal.send("R")
            terminal.expect("quiet · read", timeout=8)
            terminal.send("q")
            terminal.expect("No decisions")
            terminal.quit()
        participants = ["operator"] + [f"agent-{i:03}" for i in range(105)]
        service.call({"op": "create_channel", "channel": {"name": "large", "members": participants}})
        large = service.call({"op": "send_message", "message": {"identity": "receipt-ui-large", "channel": "large", "sender": "operator", "target": {"kind": "group"}, "body": "Large group"}})["id"]
        with Terminal(service) as terminal:
            terminal.expect("No decisions")
            open_history(terminal, large)
            terminal.expect("audience 105")
            terminal.expect("agent-000 · unacknowledged")
            terminal.send("]")
            terminal.expect("agent-104 · unacknowledged")
            terminal.send("[")
            terminal.expect("agent-099 · unacknowledged")
            terminal.send("\x1b[H")
            terminal.expect("agent-000 · unacknowledged")
            terminal.send("q")
            terminal.expect("No decisions")
            terminal.quit()
    print("Recipient history shows recorded states, paging, refresh and recovery")


if __name__ == "__main__":
    main()
