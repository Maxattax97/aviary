#!/usr/bin/env python3
"""Edit reply identity and multiline body, then review and submit exactly once."""
import re
import subprocess
import tempfile
import time
from pathlib import Path

from support import BINARY, Service, Terminal

SHIFT_LEFT = "\x1b[1;2D"


def paste(text):
    return "\x1b[200~" + text + "\x1b[201~"


def main():
    with Service() as service:
        service.call({"op": "create_channel", "channel": {"name": "reply-team", "members": ["operator", "worker"]}})
        request = service.call({"op": "send_message", "message": {"identity": "reply-request", "channel": "reply-team", "sender": "worker", "target": {"kind": "participant", "name": "operator"}, "body": "Need response", "expects_reply": True}})["id"]
        with Terminal(service) as terminal:
            terminal.expect("No decisions")
            terminal.send("i")
            terminal.expect("Need response")
            terminal.send("r")
            terminal.expect("Retry identity")
            terminal.send(paste("reply-xx") + SHIFT_LEFT * 2 + paste("id") + "\r")
            terminal.expect("Reply text")
            terminal.send(paste("Ae\u0301👩‍💻Z") + SHIFT_LEFT * 2 + "X" + "\x0elast")
            terminal.expect("↵last")
            assert service.call({"op": "get_message_response", "id": request})["response"] is None
            terminal.send("\r")
            terminal.expect("Review reply")
            terminal.expect("↵last")
            assert service.call({"op": "get_message_response", "id": request})["response"] is None
            terminal.send("\r")
            service.wait_for(lambda: service.call({"op": "get_message_response", "id": request})["response"] is not None, "reply")
            response = service.call({"op": "get_message_response", "id": request})["response"]["message"]
            assert response["identity"] == "reply-id" and response["body"] == "Ae\u0301X\nlast", response
            terminal.expect("Reply sent · audience 1 · listener presence unknown")
            terminal.send("q")
            terminal.expect("No decisions")
            terminal.quit()
        with tempfile.TemporaryDirectory(prefix="aviary-reply-cursor-") as directory:
            service.call({"op": "send_message", "message": {"identity": "reply-request-2", "channel": "reply-team", "sender": "worker", "target": {"kind": "participant", "name": "operator"}, "body": "Second response", "expects_reply": True}})
            socket = str(Path(directory) / "tmux.sock")
            def tmux(*args, check=True):
                return subprocess.run(["tmux", "-f", "/dev/null", "-S", socket, *args], text=True, capture_output=True, timeout=5, check=check)
            def screen():
                return tmux("capture-pane", "-e", "-p", "-t", "aviary:").stdout
            def wait_for(marker):
                deadline = time.monotonic() + 8
                while time.monotonic() < deadline:
                    output = screen()
                    if marker in output:
                        return output
                    time.sleep(0.05)
                raise AssertionError(f"missing {marker}: {output!r}")
            try:
                tmux("new-session", "-d", "-s", "aviary", "-x", "80", "-y", "24", str(BINARY), "tui", service.address)
                wait_for("No decisions")
                tmux("send-keys", "-t", "aviary:", "i")
                wait_for("Need response")
                tmux("send-keys", "-t", "aviary:", "Right")
                wait_for("Second response")
                tmux("send-keys", "-t", "aviary:", "r")
                wait_for("Retry identity")
                tmux("send-keys", "-t", "aviary:", "-l", "reply-xx")
                tmux("send-keys", "-t", "aviary:", "S-Left", "S-Left")
                deadline = time.monotonic() + 8
                while time.monotonic() < deadline:
                    output = screen()
                    cursor = tmux("display-message", "-p", "-t", "aviary:", "#{cursor_x},#{cursor_flag}").stdout.strip()
                    if cursor == "6,1" and re.search(r"\x1b\[[0-9;]*7(?:;[0-9]+)*mxx", output):
                        break
                    time.sleep(0.05)
                else:
                    raise AssertionError(f"reply selection or cursor missing: {cursor}, {output!r}")
            finally:
                tmux("kill-server", check=False)
    print("Reply identity and multiline selection edited and explicitly confirmed")


if __name__ == "__main__":
    main()
