#!/usr/bin/env python3
"""External editor success, cancellation and failure preserve terminal drafts."""
import os
import tempfile
from pathlib import Path
from support import Service, Terminal


def main():
    with tempfile.TemporaryDirectory(prefix="aviary-editor-") as directory, Service() as service:
        mode = Path(directory) / "mode"
        editor = Path(directory) / "editor"
        editor.write_text('#!/bin/sh\ncase "$(cat "$AVIARY_TEST_EDITOR_MODE")" in\n  success) printf " edited" >> "$1"; exit 0;;\n  interactive) printf "EDITOR READY\\n"; IFS= read -r value; printf " %s" "$value" >> "$1"; exit 0;;\n  cancel) printf " discarded" >> "$1"; exit 1;;\n  fail) exit 2;;\n  invalid) printf "\\377" > "$1"; exit 0;;\nesac\n')
        editor.chmod(0o700)
        env = dict(os.environ, VISUAL=str(editor), AVIARY_TEST_EDITOR_MODE=str(mode), TMPDIR=directory)
        mode.write_text("interactive")
        with Terminal(service, env=env) as terminal:
            terminal.expect("No decisions")
            terminal.send("m")
            terminal.expect("Compose instruction")
            terminal.send("Original")
            terminal.expect("Original")
            terminal.send("\x18")
            terminal.expect("EDITOR READY")
            terminal.send("edited\n")
            terminal.expect("Editor returned; draft updated")
            terminal.expect("Original edited")
            mode.write_text("cancel")
            terminal.send("\x18")
            terminal.expect("Editor did not update draft")
            terminal.expect("Original edited")
            mode.write_text("fail")
            terminal.send("\x18")
            terminal.expect("Editor did not update draft")
            screen = terminal.expect("Original edited")
            assert b"discarded" not in screen
            terminal.send("!")
            terminal.expect("Original edited!")
            terminal.send("\x1b")
            terminal.expect("No decisions")
            terminal.quit()
        request = service.call({"op": "submit", "request": {"identity": "editor-custom", "agent": "agent", "question": "Editor custom", "options": []}})["id"]
        mode.write_text("success")
        with Terminal(service, env=env) as terminal:
            terminal.expect("Editor custom")
            terminal.send("j\r")
            terminal.expect("Custom answer")
            terminal.send("Before")
            terminal.send("\x18")
            terminal.expect("Editor returned; draft updated")
            terminal.expect("Before edited")
            mode.write_text("invalid")
            terminal.send("\x18")
            terminal.expect("Editor did not update draft")
            terminal.expect("Before edited")
            terminal.send("\r")
            service.wait_for(lambda: service.call({"op": "get", "id": request})["answer"] == {"type": "custom", "value": "Before edited"}, "edited custom answer")
            terminal.quit()
        service.call({"op": "create_channel", "channel": {"name": "editor-team", "members": ["agent", "operator"]}})
        message = service.call({"op": "send_message", "message": {"identity": "editor-request", "channel": "editor-team", "sender": "agent", "target": {"kind": "participant", "name": "operator"}, "body": "Editor reply", "expects_reply": True}})["id"]
        mode.write_text("success")
        with Terminal(service, env=env) as terminal:
            terminal.expect("No decisions")
            terminal.send("i")
            terminal.expect("Editor reply")
            terminal.send("r")
            terminal.expect("Retry identity")
            terminal.send("editor-reply-id\r")
            terminal.expect("Reply text")
            terminal.send("Reply")
            terminal.send("\x18")
            terminal.expect("Editor returned; draft updated")
            terminal.expect("Reply edited")
            terminal.send("\r")
            terminal.expect("Review reply")
            terminal.send("\r")
            terminal.expect("Reply sent")
            terminal.send("q")
            terminal.expect("No decisions")
            terminal.quit()
        response = service.call({"op": "get_message_response", "id": message})
        assert response["response"]["message"]["body"] == "Reply edited"
        assert not list(Path(directory).glob("aviary-draft-*"))
    print("External editor updates draft; cancellation and failure preserve it")


if __name__ == "__main__":
    main()
