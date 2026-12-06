#!/usr/bin/env python3
"""Check that a live terminal reconciles an agent's notice swap."""
import subprocess
import tempfile
import time
from pathlib import Path

from support import BINARY, Service


def main():
    with Service() as service, tempfile.TemporaryDirectory(prefix="aviary-order-tmux-") as directory:
        ids = []
        for name in ("Alpha-notice", "Beta-notice"):
            ids.append(service.call({"op": "submit_notice", "notice": {
                "identity": name, "agent": "a", "work": name, "result": "done", "priority": 2}})["id"])
        socket = str(Path(directory) / "tmux.sock")
        def tmux(*args):
            return subprocess.run(["tmux", "-f", "/dev/null", "-S", socket, *args],
                                  check=True, text=True, capture_output=True, timeout=5).stdout
        def wait_for(predicate):
            deadline = time.monotonic() + 8
            while True:
                screen = tmux("capture-pane", "-p", "-t", "notice-order:")
                if predicate(screen):
                    return screen
                if time.monotonic() >= deadline:
                    raise AssertionError(f"notice order did not appear: {screen}")
                time.sleep(0.05)
        try:
            tmux("new-session", "-d", "-s", "notice-order", "-x", "100", "-y", "30",
                 str(BINARY), "tui", service.address)
            wait_for(lambda screen: "No decisions" in screen)
            tmux("send-keys", "-t", "notice-order:", "n")
            first, second = (f"#{identifier} [priority 2]" for identifier in ids)
            wait_for(lambda screen: first in screen and second in screen
                     and screen.index(first) < screen.index(second))
            service.call({"op": "swap_notices", "first": ids[0], "first_version": 0,
                          "second": ids[1], "second_version": 0, "identity": "terminal-order-swap"})
            wait_for(lambda screen: first in screen and second in screen
                     and screen.index(second) < screen.index(first))
        finally:
            subprocess.run(["tmux", "-S", socket, "kill-server"], check=False,
                           stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    print("Live terminal reconciled a same-priority notice swap")


if __name__ == "__main__":
    main()
