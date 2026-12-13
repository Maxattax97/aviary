#!/usr/bin/env python3
"""Persist and exercise configured function keys, including conflict errors."""
import json
import os
import subprocess
import tempfile
from pathlib import Path
from support import BINARY, Service, Terminal


def main():
    with tempfile.TemporaryDirectory(prefix="aviary-keybindings-") as directory, Service() as service:
        config = Path(directory) / "aviary" / "keybindings.json"
        config.parent.mkdir()
        decision = service.call({"op": "submit", "request": {"identity": "bindings-decision", "agent": "agent", "question": "Bindings decision", "options": []}})["id"]
        service.call({"op": "create_channel", "channel": {"name": "binding-team", "members": ["agent", "operator"]}})
        service.call({"op": "send_message", "message": {"identity": "bindings-message", "channel": "binding-team", "sender": "agent", "target": {"kind": "participant", "name": "operator"}, "body": "Bindings inbox message", "expects_reply": True}})
        notice = service.call({"op": "submit_notice", "notice": {"identity": "bindings-notice", "agent": "agent", "work": "Bindings notice", "result": "done"}})["id"]
        config.write_text(json.dumps({"overview": "F1", "inbox": "F2", "notices": "F3", "compose": "F4", "history": "F5", "lookup": "F6", "filter": "F7", "search": "F8", "resurfacing": "F9", "linked_reply": "F10", "defer": "F11", "dismiss": "F12"}))
        env = dict(os.environ, XDG_CONFIG_HOME=directory)
        # Run twice to prove the same saved settings are loaded after restart.
        for _ in range(2):
            with Terminal(service, env=env) as terminal:
                terminal.expect("Bindings decision")
                terminal.send("?")
                terminal.expect("F2 inbox")
                terminal.expect("F7 filter")
                terminal.expect("F8 search")
                terminal.expect("F9 resurfacing")
                terminal.expect("F1 overview")
                terminal.expect("F5 selected")
                terminal.expect("F6 lookup")
                terminal.expect("F10 Reply")
                terminal.expect("F11 defer")
                terminal.send("\x1b")
                terminal.expect("Bindings decision")
                terminal.send("\x1b[21~")  # F10 opens a linked decision reply.
                terminal.expect("Compose follow-up")
                terminal.send("\x1b")
                terminal.expect("Bindings decision")
                terminal.send("\x1b[18~")  # F7 filters the decision queue.
                terminal.expect("Filter decisions:")
                terminal.send("a")
                terminal.send("\x1b[19~")  # F8 searches retained records.
                terminal.expect("Search records:")
                terminal.send("\x1b")
                terminal.expect("Bindings decision")
                terminal.send("\x1b[20~")  # F9 opens and closes resurfacing.
                terminal.expect("F9 returns to decisions")
                terminal.send("\x1b[20~")
                terminal.expect("Bindings decision")
                terminal.send("iHg")  # Replaced bindings do not open the old actions.
                terminal.send("\x1b[15~")  # F5 opens selected history.
                terminal.expect("History | decisions")
                terminal.send("q")
                terminal.expect("Bindings decision")
                terminal.send("\x1b[17~")  # F6 opens history lookup.
                terminal.expect("History lookup")
                terminal.send(f"d{decision}\r")
                terminal.expect("History | decisions")
                terminal.send("q")
                terminal.expect("Bindings decision")
                terminal.send("\x1bOP")  # F1
                terminal.expect("Overview")
                terminal.send("q")
                terminal.expect("Bindings decision")
                terminal.send("\x1bOQ")  # F2
                terminal.expect("Bindings inbox message")
                terminal.expect("F5 history")
                terminal.send("\x1b[15~")
                terminal.expect("message #1")
                terminal.send("q")
                terminal.expect("Bindings inbox message")
                terminal.send("r")  # Resurfacing remapping must not disable inbox replies.
                terminal.expect("Compose reply")
                terminal.send("\x1b")
                terminal.expect("Bindings inbox message")
                terminal.send("q")
                terminal.expect("Bindings decision")
                terminal.send("\x1bOR")  # F3
                terminal.expect("Bindings notice")
                terminal.expect("F10 Reply")
                terminal.send("\x1b[21~")
                terminal.expect("Compose follow-up")
                terminal.send("\x1b")
                terminal.expect("Bindings notice")
                terminal.send("q")
                terminal.expect("Bindings decision")
                terminal.send("\x1bOS")  # F4
                terminal.expect("Compose instruction")
                terminal.send("typed-v-and-i")
                terminal.send("\x1bOP")  # Function key must not navigate during editing.
                terminal.expect("typed-v-and-i")
                terminal.send("\x1b")
                terminal.expect("Bindings decision")
                terminal.quit()
        with Terminal(service, env=env) as terminal:
            terminal.expect("Bindings decision")
            terminal.send("\x1b[23~")  # F11 defers the selected decision.
            terminal.expect("Decision deferred")
            terminal.send("\x1bOR")  # F3 opens notices.
            terminal.expect(f"Notice #{notice}")
            terminal.expect("F12 dismiss")
            terminal.send("\x1b[24~")  # F12 dismisses the selected notice.
            terminal.expect("Notice dismissed")
            terminal.send("q")
            terminal.expect("Bindings decision")
            terminal.quit()
        assert service.call({"op": "get", "id": decision})["answer"] is None
        assert any(item["id"] == notice and item["dismissed"] for item in service.call({"op": "notices_page", "include_dismissed": True})["notices"])
        # These bindings replace only the primary queue actions. Restart the
        # terminal to exercise the saved configuration through the real UI.
        config.write_text(json.dumps({"inbox": "F2", "inbox_filter": "F5", "workspace": "F6"}))
        for _ in range(2):
            with Terminal(service, env=env) as terminal:
                terminal.expect("Bindings decision")
                terminal.send("?")
                terminal.expect("F6 workspace")
                terminal.expect("F5 toggles unhandled")
                terminal.send("\x1b")
                terminal.expect("Bindings decision")
                terminal.send("\x1bOQ")  # F2 opens inbox.
                terminal.expect("Bindings inbox message")
                terminal.expect("F6 workspace")
                terminal.send("\x1b[15~")  # F5 switches to unhandled inbox.
                terminal.expect("Operator inbox · unhandled")
                terminal.send("\x1b[15~")
                terminal.expect("Bindings inbox message")
                terminal.send("\x1b[17~")  # F6 reports missing workspace safely.
                terminal.expect("Workspace unavailable")
                terminal.quit()
        config.write_text(json.dumps({"history": "F1", "linked_reply": "F1"}))
        result = subprocess.run([str(BINARY), "tui", service.address], env=env, text=True, capture_output=True, timeout=10)
        assert result.returncode != 0 and "conflicting keybinding F1" in result.stderr
        config.write_text(json.dumps({"overview": "F13"}))
        result = subprocess.run([str(BINARY), "tui", service.address], env=env, text=True, capture_output=True, timeout=10)
        assert result.returncode != 0 and "F1 through F12" in result.stderr
    print("Saved terminal bindings survived restart; conflicts and invalid keys were reported")


if __name__ == "__main__":
    main()
