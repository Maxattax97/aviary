#!/usr/bin/env python3
"""Select and replace Unicode text without submitting during editing."""
import re
import subprocess
import tempfile
import time
from pathlib import Path

from support import BINARY, Service, Terminal

SHIFT_LEFT = "\x1b[1;2D"


def paste(text):
    return "\x1b[200~" + text + "\x1b[201~"


def main():
    with Service() as service:
        service.call({"op": "create_channel", "channel": {"name": "all", "members": ["operator", "a"]}})
        decision = service.call({"op": "submit", "request": {"identity": "selection", "agent": "a", "question": "Selection decision", "options": []}})["id"]
        with Terminal(service) as terminal:
            terminal.expect("Selection decision")
            terminal.send("m")
            terminal.expect("Compose instruction")
            terminal.send(paste("Ae\u0301👩‍💻Z") + SHIFT_LEFT * 2 + paste("X"))
            terminal.expect("Enter sends")
            assert not service.call({"op": "inbox", "participant": "a"})["messages"]
            terminal.send("\r")
            service.wait_for(lambda: bool(service.call({"op": "inbox", "participant": "a"})["messages"]), "instruction")
            assert service.call({"op": "inbox", "participant": "a"})["messages"][0]["message"]["body"] == "Ae\u0301X"
            terminal.expect("Selection decision")
            terminal.send("\r")
            terminal.expect("Enter submits")
            terminal.send(paste("Ae\u0301👩‍💻Z") + SHIFT_LEFT * 2 + "Q")
            terminal.expect("Enter submits")
            assert service.call({"op": "get", "id": decision})["answer"] is None
            terminal.send("\r")
            service.wait_for(lambda: service.call({"op": "get", "id": decision})["answer"] is not None, "answer")
            assert service.call({"op": "get", "id": decision})["answer"] == {"type": "custom", "value": "Ae\u0301Q"}
            terminal.expect("No decisions")
            terminal.quit()
        with tempfile.TemporaryDirectory(prefix="aviary-selection-") as directory:
            socket = str(Path(directory) / "tmux.sock")
            def tmux(*args, check=True):
                return subprocess.run(["tmux", "-f", "/dev/null", "-S", socket, *args], text=True, capture_output=True, timeout=5, check=check)
            def screen():
                return tmux("capture-pane", "-e", "-p", "-t", "aviary:").stdout
            try:
                tmux("new-session", "-d", "-s", "aviary", "-x", "80", "-y", "24", str(BINARY), "tui", service.address)
                deadline = time.monotonic() + 8
                while "No decisions" not in screen():
                    if time.monotonic() > deadline:
                        raise AssertionError("terminal did not load")
                    time.sleep(0.05)
                tmux("send-keys", "-t", "aviary:", "m")
                tmux("send-keys", "-t", "aviary:", "-l", "ABC")
                tmux("send-keys", "-t", "aviary:", "S-Left")
                deadline = time.monotonic() + 8
                while time.monotonic() < deadline:
                    output = screen()
                    if re.search(r"\x1b\[[0-9;]*7(?:;[0-9]+)*mC", output):
                        break
                    time.sleep(0.05)
                else:
                    raise AssertionError(f"selection was not visibly reversed: {output!r}")
            finally:
                tmux("kill-server", check=False)
    print("Selection replacement preserves Unicode and requires explicit submission")


if __name__ == "__main__":
    main()
