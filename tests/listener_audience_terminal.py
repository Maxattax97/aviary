#!/usr/bin/env python3
"""Show group and linked-message listener evidence in the operator terminal."""
from support import Service, Terminal
from zeromq_interop import Dealer


def main():
    with Service() as service:
        service.call({"op": "create_channel", "channel": {"name": "all", "members": ["operator", "a", "b"]}})
        service.call({"op": "submit", "request": {"identity": "listener-ui-decision", "agent": "a", "question": "Proceed?", "options": []}})
        service.call({"op": "send_message", "message": {"identity": "listener-ui-request", "channel": "all", "sender": "a", "target": {"kind": "participant", "name": "operator"}, "body": "Reply needed", "expects_reply": True}})
        handle_id = service.call({"op": "send_message", "message": {"identity": "listener-ui-handle", "channel": "all", "sender": "a", "target": {"kind": "participant", "name": "operator"}, "body": "Handle needed"}})["id"]
        listener = Dealer(service.address)
        listener.send("listener", {"op": "subscribe_inbox_changes", "participant": "a"}, version=2)
        assert listener.receive(version=2)["result"]["watching"] is True
        try:
            with Terminal(service) as terminal:
                terminal.expect("Proceed?")
                terminal.send("m")
                terminal.expect("Destination: all · group")
                terminal.send("Group update\r")
                terminal.expect("Instruction sent · audience 2 · audience listener labels: 1")
                terminal.send("f")
                terminal.expect("Compose follow-up")
                terminal.send("Follow up\r")
                terminal.expect("Follow-up sent · audience 1 · listener connection observed")
                terminal.send("i")
                terminal.expect("Reply needed")
                terminal.send("r")
                terminal.expect("Retry identity")
                terminal.send("audience-ui-reply\r")
                terminal.expect("Reply text")
                terminal.send("Answer\r")
                terminal.expect("Review reply")
                terminal.send("\r")
                terminal.expect("Reply sent · audience 1 · listener connection observed")
                terminal.send("l")
                terminal.expect("Handle needed")
                terminal.send("A")
                terminal.expect("Retry identity")
                terminal.send("listener-handle-reply\r")
                terminal.expect("Reply text")
                terminal.send("Handled\r")
                terminal.expect("Review reply and mark handled")
                terminal.send("\r")
                service.wait_for(lambda: service.call({"op": "message_state", "id": handle_id, "participant": "operator"})["state"] == "handled", "handling accepted")
                terminal.expect("Message handled and reply sent · listener connection observed")
                terminal.send("q")
                terminal.expect("Proceed?")
                terminal.quit()
        finally:
            listener.close()
    print("Terminal displays group, follow-up and reply listener evidence")


if __name__ == "__main__":
    main()
