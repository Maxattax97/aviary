#!/usr/bin/env python3
"""Operator records read and handled states without affecting other recipients."""
from support import Service, Terminal
from terminal_reconnect import stop, restart


def main():
    with Service() as service:
        service.call({"op": "create_channel", "channel": {"name": "handling-team", "members": ["agent", "operator", "peer"]}})
        message = service.call({"op": "send_message", "message": {"identity": "operator-handling", "channel": "handling-team", "sender": "agent", "target": {"kind": "group"}, "body": "Review this message"}})["id"]
        def state(participant):
            return service.call({"op": "message_state", "id": message, "participant": participant})["state"]
        with Terminal(service) as terminal:
            terminal.expect("No decisions")
            terminal.send("i")
            terminal.expect("Review this message")
            terminal.expect("Recipient state: no state recorded")
            terminal.expect("R read")
            terminal.send("R")
            terminal.expect("Message recorded as read")
            terminal.expect("Recipient state: read")
            assert state("operator") == "read" and state("peer") == "unread"
            terminal.send("D")
            terminal.expect("Message recorded as handled")
            terminal.expect("Recipient state: handled")
            assert state("operator") == "handled" and state("peer") == "unread"
            terminal.send("R")
            terminal.expect("Message recorded as handled")
            assert state("operator") == "handled"
            terminal.send("q")
            terminal.expect("No decisions")
            terminal.quit()
        legacy = service.call({"op": "inbox_page", "participant": "operator", "offset": 0})["messages"][0]
        extended = service.call({"op": "inbox_page", "participant": "operator", "offset": 0, "include_state": True})["messages"][0]
        assert "recipient_state" not in legacy and extended["recipient_state"] == "handled"
        stop(service)
        restart(service)
        assert state("operator") == "handled" and state("peer") == "unread"
    print("Operator read and handled actions persisted independently")


if __name__ == "__main__":
    main()
