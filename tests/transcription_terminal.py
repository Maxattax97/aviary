#!/usr/bin/env python3
"""Transcription is inserted into drafts and failures preserve their content."""
import os
import tempfile
from pathlib import Path
from support import Service, Terminal


def main():
    with tempfile.TemporaryDirectory(prefix="aviary-transcriber-") as directory, Service() as service:
        mode = Path(directory) / "mode"
        adapter = Path(directory) / "adapter"
        adapter.write_text('#!/bin/sh\ncase "$(cat "$AVIARY_TEST_MODE")" in\n  ok) printf " spoken";;\n  fail) printf "discarded"; exit 1;;\n  invalid) printf "\\377";;\n  empty) exit 0;;\nesac\n')
        adapter.chmod(0o700)
        env = dict(os.environ, AVIARY_TRANSCRIBER=str(adapter), AVIARY_TEST_MODE=str(mode))
        mode.write_text("ok")
        with Terminal(service, env=env) as terminal:
            terminal.expect("No decisions")
            terminal.send("m")
            terminal.expect("Compose instruction")
            terminal.send("Original")
            terminal.send("\x17")
            terminal.expect("Transcription inserted; review draft")
            terminal.expect("Original spoken")
            mode.write_text("fail")
            terminal.send("\x17")
            terminal.expect("Transcription did not update draft")
            assert b"discarded" not in terminal.expect("Original spoken")
            terminal.send("!")
            terminal.expect("Original spoken!")
            mode.write_text("empty")
            terminal.send("\x17")
            terminal.expect("Transcription returned no text")
            terminal.expect("Original spoken!")
            terminal.send("\x1b")
            terminal.expect("No decisions")
            terminal.quit()
        decision = service.call({"op": "submit", "request": {"identity": "transcription-custom", "agent": "agent", "question": "Transcription custom", "options": []}})["id"]
        mode.write_text("ok")
        with Terminal(service, env=env) as terminal:
            terminal.expect("Transcription custom")
            terminal.send("j\r")
            terminal.expect("Custom answer")
            terminal.send("Before")
            terminal.send("\x17")
            terminal.expect("Transcription inserted; review draft")
            terminal.expect("Before spoken")
            assert service.call({"op": "get", "id": decision})["answer"] is None
            mode.write_text("invalid")
            terminal.send("\x17")
            terminal.expect("Transcription did not update draft")
            terminal.expect("Before spoken")
            terminal.send("\r")
            service.wait_for(lambda: service.call({"op": "get", "id": decision})["answer"] == {"type": "custom", "value": "Before spoken"}, "reviewed custom answer")
            terminal.quit()
    print("Transcription drafts and failure preservation passed")


if __name__ == "__main__":
    main()
