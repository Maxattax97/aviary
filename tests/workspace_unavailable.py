#!/usr/bin/env python3
"""Workspace references fail safely outside a tmux session."""
import os
from support import Service, Terminal


def main():
    with Service() as service:
        service.call({"op": "create_channel", "channel": {"name": "team", "members": ["a", "operator"]}})
        for identity, context in (("Malformed", "tmux-pane:1:%2:3;touch /tmp/never-execute"), ("Outside tmux", "tmux-pane:1:%2:3")):
            service.call({"op": "send_message", "message": {"identity": identity, "channel": "team", "sender": "a", "target": {"kind": "participant", "name": "operator"}, "body": identity, "context": context}})
        env = dict(os.environ)
        env.pop("TMUX", None)
        env.pop("TMUX_PANE", None)
        with Terminal(service, env=env) as terminal:
            terminal.expect("No decisions")
            terminal.send("i")
            terminal.expect("Malformed")
            terminal.send("O")
            terminal.expect("unsupported workspace reference")
            terminal.send("l")
            terminal.expect("Outside tmux")
            terminal.send("O")
            terminal.expect("open Aviary inside the source tmux session")
            terminal.send("q")
            terminal.expect("No decisions")
            terminal.quit()
    print("Malformed and unavailable workspace references were rejected")


if __name__ == "__main__":
    main()
