#!/usr/bin/env python3
"""Check terminal restoration on external SIGINT and SIGTERM."""

import os
import select
import signal
import termios

from support import Service, Terminal


def main() -> None:
    with Service() as service:
        request_id = service.call(
            {
                "op": "submit",
                "request": {
                    "identity": "signal-test",
                    "agent": "agent",
                    "question": "Signal draft",
                    "options": [],
                },
            }
        )["id"]
        for signum in (signal.SIGINT, signal.SIGTERM):
            with Terminal(service) as terminal:
                captured = bytearray()
                feed = terminal._feed_screen
                def capture(chunk):
                    captured.extend(chunk)
                    feed(chunk)
                terminal._feed_screen = capture
                terminal.expect("Signal draft")
                assert b"\x1b[2 q" in captured, "steady block cursor was not requested"
                terminal.send("j\rdraft")
                terminal.expect("Custom answer: draft")
                terminal.process.send_signal(signum)
                assert terminal.process.wait(timeout=5) == 0
                assert termios.tcgetattr(terminal.slave) == terminal.settings
                output = b""
                while select.select([terminal.master], [], [], 0)[0]:
                    try:
                        output += os.read(terminal.master, 65536)
                    except OSError:
                        break
                assert b"\x1b[?2004l" in output, "bracketed paste was not disabled"
                assert b"\x1b[0 q" in output, "cursor shape was not restored"
            assert service.call({"op": "get", "id": request_id})["answer"] is None
        with Terminal(service) as terminal:
            terminal.expect("Signal draft")
            terminal.send("j\rdraft")
            terminal.expect("Custom answer: draft")
            terminal.send("\x1b")
            terminal.expect("Signal draft")
            terminal.quit()
            output = b""
            while select.select([terminal.master], [], [], 0)[0]:
                try:
                    output += os.read(terminal.master, 65536)
                except OSError:
                    break
            assert b"\x1b[?2004l" in output, "normal exit did not disable bracketed paste"
            assert b"\x1b[0 q" in output, "normal exit did not restore cursor shape"
        assert service.call({"op": "get", "id": request_id})["answer"] is None
    print(
        "Terminal restored after normal exit, SIGINT and SIGTERM; unsent drafts were not submitted"
    )


if __name__ == "__main__":
    main()
