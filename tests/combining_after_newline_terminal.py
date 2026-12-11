#!/usr/bin/env python3
"""Keep a standalone combining mark visible and editable after a newline."""
import subprocess
import tempfile
import time
from pathlib import Path

from support import BINARY, Service


def main():
    with Service() as service, tempfile.TemporaryDirectory(prefix="aviary-combining-") as directory:
        service.call({"op": "create_channel", "channel": {"name": "all", "members": ["operator", "agent"]}})
        socket = str(Path(directory) / "tmux.sock")

        def tmux(*args, check=True):
            return subprocess.run(["tmux", "-f", "/dev/null", "-S", socket, *args],
                                  text=True, capture_output=True, timeout=5, check=check)

        def screen():
            return tmux("capture-pane", "-p", "-t", "aviary:").stdout.splitlines()

        def wait_for(predicate, description):
            deadline = time.monotonic() + 8
            while time.monotonic() < deadline:
                lines = screen()
                if predicate(lines):
                    return lines
                time.sleep(0.05)
            raise AssertionError(f"{description}: {screen()!r}")

        try:
            tmux("new-session", "-d", "-s", "aviary", "-x", "40", "-y", "12",
                 str(BINARY), "tui", service.address)
            wait_for(lambda lines: any("No decisions" in line for line in lines), "terminal did not load")
            tmux("send-keys", "-t", "aviary:", "m")
            tmux("send-keys", "-t", "aviary:", "-l", "A")
            tmux("send-keys", "-t", "aviary:", "C-n")
            tmux("send-keys", "-t", "aviary:", "-l", "\u0301B")
            wait_for(lambda lines: any("A↵◌\u0301B" in line for line in lines), "combining mark not distinct")
            tmux("send-keys", "-N", "2", "-t", "aviary:", "Left")
            deadline = time.monotonic() + 8
            while time.monotonic() < deadline:
                lines = screen()
                row = next((i for i, line in enumerate(lines) if "A↵◌\u0301B" in line), None)
                cursor = tmux("display-message", "-p", "-t", "aviary:",
                              "#{cursor_x},#{cursor_y},#{cursor_flag}").stdout.strip()
                if row is not None and cursor == f"{lines[row].index('A↵◌') + 2},{row},1":
                    break
                time.sleep(0.05)
            else:
                raise AssertionError(f"cursor missed standalone mark: {cursor}, {lines!r}")
            tmux("send-keys", "-t", "aviary:", "DC")
            wait_for(lambda lines: any("A↵B" in line for line in lines), "combining mark was not deleted")
            tmux("send-keys", "-t", "aviary:", "-l", "\u0301")
            wait_for(lambda lines: any("A↵◌\u0301B" in line for line in lines), "combining mark was not restored")
            tmux("send-keys", "-t", "aviary:", "Enter")
            service.wait_for(lambda: bool(service.call({"op": "inbox", "participant": "agent"})["messages"]),
                             "submitted instruction")
            message = service.call({"op": "inbox", "participant": "agent"})["messages"][0]["message"]
            assert message["body"] == "A\n\u0301B"
            tmux("send-keys", "-t", "aviary:", "q")
        finally:
            tmux("kill-server", check=False)
    print("Standalone combining mark remains visible, editable and unchanged on send")


if __name__ == "__main__":
    main()
