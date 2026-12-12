#!/usr/bin/env python3
"""Exercise terminal visibility of unanswered messages and failure notices."""
from support import Service, Terminal
from terminal_reconnect import stop, restart


def main():
    with Service() as service:
        service.call({"op": "create_channel", "channel": {"name": "team", "members": ["a", "b"]}})
        def send(identity, body, context):
            return service.call({"op": "send_message", "message": {"identity": identity, "channel": "team", "sender": "a", "target": {"kind": "participant", "name": "b"}, "body": body, "context": context, "expects_reply": True}})["id"]
        first = send("waiting-one", "Inspect artifact", "work-41")
        second = send("waiting-two", "Review change", "work-42")
        service.call({"op": "submit_notice", "notice": {"identity": "failure-notice", "agent": "a", "work": "Delivery failure work-43", "result": "Explicit rejection at destination"}})
        with Terminal(service) as terminal:
            terminal.expect("Decisions")
            terminal.send("v")
            terminal.expect("w Awaiting responses")
            terminal.send("w")
            terminal.expect("Awaiting responses")
            terminal.expect("delivery status unknown")
            terminal.expect("work-41")
            terminal.send("j")
            terminal.expect("work-42")
            service.call({"op": "reply_message", "reply": {"identity": "waiting-reply", "request_id": second, "sender": "b", "body": "Done"}})
            terminal.expect("work-41", timeout=10)
            stop(service)
            terminal.expect("Unavailable: live connection disconnected", timeout=8)
            restart(service)
            terminal.expect("work-41", timeout=10)
            terminal.send("q")
            terminal.expect("Decisions")
            terminal.send("n")
            terminal.expect("Delivery failure work-43")
            terminal.expect("Explicit rejection")
            terminal.send("q")
            terminal.expect("Decisions")
            terminal.quit()
        assert service.call({"op": "unanswered_messages_page"})["messages"][0]["id"] == first
    with Service() as service:
        service.call({"op": "create_channel", "channel": {"name": "team", "members": ["a", "b"]}})
        for i in range(101):
            service.call({"op": "send_message", "message": {"identity": f"waiting-page-{i}", "channel": "team", "sender": "a", "target": {"kind": "participant", "name": "b"}, "body": f"Item {i}", "expects_reply": True}})
        with Terminal(service) as terminal:
            terminal.expect("Decisions")
            terminal.send("v")
            terminal.expect("w Awaiting responses")
            terminal.send("w")
            terminal.expect("Item 0")
            terminal.send("n")
            terminal.expect("Item 100")
            terminal.send("b")
            terminal.expect("Item 0")
            terminal.send("q")
            terminal.expect("Decisions")
            terminal.quit()
    print("Terminal distinguishes waiting responses from failure reports and recovers on restart")


if __name__ == "__main__":
    main()
