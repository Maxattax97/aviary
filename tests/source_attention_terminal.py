#!/usr/bin/env python3
"""Operator source counts and explicit feedback in the terminal."""
from support import Service, Terminal
from terminal_reconnect import stop, restart


def main():
    with Service() as service:
        service.call({"op": "create_channel", "channel": {"name": "team", "members": ["alpha", "beta"]}})
        for i in range(2):
            service.call({"op": "send_message", "message": {"identity": f"source-a-{i}", "channel": "team", "sender": "alpha", "target": {"kind": "participant", "name": "beta"}, "body": "Hello"}})
        service.call({"op": "send_message", "message": {"identity": "source-b", "channel": "team", "sender": "beta", "target": {"kind": "participant", "name": "alpha"}, "body": "Hi"}})
        with Terminal(service) as terminal:
            terminal.expect("Decisions")
            terminal.send("v")
            terminal.expect("z Sources")
            terminal.send("z")
            terminal.expect("Source: alpha")
            terminal.expect("Messages: 2")
            terminal.expect("Last 24 hours: 2")
            terminal.expect("Time unknown or in future: 0")
            terminal.expect("Enter records")
            terminal.send("\r")
            terminal.expect("Source records: alpha")
            terminal.expect("Hello")
            terminal.send("\r")
            terminal.expect("History | messages")
            terminal.expect("Hello")
            terminal.send("q")
            terminal.expect("Source records: alpha")
            terminal.send("\x1b")
            terminal.expect("Source: alpha")
            terminal.send("j")
            terminal.expect("Source: beta")
            terminal.expect("Messages: 1")
            terminal.send("f")
            terminal.expect("Mark source unhelpful")
            terminal.send("Repeated requests\r")
            terminal.expect("Unhelpful (operator reported)", timeout=10)
            terminal.expect("Repeated requests")
            stop(service)
            terminal.expect("Unavailable: live connection disconnected", timeout=8)
            restart(service)
            terminal.expect("Repeated requests", timeout=10)
            terminal.send("x")
            terminal.expect("Clear source feedback")
            terminal.send("\r")
            terminal.expect("Cleared (operator reported)", timeout=10)
            terminal.send("q")
            terminal.expect("Decisions")
            terminal.quit()
        rows = service.call({"op": "source_attention_page"})["sources"]
        assert rows[1]["source"] == "beta" and not rows[1]["feedback"]["unhelpful"]
    with Service() as service:
        for i in range(101):
            service.call({"op": "set_source_feedback", "identity": f"source-page-{i}", "source": f"agent-{i:03}", "unhelpful": True, "note": "Review"})
        with Terminal(service) as terminal:
            terminal.expect("Decisions")
            terminal.send("v")
            terminal.expect("z Sources")
            terminal.send("z")
            terminal.expect("Source: agent-000")
            terminal.send("n")
            terminal.expect("Source: agent-100")
            terminal.send("b")
            terminal.expect("Source: agent-000")
            terminal.send("q")
            terminal.expect("Decisions")
            terminal.quit()
    print("Terminal source counts, explicit feedback, clear and reconnect passed")


if __name__ == "__main__":
    main()
