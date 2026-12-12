#!/usr/bin/env python3
"""Exercise a real Vim draft edit and cancellation in isolated tmux."""
import shutil
import subprocess
import tempfile
import time
from pathlib import Path
from support import BINARY, Service


def main():
    vim = shutil.which("vim")
    if not vim or not shutil.which("tmux"):
        print("SKIP: Vim and tmux are required")
        return
    with tempfile.TemporaryDirectory(prefix="aviary-vim-tmux-") as directory, Service() as service:
        socket = str(Path(directory) / "server.sock")
        editor = Path(directory) / "editor"
        editor.write_text(f'#!/bin/sh\nexec "{vim}" -u NONE -i NONE "$1"\n')
        editor.chmod(0o700)
        def tmux(*args, check=True):
            return subprocess.run(["tmux", "-f", "/dev/null", "-S", socket, *args], text=True, capture_output=True, check=check, timeout=5)
        def wait(marker):
            deadline = time.monotonic() + 8
            while time.monotonic() < deadline:
                result = tmux("capture-pane", "-p", "-t", "aviary:", check=False)
                if marker in result.stdout:
                    return result.stdout
                time.sleep(0.05)
            raise AssertionError(f"Missing {marker!r}: {result.stdout!r}")
        try:
            tmux("new-session", "-d", "-s", "aviary", "-x", "100", "-y", "30", "-e", f"VISUAL={editor}", str(BINARY), "tui", service.address)
            wait("No decisions")
            tmux("send-keys", "-t", "aviary:", "m")
            wait("Compose instruction")
            tmux("send-keys", "-t", "aviary:", "-l", "Original")
            wait("Original")
            tmux("send-keys", "-t", "aviary:", "C-x")
            wait("aviary-draft-")
            tmux("send-keys", "-t", "aviary:", "G", "o", "e", "d", "i", "t", "e", "d", "Escape", ":", "w", "q", "Enter")
            screen = wait("Editor returned; draft updated")
            assert "Original" in screen and "edited" in screen
            tmux("send-keys", "-t", "aviary:", "C-x")
            wait("aviary-draft-")
            tmux("send-keys", "-t", "aviary:", "G", "o", "d", "i", "s", "c", "a", "r", "d", "Escape", ":", "c", "q", "Enter")
            screen = wait("Editor did not update draft")
            assert "Original" in screen and "edited" in screen and "↵discard" not in screen
            tmux("send-keys", "-t", "aviary:", "Escape")
            wait("No decisions")
            tmux("send-keys", "-t", "aviary:", "q")
        finally:
            tmux("kill-server", check=False)
    print("Vim saved an edited draft and cancellation preserved the prior draft")


if __name__ == "__main__":
    main()
