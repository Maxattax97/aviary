#!/usr/bin/env python3
"""Verify ages advance in a live TUI without modifying records or order."""
import os
import re
import select
import sqlite3
import time
from pathlib import Path

from support import Service, Terminal


def age(terminal, previous=None, check_list=False):
    deadline = time.monotonic() + 8
    while time.monotonic() < deadline:
        screen = "\n".join("".join(row) for row in terminal.screen)
        match = re.search(r"Age: (\d+)s", screen)
        if match and (previous is None or int(match.group(1)) > previous):
            if check_list:
                cue = re.search(r"\[(\d+)s\] age-first", screen)
                assert cue and cue.group(1) == match.group(1), screen
            return int(match.group(1))
        if select.select([terminal.master], [], [], 0.2)[0]:
            terminal._feed_screen(os.read(terminal.master, 65536))
            terminal.awaiting_update = False
    raise AssertionError(f"Age did not advance; screen was {screen!r}")


def snapshot(database):
    with sqlite3.connect(database) as db:
        decisions = db.execute("SELECT id, identity, payload, answer, received_at FROM requests ORDER BY id").fetchall()
        notices = db.execute("SELECT id, identity, payload, dismissed, received_at FROM completion_notices ORDER BY id").fetchall()
    return decisions, notices


def main():
    with Service() as service:
        for identity in ("age-first", "age-second"):
            service.call({"op": "submit", "request": {"identity": identity, "agent": "a", "question": identity, "options": []}})
        service.call({"op": "submit_notice", "notice": {"identity": "age-notice", "agent": "a", "work": "age-work", "result": "done"}})
        database = Path(service.directory.name) / "state.sqlite"
        with sqlite3.connect(database) as db:
            db.execute("UPDATE requests SET received_at = 100")
            db.execute("UPDATE completion_notices SET received_at = 100")
        initial = snapshot(database)
        order = [item["id"] for item in service.call({"op": "decision_queue"})["requests"]]
        with Terminal(service) as terminal:
            terminal.expect("age-first")
            terminal.expect("Received: Unix 100")
            first = age(terminal, check_list=True)
            age(terminal, first, check_list=True)
            terminal.send("n")
            terminal.expect("age-work")
            terminal.expect("Received: Unix 100")
            first_notice = age(terminal)
            age(terminal, first_notice)
            terminal.send("n")
            terminal.expect("age-first")
            terminal.quit()
        assert snapshot(database) == initial
        assert [item["id"] for item in service.call({"op": "decision_queue"})["requests"]] == order
    print("Live receipt ages advanced without changing records or decision order")


if __name__ == "__main__":
    main()
