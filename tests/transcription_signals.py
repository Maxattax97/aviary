#!/usr/bin/env python3
"""A terminal shutdown cannot leave the reference recorder running."""
import os
import signal
import tempfile
import termios
import time
from pathlib import Path
from support import ROOT, Service, Terminal


def main():
    with tempfile.TemporaryDirectory(prefix="aviary-speech-signal-") as directory, Service() as service:
        recorder = Path(directory) / "arecord"
        pidfile = Path(directory) / "recorder.pid"
        recorder.write_text('#!/bin/sh\necho $$ > "$AVIARY_TEST_RECORDER_PID"\nexec sleep 30\n')
        recorder.chmod(0o700)
        env = dict(os.environ, PATH=directory + os.pathsep + os.environ.get("PATH", ""),
                   AVIARY_TRANSCRIBER=str(ROOT / "examples/transcription/whisper_http.py"),
                   AVIARY_TRANSCRIPTION_URL="http://127.0.0.1:1/transcriptions",
                   AVIARY_TRANSCRIPTION_MODEL="test", AVIARY_TRANSCRIPTION_SECONDS="30",
                   AVIARY_TEST_RECORDER_PID=str(pidfile))
        for signum in (signal.SIGINT, signal.SIGTERM):
            pidfile.unlink(missing_ok=True)
            with Terminal(service, env=env) as terminal:
                terminal.expect("No decisions")
                terminal.send("m")
                terminal.expect("Compose instruction")
                terminal.send("Unsent draft")
                terminal.send("\x17")
                terminal.expect("Recording for 30 seconds")
                deadline = time.monotonic() + 5
                while not pidfile.exists() and time.monotonic() < deadline:
                    time.sleep(0.02)
                child = int(pidfile.read_text())
                terminal.process.send_signal(signum)
                assert terminal.process.wait(timeout=5) == 0
                assert termios.tcgetattr(terminal.slave) == terminal.settings
                deadline = time.monotonic() + 5
                while time.monotonic() < deadline:
                    try:
                        state = Path(f"/proc/{child}/stat").read_text().split(") ", 1)[1][0]
                    except FileNotFoundError:
                        break
                    if state == "Z":
                        break
                    time.sleep(0.02)
                else:
                    raise AssertionError("recorder remained active after terminal shutdown")
                assert service.call({"op": "inbox_page", "participant": "operator", "offset": 0})["messages"] == []
    print("Interrupted transcription stopped the recorder and restored the terminal")


if __name__ == "__main__":
    main()
