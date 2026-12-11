#!/usr/bin/env python3
"""Exercise grapheme-aware instruction editing through a real PTY."""
import subprocess
import tempfile
import time
from pathlib import Path

from support import BINARY, Service, Terminal


def main():
    with Service() as service:
        service.call({"op": "create_channel", "channel": {"name": "all", "members": ["operator", "a"]}})
        with Terminal(service) as terminal:
            terminal.expect("No decisions")
            terminal.send("m")
            terminal.expect("Compose instruction")
            terminal.send("\x1b[200~Ae\u0301👩‍💻鳥Z\x1b[201~")
            terminal.expect("Enter sends")
            # Move before the final wide character, remove the emoji, then the combining cluster.
            terminal.send("\x1b[D\x1b[D\x7f\x1b[D\x1b[3~")
            terminal.expect("Enter sends")
            assert not service.call({"op": "inbox", "participant": "a"})["messages"]
            terminal.send("\r")
            service.wait_for(lambda: bool(service.call({"op": "inbox", "participant": "a"})["messages"]), "instruction")
            message = service.call({"op": "inbox", "participant": "a"})["messages"][0]["message"]
            assert message["body"] == "A鳥Z", message
            terminal.expect("No decisions")
            terminal.quit()
        with tempfile.TemporaryDirectory(prefix="aviary-caret-") as directory:
            socket = str(Path(directory) / "tmux.sock")
            def tmux(*args, check=True):
                return subprocess.run(["tmux", "-f", "/dev/null", "-S", socket, *args], text=True, capture_output=True, timeout=5, check=check)
            def screen():
                return tmux("capture-pane", "-p", "-t", "aviary:").stdout
            try:
                tmux("new-session", "-d", "-s", "aviary", "-x", "80", "-y", "24", str(BINARY), "tui", service.address)
                deadline = time.monotonic() + 8
                while "No decisions" not in screen():
                    if time.monotonic() > deadline:
                        raise AssertionError("terminal did not load")
                    time.sleep(0.05)
                tmux("send-keys", "-t", "aviary:", "m")
                tmux("send-keys", "-t", "aviary:", "-l", "A鳥")
                deadline = time.monotonic() + 8
                while time.monotonic() < deadline:
                    lines = screen().splitlines()
                    if "A鳥" in lines:
                        row = lines.index("A鳥")
                        if row + 1 < len(lines) and "^" not in lines[row + 1]:
                            cursor = tmux("display-message", "-p", "-t", "aviary:", "#{cursor_x},#{cursor_y},#{cursor_flag},#{cursor_style}").stdout.strip()
                            assert cursor.startswith(f"3,{row},1,"), cursor
                            break
                    time.sleep(0.05)
                else:
                    raise AssertionError(f"caret fixture not rendered: {screen()}")
                # At 40 columns the default-recipient hint wraps before the
                # draft. The block cursor must still follow the draft row.
                tmux("resize-window", "-t", "aviary:", "-x", "40", "-y", "12")
                deadline = time.monotonic() + 8
                while time.monotonic() < deadline:
                    lines = screen().splitlines()
                    if "A鳥" in lines and any("Destination: all · group" in line for line in lines):
                        row = lines.index("A鳥")
                        cursor = tmux("display-message", "-p", "-t", "aviary:", "#{cursor_x},#{cursor_y},#{cursor_flag}").stdout.strip()
                        if cursor == f"3,{row},1":
                            assert row + 1 < len(lines) and "^" not in lines[row + 1], lines
                            break
                    time.sleep(0.05)
                else:
                    raise AssertionError(f"narrow composer cursor missing: {screen()}")
                tmux("send-keys", "-t", "aviary:", "Left")
                deadline = time.monotonic() + 8
                while time.monotonic() < deadline:
                    cursor = tmux("display-message", "-p", "-t", "aviary:", "#{cursor_x},#{cursor_y},#{cursor_flag}").stdout.strip()
                    if cursor == f"1,{row},1":
                        break
                    time.sleep(0.05)
                else:
                    raise AssertionError(f"cursor did not move onto wide grapheme: {cursor}")
                tmux("send-keys", "-t", "aviary:", "Escape")
                tmux("resize-window", "-t", "aviary:", "-x", "80", "-y", "24")
                service.call({"op": "submit", "request": {"identity": "cursor-custom", "agent": "a", "question": "Cursor decision", "options": []}})
                deadline = time.monotonic() + 8
                while "Cursor decision" not in screen():
                    if time.monotonic() > deadline:
                        raise AssertionError("decision did not arrive")
                    time.sleep(0.05)
                tmux("send-keys", "-t", "aviary:", "Enter")
                tmux("send-keys", "-t", "aviary:", "-l", "A鳥")
                deadline = time.monotonic() + 8
                while time.monotonic() < deadline:
                    lines = screen().splitlines()
                    row = next((i for i, line in enumerate(lines) if "Custom answer: A鳥" in line), None)
                    if row is not None:
                        assert "A鳥_" not in lines[row], lines
                        column = lines[row].index("A鳥") + 3  # The wide character occupies two cells.
                        cursor = tmux("display-message", "-p", "-t", "aviary:", "#{cursor_x},#{cursor_y},#{cursor_flag}").stdout.strip()
                        assert cursor == f"{column},{row},1", (cursor, lines)
                        break
                    time.sleep(0.05)
                else:
                    raise AssertionError(f"custom cursor not rendered: {screen()}")
                # Move to a character inside a long draft; the insertion cursor
                # must cover that character, not a synthetic blank at the edge
                # of the abbreviated preview.
                tmux("send-keys", "-t", "aviary:", "-l", "a" * 60 + "Z" + "b" * 20)
                tmux("send-keys", "-N", "21", "-t", "aviary:", "Left")
                for width, height in [(40, 12), (80, 24)]:
                    tmux("resize-window", "-t", "aviary:", "-x", str(width), "-y", str(height))
                    deadline = time.monotonic() + 8
                    while time.monotonic() < deadline:
                        lines = screen().splitlines()
                        cursor = tmux("display-message", "-p", "-t", "aviary:", "#{cursor_x},#{cursor_y},#{cursor_flag}").stdout.strip()
                        x, y, visible = (int(value) for value in cursor.split(","))
                        if visible and y < len(lines) and x < len(lines[y]) and lines[y][x] == "Z":
                            break
                        time.sleep(0.05)
                    else:
                        raise AssertionError(f"custom cursor missed long-draft character at {width}x{height}: {cursor}, {lines!r}")
                tmux("send-keys", "-t", "aviary:", "Escape")
                deadline = time.monotonic() + 8
                while time.monotonic() < deadline:
                    cursor_visible = tmux("display-message", "-p", "-t", "aviary:", "#{cursor_flag}").stdout.strip()
                    if cursor_visible == "0":
                        break
                    time.sleep(0.05)
                else:
                    raise AssertionError("cursor remained visible after leaving editor")
            finally:
                tmux("kill-server", check=False)
    print("Instruction editing preserves Unicode graphemes and block cursor alignment")


if __name__ == "__main__":
    main()
