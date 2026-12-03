#!/usr/bin/env python3
"""Exercise literal paragraph rendering and reading position in tmux."""
import subprocess
import tempfile
import time
from pathlib import Path
from support import BINARY, Service


def main():
    with tempfile.TemporaryDirectory(prefix="aviary-paragraphs-") as directory, Service() as service:
        socket = str(Path(directory) / "tmux.sock")
        def tmux(*args, check=True):
            return subprocess.run(["tmux", "-f", "/dev/null", "-S", socket, *args], text=True, capture_output=True, timeout=5, check=check)
        def screen():
            return tmux("capture-pane", "-p", "-t", "aviary:").stdout
        def wait_for(marker):
            deadline = time.monotonic() + 8
            while time.monotonic() < deadline:
                content = screen()
                if marker in content:
                    return content
                time.sleep(0.05)
            raise AssertionError(f"missing {marker!r}: {content}")
        decision = service.call({"op": "submit", "request": {
            "identity": "paragraphs", "agent": "agent", "question": "Paragraph question",
            "explanation": "Paragraph one\n\n- first bullet\n- second bullet\n> literal marker\n" + "filler line\n" * 9 + "READANCHOR\n" + "tail line\n" * 30,
            "options": ["Proceed"]}})["id"]
        try:
            tmux("new-session", "-d", "-s", "aviary", "-x", "100", "-y", "24", str(BINARY), "tui", service.address)
            wait_for("Paragraph question")
            for _ in range(5):
                tmux("send-keys", "-t", "aviary:", "PageUp")
                time.sleep(0.05)
            content = wait_for("- second bullet")
            lines = content.splitlines()
            row = next(i for i, line in enumerate(lines) if "Paragraph one" in line)
            assert "- first bullet" in lines[row + 2], content
            assert "- second bullet" in lines[row + 3], content
            assert "> literal marker" in lines[row + 4], content
            tmux("send-keys", "-t", "aviary:", "PageDown")
            wait_for("READANCHOR")
            tmux("resize-window", "-t", "aviary:", "-x", "40", "-y", "12")
            wait_for("READANCHOR")
            tmux("resize-window", "-t", "aviary:", "-x", "100", "-y", "24")
            wait_for("READANCHOR")
            assert service.call({"op": "get", "id": decision})["answer"] is None
        finally:
            tmux("kill-server", check=False)
    print("Decision paragraphs, literal marker and resize position passed")


if __name__ == "__main__":
    main()
