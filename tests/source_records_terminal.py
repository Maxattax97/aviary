#!/usr/bin/env python3
"""Navigate exact-source records across pages and into history."""
from support import Service, Terminal
from terminal_reconnect import restart, stop


def main():
    with Service() as service:
        service.call({"op": "create_channel", "channel": {"name": "team", "members": ["alpha", "alpha-extra", "beta"]}})
        for n in range(27):
            service.call({"op": "send_message", "message": {"identity": f"source-ui-{n}", "channel": "team", "sender": "alpha", "target": {"kind": "participant", "name": "beta"}, "body": f"Alpha item {n:02}"}})
        service.call({"op": "send_message", "message": {"identity": "source-ui-other", "channel": "team", "sender": "alpha-extra", "target": {"kind": "participant", "name": "beta"}, "body": "alpha misleading"}})
        with Terminal(service) as terminal:
            terminal.expect("No decisions")
            terminal.send("v")
            terminal.expect("z Sources")
            terminal.send("z")
            terminal.expect("Source: alpha")
            terminal.send("\r")
            terminal.expect("Source records: alpha")
            screen = terminal.expect("Alpha item 00")
            assert b"alpha misleading" not in screen
            terminal.send("n")
            terminal.expect("Alpha item 25")
            service.call({"op": "send_message", "message": {"identity": "source-ui-arrival", "channel": "team", "sender": "alpha", "target": {"kind": "participant", "name": "beta"}, "body": "Alpha item 27"}})
            terminal.expect("Alpha item 27", timeout=10)
            stop(service)
            terminal.expect("Search unavailable", timeout=8)
            restart(service)
            terminal.expect("Alpha item 27", timeout=12)
            terminal.send("\r")
            terminal.expect("History | messages")
            terminal.expect("Alpha item 25")
            terminal.send("q")
            terminal.expect("Alpha item 25")
            terminal.send("p")
            terminal.expect("Alpha item 00")
            terminal.send("\x1b")
            terminal.expect("Source: alpha")
            terminal.send("q")
            terminal.expect("No decisions")
            terminal.quit()
    print("Exact-source records page, open history and return to the selected source")


if __name__ == "__main__":
    main()
