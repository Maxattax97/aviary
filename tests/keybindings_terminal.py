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
        config.write_text(json.dumps({"overview": "F1", "inbox": "F2", "notices": "F3", "compose": "F4"}))
        env = dict(os.environ, XDG_CONFIG_HOME=directory)
        # Run twice to prove the same saved settings are loaded after restart.
        for _ in range(2):
            with Terminal(service, env=env) as terminal:
                terminal.expect("No decisions")
                terminal.send("?")
                terminal.expect("F2 inbox")
                terminal.expect("F1 overview")
                terminal.send("\x1b")
                terminal.expect("No decisions")
                terminal.send("i")  # The old primary-navigation binding is replaced.
                terminal.send("\x1bOP")  # F1
                terminal.expect("Overview")
                terminal.send("q")
                terminal.expect("No decisions")
                terminal.send("\x1bOQ")  # F2
                terminal.expect("Operator inbox")
                terminal.send("q")
                terminal.expect("No decisions")
                terminal.send("\x1bOR")  # F3
                terminal.expect("Completion notices")
                terminal.send("q")
                terminal.expect("No decisions")
                terminal.send("\x1bOS")  # F4
                terminal.expect("Compose instruction")
                terminal.send("typed-v-and-i")
                terminal.send("\x1bOP")  # Function key must not navigate during editing.
                terminal.expect("typed-v-and-i")
                terminal.send("\x1b")
                terminal.expect("No decisions")
                terminal.quit()
        config.write_text(json.dumps({"overview": "F1", "inbox": "F1"}))
        result = subprocess.run([str(BINARY), "tui", service.address], env=env, text=True, capture_output=True, timeout=10)
        assert result.returncode != 0 and "conflicting keybinding F1" in result.stderr
        config.write_text(json.dumps({"overview": "F13"}))
        result = subprocess.run([str(BINARY), "tui", service.address], env=env, text=True, capture_output=True, timeout=10)
        assert result.returncode != 0 and "F1 through F12" in result.stderr
    print("Saved terminal bindings survived restart; conflicts and invalid keys were reported")


if __name__ == "__main__":
    main()
