#!/usr/bin/env python3
"""Exercise operator message identity/channel overrides and explicit routing review."""
from support import Service, Terminal


def main():
    with Service() as service:
        service.call({"op": "create_channel", "channel": {"name": "all", "members": ["operator", "a"]}})
        service.call({"op": "create_channel", "channel": {"name": "team", "members": ["operator", "b"]}})
        with Terminal(service) as terminal:
            terminal.expect("No decisions")
            terminal.send("m")
            terminal.expect("Destination: all · group")
            terminal.send("\x02")  # Ctrl-B channel
            terminal.expect("Edit channel")
            terminal.send("\x7f" * 3 + "\r")
            terminal.expect("Edit channel")  # Empty channel cannot be selected.
            terminal.send("\x1b")
            terminal.expect("Destination: all · group")
            terminal.send("\x02")
            terminal.expect("Edit channel")
            terminal.send("\x7f" * 3 + "team\r")
            terminal.expect("Destination: team · group")
            terminal.send("\x19")  # Ctrl-Y identity
            terminal.expect("Edit submission identity")
            terminal.send("\x7f" * 100 + "operator-custom-id\r")
            terminal.expect("operator-custom-id")
            terminal.send("\x14")
            terminal.expect("Choose recipient")
            terminal.send("b\r")
            terminal.expect("Destination: team · b")
            terminal.send("\x10")  # Ctrl-P full routing
            terminal.expect("Full routing and identity")
            terminal.expect("operator-custom-id")
            terminal.expect("team")
            terminal.send("\x1b")
            terminal.expect("Compose instruction")
            terminal.send("Directed work\r")
            terminal.expect("Instruction sent")
            terminal.quit()
        messages = service.call({"op": "inbox", "participant": "b"})["messages"]
        assert len(messages) == 1
        message = messages[0]["message"]
        assert (message["identity"], message["channel"], message["body"]) == ("operator-custom-id", "team", "Directed work")
        assert service.call({"op": "inbox", "participant": "a"})["messages"] == []
    print("Composer identity, channel, recipient and full routing review passed")


if __name__ == "__main__":
    main()
