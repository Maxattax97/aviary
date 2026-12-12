#!/usr/bin/env python3
"""Check linked-message audience and presence feedback on a narrow terminal."""
from support import Service, Terminal


def main():
    with Service() as service:
        service.call({"op": "create_channel", "channel": {"name": "all", "members": ["operator", "a"]}})
        service.call({"op": "submit", "request": {"identity": "narrow-linked", "agent": "a", "question": "Review", "options": []}})
        with Terminal(service, columns=40, rows=12) as terminal:
            terminal.expect("Review")
            terminal.send("f")
            terminal.expect("Compose follow-up")
            terminal.send("Follow up\r")
            terminal.expect("Follow-up sent · audience 1")
            terminal.expect("Listener presence: unknown")
            terminal.quit()
    print("Linked audience and unknown presence visible in a 40-column terminal")


if __name__ == "__main__":
    main()
