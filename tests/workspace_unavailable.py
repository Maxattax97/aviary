#!/usr/bin/env python3
"""Workspace references fail safely outside a tmux session."""
import os
from support import Service, Terminal


def main():
    with Service() as service:
        service.call({"op": "create_channel", "channel": {"name": "team", "members": ["a", "operator"]}})
        for identity, context in (("Malformed", "tmux-pane:1:%2:3;touch /tmp/never-execute"), ("Outside tmux", "tmux-pane:1:%2:3"), ("Ambiguous", "work\naviary-workspace=tmux-pane:1:%2:3\naviary-workspace=tmux-pane:1:%3:4")):
            service.call({"op": "send_message", "message": {"identity": identity, "channel": "team", "sender": "a", "target": {"kind": "participant", "name": "operator"}, "body": identity, "context": context, "expects_reply": identity == "Outside tmux"}})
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
            terminal.send("l")
            terminal.expect("Ambiguous")
            terminal.send("O")
            terminal.expect("multiple workspace references are ambiguous")
            terminal.send("q")
            terminal.expect("No decisions")
            terminal.send("v")
            terminal.expect("Awaiting responses")
            terminal.send("w")
            terminal.expect("Outside tmux")
            terminal.send("H")
            terminal.expect("History | messages")
            terminal.expect("Identity: Outside tmux")
            terminal.send("O")
            terminal.expect("open Aviary inside the source tmux session")
            terminal.send("q")
            terminal.expect("Outside tmux")
            terminal.send("q")
            terminal.expect("No decisions")
            decision = service.call({"op": "submit", "request": {"identity": "bad-workspace", "agent": "a", "question": "Malformed decision workspace", "options": ["Yes"], "context": "tmux-pane:1:%2:3;invalid"}})["id"]
            terminal.expect("Malformed decision workspace")
            terminal.send("O")
            terminal.expect("unsupported workspace reference")
            terminal.send("H")
            terminal.expect("Identity: bad-workspace")
            terminal.send("O")
            terminal.expect("unsupported workspace reference")
            assert service.call({"op": "get", "id": decision})["answer"] is None
            terminal.send("q")
            terminal.quit()
    print("Malformed and unavailable workspace references were rejected")


if __name__ == "__main__":
    main()
