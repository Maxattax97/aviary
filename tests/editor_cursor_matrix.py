#!/usr/bin/env python3
"""Check cursor placement and absence of a redundant caret in primary editors."""
import subprocess
import tempfile
import time
from pathlib import Path

from support import BINARY, Service


def main():
    with Service() as service:
        service.call({"op": "create_channel", "channel": {"name": "all", "members": ["operator", "worker"]}})
        decision = service.call({"op": "submit", "request": {"identity": "cursor-matrix-decision",
            "agent": "worker", "question": "Cursor matrix decision", "options": []}})["id"]
        request = service.call({"op": "send_message", "message": {"identity": "cursor-matrix-request",
            "channel": "all", "sender": "worker", "target": {"kind": "participant", "name": "operator"},
            "body": "Cursor matrix message", "expects_reply": True}})["id"]

        for width, height in ((80, 24), (40, 12)):
            with tempfile.TemporaryDirectory(prefix="aviary-editor-matrix-") as directory:
                socket = str(Path(directory) / "tmux.sock")

                def tmux(*args, check=True):
                    return subprocess.run(["tmux", "-f", "/dev/null", "-S", socket, *args], text=True,
                                          capture_output=True, timeout=5, check=check)

                def screen():
                    return tmux("capture-pane", "-p", "-t", "aviary:").stdout.splitlines()

                def wait_for(marker):
                    deadline = time.monotonic() + 8
                    while time.monotonic() < deadline:
                        lines = screen()
                        if any(marker in line for line in lines):
                            return lines
                        time.sleep(0.05)
                    raise AssertionError(f"missing {marker!r}: {screen()!r}")

                def check_cursor(label, text):
                    deadline = time.monotonic() + 8
                    while time.monotonic() < deadline:
                        lines = screen()
                        row = next((i for i, line in enumerate(lines) if text in line), None)
                        cursor = tmux("display-message", "-p", "-t", "aviary:",
                                      "#{cursor_x},#{cursor_y},#{cursor_flag}").stdout.strip()
                        if row is not None and cursor == f"{lines[row].index(text) + 1},{row},1":
                            assert not any("^" in line for line in lines), (label, lines)
                            return
                        time.sleep(0.05)
                    raise AssertionError(f"{label} cursor: {cursor}, {lines!r}")

                def enter_text(label, marker, text="Ax"):
                    wait_for(marker)
                    tmux("send-keys", "-t", "aviary:", "-l", text)
                    wait_for(text)
                    tmux("send-keys", "-t", "aviary:", "Left")
                    check_cursor(label, text)

                try:
                    tmux("new-session", "-d", "-s", "aviary", "-x", str(width), "-y", str(height),
                         str(BINARY), "tui", service.address)
                    wait_for("Cursor matrix decision")
                    tmux("send-keys", "-t", "aviary:", "m")
                    enter_text("instruction", "Compose instruction")
                    tmux("send-keys", "-t", "aviary:", "Escape")
                    wait_for("Cursor matrix decision")

                    tmux("send-keys", "-t", "aviary:", "m", "C-t")
                    enter_text("recipient", "Choose recipient")
                    tmux("send-keys", "-t", "aviary:", "Escape")
                    wait_for("Compose instruction")
                    tmux("send-keys", "-t", "aviary:", "Escape")
                    wait_for("Cursor matrix decision")

                    tmux("send-keys", "-t", "aviary:", "Enter")
                    enter_text("custom answer", "Custom answer")
                    tmux("send-keys", "-t", "aviary:", "Escape")
                    wait_for("Cursor matrix decision")

                    tmux("send-keys", "-t", "aviary:", "/")
                    enter_text("search", "Search records")
                    tmux("send-keys", "-t", "aviary:", "Escape")
                    wait_for("Cursor matrix decision")

                    tmux("send-keys", "-t", "aviary:", "g", "d")
                    enter_text("history lookup", "decision ID:", "12")
                    tmux("send-keys", "-t", "aviary:", "Escape")
                    wait_for("Cursor matrix decision")

                    tmux("send-keys", "-t", "aviary:", "i")
                    wait_for("Cursor matrix message")
                    tmux("send-keys", "-t", "aviary:", "r")
                    enter_text("reply identity", "Retry identity")
                    tmux("send-keys", "-t", "aviary:", "Enter")
                    enter_text("reply body", "Reply text")
                    tmux("send-keys", "-t", "aviary:", "Escape")
                    wait_for("Cursor matrix message")
                    tmux("send-keys", "-t", "aviary:", "q")
                    wait_for("Cursor matrix decision")
                    tmux("send-keys", "-t", "aviary:", "q")
                finally:
                    tmux("kill-server", check=False)
        assert service.call({"op": "get", "id": decision})["answer"] is None
        assert service.call({"op": "get_message_response", "id": request})["response"] is None
    print("Primary editors showed one cursor at both pane sizes without a redundant caret")


if __name__ == "__main__":
    main()
