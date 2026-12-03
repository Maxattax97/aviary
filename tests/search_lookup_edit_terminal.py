#!/usr/bin/env python3
"""Edit retained-record search and numeric history lookup in a PTY."""
import re
import subprocess
import tempfile
import time
from pathlib import Path

from support import BINARY, Service, Terminal

SHIFT_LEFT = "\x1b[1;2D"


def main():
    with Service() as service:
        decision = service.call({"op": "submit", "request": {"identity": "lookup-edit", "agent": "agent", "question": "search needle", "options": []}})["id"]
        with Terminal(service) as terminal:
            terminal.expect("search needle")
            terminal.send("/")
            terminal.expect("Search records")
            terminal.send("neexx" + SHIFT_LEFT * 2 + "dle")
            terminal.expect("Search records: needle")
            terminal.send("\r")
            terminal.expect("Decision agent: search needle")
            terminal.send("\x1b")
            terminal.expect("search needle")
            terminal.send("g")
            terminal.expect("History lookup")
            terminal.send("d")
            terminal.expect("decision ID:")
            terminal.send("9" + str(decision) + "\x01\x1b[3~")
            terminal.expect(f"decision ID: {decision}")
            terminal.send("\r")
            terminal.expect("History | decisions")
            terminal.expect("search needle")
            assert service.call({"op": "get", "id": decision})["answer"] is None
            terminal.send("q")
            terminal.expect("search needle")
            terminal.quit()
        with tempfile.TemporaryDirectory(prefix="aviary-search-lookup-") as directory:
            socket = str(Path(directory) / "tmux.sock")
            def tmux(*args, check=True):
                return subprocess.run(["tmux", "-f", "/dev/null", "-S", socket, *args], text=True, capture_output=True, timeout=5, check=check)
            def screen():
                return tmux("capture-pane", "-e", "-p", "-t", "aviary:").stdout
            def wait_for(marker):
                deadline = time.monotonic() + 8
                while time.monotonic() < deadline:
                    output = screen()
                    if marker in output:
                        return output
                    time.sleep(0.05)
                raise AssertionError(f"missing {marker}: {output!r}")
            def check_selection(expected_x, selected):
                deadline = time.monotonic() + 8
                while time.monotonic() < deadline:
                    output = screen()
                    cursor = tmux("display-message", "-p", "-t", "aviary:", "#{cursor_x},#{cursor_flag}").stdout.strip()
                    if cursor == f"{expected_x},1" and re.search(r"\x1b\[[0-9;]*7(?:;[0-9]+)*m" + re.escape(selected), output):
                        return
                    time.sleep(0.05)
                raise AssertionError(f"selection or cursor missing: {cursor}, {output!r}")
            try:
                tmux("new-session", "-d", "-s", "aviary", "-x", "80", "-y", "24", str(BINARY), "tui", service.address)
                wait_for("search needle")
                tmux("send-keys", "-t", "aviary:", "/")
                wait_for("Search records")
                tmux("send-keys", "-t", "aviary:", "-l", "AB")
                tmux("send-keys", "-t", "aviary:", "S-Left")
                check_selection(len("Search records: ") + 1, "B")
                tmux("send-keys", "-t", "aviary:", "Escape")
                wait_for("search needle")
                tmux("send-keys", "-t", "aviary:", "g", "d")
                wait_for("decision ID:")
                tmux("send-keys", "-t", "aviary:", "-l", "12")
                tmux("send-keys", "-t", "aviary:", "S-Left")
                check_selection(len("History lookup: decision ID: ") + 1, "2")
            finally:
                tmux("kill-server", check=False)
    print("Search selection and numeric history lookup editing passed")


if __name__ == "__main__":
    main()
