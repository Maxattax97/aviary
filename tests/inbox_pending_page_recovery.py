#!/usr/bin/env python3
"""Recover an earlier unhandled page when its final later item is handled."""
from support import Service, Terminal


def main():
    with Service() as service:
        service.call({"op": "create_channel", "channel": {"name": "page-team", "members": ["agent", "operator"]}})
        ids = []
        for marker in ["FIRST_PENDING"] + [f"PENDING_{n}" for n in range(1, 9)] + ["LAST_PENDING"]:
            ids.append(service.call({"op": "send_message", "message": {"identity": marker, "channel": "page-team", "sender": "agent", "target": {"kind": "participant", "name": "operator"}, "body": marker + "x" * 100_000}})["id"])
        first = service.call({"op": "pending_inbox_page", "participant": "operator", "offset": 0})
        assert first["next_offset"] == 9
        with Terminal(service) as terminal:
            terminal.expect("No decisions")
            terminal.send("i")
            terminal.expect("FIRST_PENDING")
            terminal.send("U")
            terminal.expect("unhandled")
            terminal.expect("FIRST_PENDING")
            for _ in range(9):
                terminal.send("l")
            terminal.expect("LAST_PENDING")
            terminal.send("D")
            terminal.expect("Message recorded as handled")
            terminal.expect("PENDING_8")
            terminal.send("q")
            terminal.expect("No decisions")
            terminal.quit()
        assert service.call({"op": "message_state", "id": ids[0], "participant": "operator"})["state"] == "unread"
        assert service.call({"op": "message_state", "id": ids[-1], "participant": "operator"})["state"] == "handled"
    print("Empty later unhandled page returned to earlier outstanding message")


if __name__ == "__main__":
    main()
