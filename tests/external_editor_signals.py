#!/usr/bin/env python3
"""Interrupt a running editor and verify terminal and child cleanup."""
import os
import signal
import tempfile
import termios
from pathlib import Path
from support import Service, Terminal


def main():
    with tempfile.TemporaryDirectory(prefix="aviary-editor-signal-") as directory, Service() as service:
        pid_file = Path(directory) / "editor.pid"
        editor = Path(directory) / "editor"
        editor.write_text('#!/bin/sh\necho $$ > "$AVIARY_TEST_EDITOR_PID"\nprintf "EDITOR RUNNING\\n"\nexec sleep 30\n')
        editor.chmod(0o700)
        env = dict(os.environ, VISUAL=str(editor), AVIARY_TEST_EDITOR_PID=str(pid_file), TMPDIR=directory)
        for signum in (signal.SIGINT, signal.SIGTERM):
            with Terminal(service, env=env) as terminal:
                terminal.expect("No decisions")
                terminal.send("m")
                terminal.expect("Compose instruction")
                terminal.send("Unsent draft")
                terminal.send("\x18")
                terminal.expect("EDITOR RUNNING")
                child = int(pid_file.read_text())
                terminal.process.send_signal(signum)
                assert terminal.process.wait(timeout=5) == 0
                assert termios.tcgetattr(terminal.slave) == terminal.settings
                try:
                    os.kill(child, 0)
                except ProcessLookupError:
                    pass
                else:
                    raise AssertionError("editor child remained alive")
                assert not list(Path(directory).glob("aviary-draft-*"))
            assert service.call({"op": "inbox_page", "participant": "operator", "offset": 0})["messages"] == []
    print("SIGINT and SIGTERM stop the running editor and restore terminal state")


if __name__ == "__main__":
    main()
