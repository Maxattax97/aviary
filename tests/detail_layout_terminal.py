#!/usr/bin/env python3
"""Inspect aligned decision and notice fields in color and monochrome tmux."""
import subprocess
import tempfile
import time
from pathlib import Path
from support import BINARY, Service


def main():
    with Service() as service, tempfile.TemporaryDirectory(prefix="aviary-layout-") as directory:
        service.call({"op": "submit", "request": {"identity": "layout-decision", "agent": "a", "question": "Qvalue\nSecond line 123456789012345678901234567890 END", "options": ["Yes"]}})
        service.call({"op": "submit_notice", "notice": {"identity": "layout-notice", "agent": "a", "work": "Wvalue", "result": "Rvalue"}})
        for width in (40, 100):
            for monochrome in (False, True):
                socket = str(Path(directory) / f"{width}-{monochrome}.sock")
                def tmux(*args, check=True):
                    return subprocess.run(["tmux", "-f", "/dev/null", "-S", socket, *args], text=True, capture_output=True, timeout=5, check=check)
                def wait_for(*markers):
                    deadline = time.monotonic() + 10
                    while time.monotonic() < deadline:
                        result = tmux("capture-pane", "-p", "-t", "layout:", check=False)
                        if result.returncode == 0 and all(marker in result.stdout for marker in markers):
                            return result.stdout.splitlines()
                        time.sleep(0.05)
                    raise AssertionError(f"missing {markers}: {result.stdout}")
                env = ["env", "TERM=xterm", "NO_COLOR=1"] if monochrome else ["env", "-u", "NO_COLOR", "TERM=xterm"]
                try:
                    tmux("new-session", "-d", "-s", "layout", "-x", str(width), "-y", "30", *env, str(BINARY), "tui", service.address)
                    lines = wait_for("From: a", "Question: Qvalue", "Second line", "END")
                    sender = next(line for line in lines if "From: a" in line)
                    question = next(line for line in lines if "Question: Qvalue" in line)
                    assert sender.index("From: a") + len("From: ") == question.index("Qvalue"), lines
                    tmux("send-keys", "-t", "layout:", "n")
                    lines = wait_for("Work: Wvalue", "Result: Rvalue")
                    work = next(line for line in lines if "Work: Wvalue" in line)
                    result = next(line for line in lines if "Result: Rvalue" in line)
                    assert work.index("Wvalue") == result.index("Rvalue"), lines
                finally:
                    tmux("kill-server", check=False)
    print("Decision and notice fields aligned in normal/narrow color and monochrome tmux")


if __name__ == "__main__":
    main()
