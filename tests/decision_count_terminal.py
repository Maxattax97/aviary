#!/usr/bin/env python3
"""Observe exact decision counts across primary views and failures."""
import sqlite3
from pathlib import Path

from support import Service, Terminal
from terminal_reconnect import restart, stop


def main():
    with Service() as service:
        service.call({"op": "create_channel", "channel": {"name": "team", "members": ["operator", "a"]}})
        service.call({"op": "send_message", "message": {"identity": "count-msg", "channel": "team", "sender": "a", "target": {"kind": "participant", "name": "operator"}, "body": "Inbox item"}})
        service.call({"op": "submit_notice", "notice": {"identity": "count-notice", "agent": "a", "work": "Notice item", "result": "Done"}})
        with Terminal(service) as terminal:
            terminal.expect("No decisions")
            terminal.send("i")
            terminal.expect("Inbox item")
            terminal.expect("Decisions: 0")
            first = service.call({"op": "submit", "request": {"identity": "count-one", "agent": "a", "question": "First", "options": []}})["id"]
            terminal.expect("Decisions: 1")
            service.call({"op": "answer_custom", "id": first, "value": "done"})
            terminal.expect("Decisions: 0")
            terminal.send("q")
            terminal.expect("No decisions")
            terminal.send("n")
            terminal.expect("Notice item")
            terminal.expect("Decisions: 0")
            second = service.call({"op": "submit", "request": {"identity": "count-two", "agent": "a", "question": "Second", "options": []}})["id"]
            terminal.expect("Decisions: 1")
            service.call({"op": "answer_custom", "id": second, "value": "done"})
            terminal.expect("Decisions: 0")
            stop(service)
            terminal.expect("Decisions: unavailable")
            restart(service)
            terminal.expect("Decisions: 0")
            terminal.send("q")
            terminal.expect("No decisions")
            terminal.quit()
    with Service() as service:
        service.call({"op": "create_channel", "channel": {"name": "team", "members": ["operator", "a"]}})
        service.call({"op": "send_message", "message": {"identity": "failure-msg", "channel": "team", "sender": "a", "target": {"kind": "participant", "name": "operator"}, "body": "Still visible"}})
        with Terminal(service) as terminal:
            terminal.expect("No decisions")
            terminal.send("i")
            terminal.expect("Still visible")
            terminal.expect("Decisions: 0")
            with sqlite3.connect(Path(service.directory.name) / "state.sqlite") as db:
                db.execute("DROP TABLE requests")
            service.call({"op": "create_channel", "channel": {"name": "wake", "members": ["a"]}})
            terminal.expect("Decisions: unavailable")
            terminal.expect("Still visible")
            terminal.send("q")
            terminal.quit()
    print("Live counts in inbox and notices, disconnect and read failure passed")


if __name__ == "__main__":
    main()
