#!/usr/bin/env python3
"""Exercise a long named recipient and its full inspection in a 40x12 tmux pane."""
import subprocess
import tempfile
import time
from pathlib import Path

from support import BINARY, Service


def main():
    recipient = "".join(character * 114 for character in "ABCDEFG")
    with Service() as service, tempfile.TemporaryDirectory(prefix="aviary-long-recipient-") as directory:
        service.call({"op": "create_channel", "channel": {"name": "all", "members": ["operator", recipient, "other"]}})
        socket = str(Path(directory) / "tmux.sock")

        def tmux(*args, check=True):
            return subprocess.run(["tmux", "-f", "/dev/null", "-S", socket, *args], text=True, capture_output=True, timeout=5, check=check)

        def screen():
            return tmux("capture-pane", "-p", "-t", "aviary:").stdout

        def expect(predicate, description):
            deadline = time.monotonic() + 8
            while time.monotonic() < deadline:
                output = screen()
                if predicate(output):
                    return output
                time.sleep(0.05)
            raise AssertionError(f"{description}: {screen()!r}")

        try:
            tmux("new-session", "-d", "-s", "aviary", "-x", "40", "-y", "12", str(BINARY), "tui", service.address)
            expect(lambda output: "No decisions" in output, "terminal did not load")
            tmux("send-keys", "-t", "aviary:", "m")
            tmux("send-keys", "-t", "aviary:", "-l", "body retained")
            tmux("send-keys", "-t", "aviary:", "C-t")
            expect(lambda output: "Choose recipient" in output, "recipient editor missing")
            tmux("send-keys", "-t", "aviary:", "-l", recipient)
            tmux("send-keys", "-t", "aviary:", "Enter")
            expect(lambda output: "body retained" in output and "Ctrl-R shows full recipient" in output, "draft or inspection hint missing")
            cursor = tmux("display-message", "-p", "-t", "aviary:", "#{cursor_flag}").stdout.strip()
            assert cursor == "1", f"editor cursor hidden: {cursor}"
            tmux("send-keys", "-t", "aviary:", "C-r")
            for index, character in enumerate("ABCDEFG", 1):
                expect(lambda output, index=index, character=character: f"page {index}/7" in output and character * 20 in output, f"recipient page {index} missing")
                if index == 1:
                    tmux("send-keys", "-t", "aviary:", "Enter")
                    assert not service.call({"op": "inbox", "participant": recipient})["messages"]
                if index == 3:
                    tmux("resize-window", "-t", "aviary:", "-x", "80", "-y", "24")
                    assert tmux("display-message", "-p", "-t", "aviary:", "#{window_width}x#{window_height}").stdout.strip() == "80x24"
                    expect(lambda output: "page 3/7" in output and "C" * 20 in output, "review position lost after widening")
                    tmux("resize-window", "-t", "aviary:", "-x", "40", "-y", "12")
                    assert tmux("display-message", "-p", "-t", "aviary:", "#{window_width}x#{window_height}").stdout.strip() == "40x12"
                    expect(lambda output: "page 3/7" in output and "C" * 20 in output, "review position lost after narrowing")
                if index < 7:
                    tmux("send-keys", "-t", "aviary:", "j")
            tmux("send-keys", "-t", "aviary:", "Escape")
            expect(lambda output: "body retained" in output and "Ctrl-R shows full recipient" in output, "draft not restored")
            assert not service.call({"op": "inbox", "participant": recipient})["messages"]
            tmux("send-keys", "-t", "aviary:", "Enter")
            service.wait_for(lambda: bool(service.call({"op": "inbox", "participant": recipient})["messages"]), "named instruction")
            message = service.call({"op": "inbox", "participant": recipient})["messages"][0]["message"]
            assert message["body"] == "body retained" and message["target"] == {"kind": "participant", "name": recipient}
            assert not service.call({"op": "inbox", "participant": "other"})["messages"]
            expect(lambda output: "No decisions" in output, "composer did not close")
            tmux("send-keys", "-t", "aviary:", "q")
        finally:
            tmux("kill-server", check=False)
    print("Long recipient inspection preserved the draft and exact audience")


if __name__ == "__main__":
    main()
