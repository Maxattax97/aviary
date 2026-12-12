#!/usr/bin/env python3
"""Filter the operator inbox by recorded handling state."""
from support import Service, Terminal
from terminal_reconnect import stop, restart


def main():
    with Service() as service:
        service.call({"op": "create_channel", "channel": {"name": "pending-team", "members": ["agent", "operator"]}})
        ids = []
        for name in ("Already handled", "Pending one", "Pending two"):
            ids.append(service.call({"op": "send_message", "message": {"identity": name, "channel": "pending-team", "sender": "agent", "target": {"kind": "participant", "name": "operator"}, "body": name}})["id"])
        service.call({"op": "set_message_state", "id": ids[0], "participant": "operator", "state": "handled"})
        service.call({"op": "set_message_state", "id": ids[2], "participant": "operator", "state": "read"})
        with Terminal(service) as terminal:
            terminal.expect("No decisions")
            terminal.send("i")
            terminal.expect("Already handled")
            terminal.send("U")
            terminal.expect("unhandled")
            screen = terminal.expect("Pending one")
            assert b"Already handled" not in screen
            terminal.send("S")
            service.wait_for(lambda: service.call({"op": "operator_seen_state", "kind": "message", "id": ids[1]})["state"] == "seen", "pending message seen")
            terminal.expect("[seen]")
            legacy = service.call({"op": "pending_inbox_page", "participant": "operator", "offset": 0})["messages"][0]
            enriched = service.call({"op": "pending_inbox_page", "participant": "operator", "offset": 0, "include_seen": True})["messages"][0]
            assert "operator_seen" not in legacy and enriched["operator_seen"]["seen_revision"] == enriched["operator_seen"]["revision"]
            assert service.call({"op": "message_state", "id": ids[1], "participant": "operator"})["state"] == "unread"
            terminal.send("D")
            terminal.expect("Message recorded as handled")
            screen = terminal.expect("Pending two")
            assert b"Pending one" not in screen
            terminal.expect("Recipient state: read")
            terminal.send("U")
            terminal.expect("Already handled")
            terminal.send("q")
            terminal.expect("No decisions")
            terminal.quit()
        stop(service)
        restart(service)
        assert service.call({"op": "operator_seen_state", "kind": "message", "id": ids[1]})["state"] == "seen"
        assert service.call({"op": "message_state", "id": ids[1], "participant": "operator"})["state"] == "handled"
        assert service.call({"op": "message_state", "id": ids[2], "participant": "operator"})["state"] == "read"
    print("Unhandled inbox filters recorded handled messages and refreshes after handling")


if __name__ == "__main__":
    main()
