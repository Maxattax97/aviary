#!/usr/bin/env python3
"""Operator atomically handles a group message with a linked reply."""
from support import Service, Terminal
from terminal_reconnect import stop, restart


def main():
    with Service() as service:
        service.call({"op": "create_channel", "channel": {"name": "handle-reply", "members": ["agent", "operator", "peer"]}})
        message = service.call({"op": "send_message", "message": {"identity": "handle-reply-original", "channel": "handle-reply", "sender": "agent", "target": {"kind": "group"}, "body": "Please review"}})["id"]
        action = {"op": "handle_message", "identity": "operator-handle-reply", "id": message, "participant": "operator", "reply": "Reviewed"}
        with Terminal(service) as terminal:
            terminal.expect("No decisions")
            terminal.send("i")
            terminal.expect("Please review")
            terminal.send("A")
            terminal.expect("Retry identity")
            terminal.send("operator-handle-reply\r")
            terminal.expect("Reply text")
            terminal.send("Reviewed\r")
            terminal.expect("Review reply and mark handled")
            terminal.expect("agent")
            assert service.call({"op": "message_state", "id": message, "participant": "operator"})["state"] == "unread"
            terminal.send("\r")
            terminal.expect("Message handled and reply sent")
            terminal.expect("Recipient state: handled")
            assert service.call({"op": "message_state", "id": message, "participant": "peer"})["state"] == "unread"
            terminal.send("q")
            terminal.expect("No decisions")
            terminal.quit()
        retry = service.call(action)
        assert retry["state"] == "handled" and retry["reply_id"] > 0
        messages = service.call({"op": "inbox_page", "participant": "agent", "offset": 0})["messages"]
        assert len(messages) == 1 and messages[0]["id"] == retry["reply_id"] and messages[0]["message"]["body"] == "Reviewed"
        stop(service)
        restart(service)
        assert service.call(action) == retry
        history = service.call({"op": "history_page", "kind": "message", "id": message, "section": "messages", "offset": 0})["messages"]
        assert any(item["id"] == retry["reply_id"] for item in history)
    print("Operator handled and replied atomically, with retry and restart")


if __name__ == "__main__":
    main()
