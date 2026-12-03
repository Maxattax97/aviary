#!/usr/bin/env python3
"""Pasted newlines remain draft text until an explicit submission."""
from support import Service, Terminal


def paste(text):
    return "\x1b[200~" + text + "\x1b[201~"


def main():
    with Service() as service:
        service.call({"op": "create_channel", "channel": {"name": "all", "members": ["operator", "a"]}})
        decision = service.call({"op": "submit", "request": {"identity": "paste-decision", "agent": "a", "question": "Paste answer?", "options": []}})["id"]
        with Terminal(service) as terminal:
            terminal.expect("Paste answer?")
            terminal.send("m")
            terminal.expect("Compose instruction")
            terminal.send("\x14")
            terminal.expect("Choose recipient")
            terminal.send(paste("a\n"))
            terminal.expect("Name: a")
            terminal.send("\x1b")
            terminal.expect("Destination: all · group")
            terminal.send(paste("first\nsecond"))
            terminal.expect("first↵second")
            assert service.call({"op": "inbox", "participant": "a"})["messages"] == []
            terminal.send("\x01X\x05\x0eend")
            terminal.expect("Xsecond↵end")
            assert service.call({"op": "inbox", "participant": "a"})["messages"] == []
            terminal.send("\r")
            service.wait_for(lambda: len(service.call({"op": "inbox", "participant": "a"})["messages"]) == 1, "explicit instruction")
            assert service.call({"op": "inbox", "participant": "a"})["messages"][0]["message"]["body"] == "first\nXsecond\nend"
            terminal.expect("Paste answer?")
            terminal.send("\r")
            terminal.expect("Enter submits")
            terminal.send(paste("alpha\nbeta"))
            terminal.expect("alpha↵beta")
            assert service.call({"op": "get", "id": decision})["answer"] is None
            terminal.send("\x01X\x05\x0eend")
            terminal.expect("Xbeta↵end")
            assert service.call({"op": "get", "id": decision})["answer"] is None
            terminal.send("\r")
            service.wait_for(lambda: service.call({"op": "get", "id": decision})["answer"] is not None, "explicit custom answer")
            assert service.call({"op": "get", "id": decision})["answer"] == {"type": "custom", "value": "alpha\nXbeta\nend"}
            terminal.expect("No decisions")
            terminal.quit()
    print("Bracketed multiline paste retained without submitting until Enter")


if __name__ == "__main__":
    main()
