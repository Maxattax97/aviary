#!/usr/bin/env python3
"""Exercise direct primary-view shortcuts and text-entry focus on a PTY."""
from support import Service, Terminal


def main():
    with Service() as service:
        service.call({"op": "create_channel", "channel": {"name": "all", "members": ["operator", "a"]}})
        request_id = service.call({"op": "submit", "request": {"identity": "navigation-decision", "agent": "a", "question": "Navigate decision", "options": []}})["id"]
        with Terminal(service) as terminal:
            terminal.expect("Navigate decision")
            for view in ("Decisions", "Operator inbox", "Completion notices"):
                terminal.expect(view)
                terminal.send("m")
                terminal.expect("Destination: all · group")
                terminal.send("inm")
                terminal.expect("inm")
                terminal.send("\x1b[Dh")  # Left moves the composer cursor; h inserts text.
                terminal.expect("inhm")
                terminal.send("\x1b")
                terminal.expect(view)
                if view == "Decisions":
                    terminal.send("i")
                elif view == "Operator inbox":
                    terminal.send("n")
                else:
                    terminal.send("i")
            terminal.expect("Operator inbox")
            terminal.send("i")
            terminal.expect("Decisions")
            terminal.send("n")
            terminal.expect("Completion notices")
            terminal.send("n")
            terminal.expect("Decisions")
            terminal.send("j\r")
            terminal.expect("Custom answer")
            terminal.send("inm")
            terminal.expect("inm")
            terminal.send("\x1b[Dl")
            terminal.expect("inlm")
            assert service.call({"op": "get", "id": request_id})["answer"] is None
            terminal.send("\x1b")
            terminal.expect("Decisions")
            terminal.quit()
    print("Direct view switching, composer entry and draft focus passed")


if __name__ == "__main__":
    main()
