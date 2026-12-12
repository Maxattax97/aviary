#!/usr/bin/env python3
"""Exercise explicit seen markers in the inbox and notices."""
from support import Service, Terminal
from seen_decision_terminal import no_badges


def main(columns):
    with Service() as service:
        service.call({"op": "create_channel", "channel": {"name": "team", "members": ["operator", "a"]}})
        message = service.call({"op": "send_message", "message": {"identity": "seen-ui-message", "channel": "team", "sender": "a", "target": {"kind": "participant", "name": "operator"}, "body": "Message to inspect"}})["id"]
        notice = service.call({"op": "submit_notice", "notice": {"identity": "seen-ui-notice", "agent": "a", "work": "Notice to inspect", "result": "done"}})["id"]
        with Terminal(service, columns=columns) as terminal:
            terminal.expect("No decisions")
            terminal.send("i")
            terminal.expect("Message to inspect")
            terminal.expect("[unseen]")
            assert service.call({"op": "operator_seen_state", "kind": "message", "id": message})["state"] == "unseen"
            terminal.send("S")
            service.wait_for(lambda: service.call({"op": "operator_seen_state", "kind": "message", "id": message})["state"] == "seen", "message seen")
            terminal.expect("[seen]")
            terminal.send("n")
            no_badges(terminal.expect("Notice to inspect"))
            assert service.call({"op": "operator_seen_state", "kind": "notice", "id": notice})["state"] == "unseen"
            terminal.send("S")
            service.wait_for(lambda: service.call({"op": "operator_seen_state", "kind": "notice", "id": notice})["state"] == "seen", "notice seen")
            no_badges(terminal.expect("Notice to inspect"))
            terminal.send("q")
            terminal.quit()
        with Terminal(service, columns=columns) as terminal:
            terminal.send("i")
            terminal.expect("[seen]")
            terminal.send("n")
            no_badges(terminal.expect("Notice to inspect"))
            assert service.call({"op": "operator_seen_state", "kind": "notice", "id": notice})["state"] == "seen"
            terminal.send("q")
            terminal.quit()
    print("Inbox markers and notice seen state without badges passed")


if __name__ == "__main__":
    for columns in (40, 100):
        main(columns)
