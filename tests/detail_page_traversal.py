#!/usr/bin/env python3
"""Check narrow-pane Page Down traversal through the real terminal UI."""
import re
import subprocess
import tempfile
import time
from pathlib import Path

from support import BINARY, Service


def main():
    with tempfile.TemporaryDirectory(prefix="aviary-detail-pages-") as directory, Service() as service:
        socket = str(Path(directory) / "tmux.sock")

        def tmux(*args, check=True):
            return subprocess.run(["tmux", "-f", "/dev/null", "-S", socket, *args], text=True, capture_output=True, timeout=5, check=check)

        def screen():
            return tmux("capture-pane", "-p", "-t", "aviary:").stdout

        def wait_for(predicate, description):
            deadline = time.monotonic() + 8
            while time.monotonic() < deadline:
                content = screen()
                if predicate(content):
                    return content
                time.sleep(0.05)
            raise AssertionError(f"{description}: {content}")

        expected = {f"ROW{index:02}" for index in range(24)}
        decision = service.call({"op": "submit", "request": {
            "identity": "detail-pages", "agent": "agent", "question": "Paging check",
            "explanation": "\n".join(sorted(expected)), "options": ["Proceed"]}})["id"]
        try:
            tmux("new-session", "-d", "-s", "aviary", "-x", "40", "-y", "12", str(BINARY), "tui", service.address)
            wait_for(lambda content: "Paging check" in content, "decision did not load")
            # The selected answer can initially scroll the detail to the end.
            for _ in range(20):
                tmux("send-keys", "-t", "aviary:", "PageUp")
            wait_for(lambda content: "From:" in content, "detail did not return to top")
            seen = set()
            previous = set()
            for _ in range(24):
                content = screen()
                current = set(re.findall(r"ROW\d{2}", content))
                seen.update(current)
                if seen == expected:
                    break
                previous = current
                tmux("send-keys", "-t", "aviary:", "PageDown")
                wait_for(lambda text: set(re.findall(r"ROW\d{2}", text)) != previous,
                         "page did not advance to a different set of rows")
            assert seen == expected, f"missing {sorted(expected - seen)}"
            assert service.call({"op": "get", "id": decision})["answer"] is None
        finally:
            tmux("kill-server", check=False)
    print("Page keys traversed every decision-detail line at 40x12 without answering")


if __name__ == "__main__":
    main()
