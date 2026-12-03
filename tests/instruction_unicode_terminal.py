#!/usr/bin/env python3
"""Exercise grapheme-aware instruction editing through a real PTY."""
import subprocess
import tempfile
import time
from pathlib import Path

from support import BINARY, Service, Terminal


def main():
    with Service() as service:
        service.call({"op": "create_channel", "channel": {"name": "all", "members": ["operator", "a"]}})
        with Terminal(service) as terminal:
            terminal.expect("No decisions")
            terminal.send("m")
            terminal.expect("Compose instruction")
            terminal.send("\x1b[200~Ae\u0301👩‍💻鳥Z\x1b[201~")
            terminal.expect("Enter sends")
            # Move before the final wide character, remove the emoji, then the combining cluster.
            terminal.send("\x1b[D\x1b[D\x7f\x1b[D\x1b[3~")
            terminal.expect("Enter sends")
            assert not service.call({"op": "inbox", "participant": "a"})["messages"]
            terminal.send("\r")
            service.wait_for(lambda: bool(service.call({"op": "inbox", "participant": "a"})["messages"]), "instruction")
            message = service.call({"op": "inbox", "participant": "a"})["messages"][0]["message"]
            assert message["body"] == "A鳥Z", message
            terminal.expect("No decisions")
            terminal.quit()
        with tempfile.TemporaryDirectory(prefix="aviary-caret-") as directory:
            socket = str(Path(directory) / "tmux.sock")
            def tmux(*args, check=True):
                return subprocess.run(["tmux", "-f", "/dev/null", "-S", socket, *args], text=True, capture_output=True, timeout=5, check=check)
            def screen():
                return tmux("capture-pane", "-p", "-t", "aviary:").stdout
            try:
                tmux("new-session", "-d", "-s", "aviary", "-x", "80", "-y", "24", str(BINARY), "tui", service.address)
                deadline = time.monotonic() + 8
                while "No decisions" not in screen():
                    if time.monotonic() > deadline:
                        raise AssertionError("terminal did not load")
                    time.sleep(0.05)
                tmux("send-keys", "-t", "aviary:", "m")
                tmux("send-keys", "-t", "aviary:", "-l", "A鳥")
                deadline = time.monotonic() + 8
                while time.monotonic() < deadline:
                    lines = screen().splitlines()
                    if "A鳥" in lines:
                        row = lines.index("A鳥")
                        if row + 1 < len(lines) and "^" in lines[row + 1]:
                            assert lines[row + 1].index("^") == 3, lines
                            break
                    time.sleep(0.05)
                else:
                    raise AssertionError(f"caret fixture not rendered: {screen()}")
            finally:
                tmux("kill-server", check=False)
    print("Instruction editing preserves Unicode graphemes and caret alignment")


if __name__ == "__main__":
    main()
