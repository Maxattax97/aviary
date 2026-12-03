#!/usr/bin/env python3
"""Edit a recipient without changing the instruction or its audience unexpectedly."""
import re
import subprocess
import tempfile
import time
from pathlib import Path
from support import BINARY, Service, Terminal


def main():
    with Service() as service:
        service.call({"op": "create_channel", "channel": {"name": "all", "members": ["operator", "worker", "other"]}})
        with Terminal(service) as terminal:
            terminal.expect("No decisions")
            terminal.send("m")
            terminal.expect("Destination: all · group")
            terminal.send("body retained\x14")
            terminal.expect("Choose recipient")
            terminal.send("\x1b[200~workxx\x1b[201~\x1b[1;2D\x1b[1;2Der\r")
            terminal.expect("Destination: all · worker")
            terminal.expect("body retained")
            terminal.send("\x14")
            terminal.expect("Choose recipient")
            terminal.send("\x01X\x1b")
            terminal.expect("Destination: all · worker")
            assert not service.call({"op": "inbox", "participant": "worker"})["messages"]
            terminal.send("\r")
            service.wait_for(lambda: bool(service.call({"op": "inbox", "participant": "worker"})["messages"]), "direct instruction")
            message = service.call({"op": "inbox", "participant": "worker"})["messages"][0]["message"]
            assert message["body"] == "body retained" and message["target"] == {"kind": "participant", "name": "worker"}
            assert not service.call({"op": "inbox", "participant": "other"})["messages"]
            terminal.expect("No decisions")
            terminal.quit()
        with tempfile.TemporaryDirectory(prefix="aviary-recipient-") as directory:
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
                tmux("send-keys", "-t", "aviary:", "m", "C-t")
                tmux("send-keys", "-t", "aviary:", "-l", "wx")
                tmux("send-keys", "-t", "aviary:", "S-Left")
                deadline = time.monotonic() + 8
                while time.monotonic() < deadline:
                    output = screen()
                    cursor = tmux("display-message", "-p", "-t", "aviary:", "#{cursor_x},#{cursor_flag}").stdout.strip()
                    if cursor == "7,1" and re.search(r"\x1b\[[0-9;]*7(?:;[0-9]+)*mx", output):
                        break
                    time.sleep(0.05)
                else:
                    raise AssertionError(f"recipient selection or cursor missing: {cursor}, {output!r}")
            finally:
                tmux("kill-server", check=False)
    print("Recipient editing preserves the draft and exact audience")


if __name__ == "__main__":
    main()
