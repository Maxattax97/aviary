#!/usr/bin/env python3
"""Refresh live search while retaining the selected record and query draft."""
from support import Service, Terminal
from terminal_reconnect import restart, stop


def main():
    with Service() as service:
        service.call({"op": "create_channel", "channel": {"name": "all", "members": ["operator", "agent"]}})
        for i in range(25):
            service.call({"op": "send_message", "message": {"identity": f"search-refresh-{i}", "channel": "all", "sender": "agent", "target": {"kind": "participant", "name": "operator"}, "body": f"needle-{i:02}"}})
        with Terminal(service) as terminal:
            terminal.expect("No decisions")
            terminal.send("/needle\r")
            terminal.expect("> Message agent: needle-00")
            terminal.send("j" * 24)
            terminal.expect("> Message agent: needle-24")
            service.call({"op": "submit", "request": {"identity": "search-refresh-decision", "agent": "agent", "question": "needle decision", "options": []}})
            terminal.expect("> Message agent: needle-24", timeout=10)
            service.call({"op": "send_message", "message": {"identity": "search-refresh-new", "channel": "all", "sender": "agent", "target": {"kind": "participant", "name": "operator"}, "body": "needle-new"}})
            terminal.expect("needle-new", timeout=10)
            terminal.expect("> Message agent: needle-24")
            stop(service)
            terminal.expect("Search unavailable", timeout=8)
            restart(service)
            terminal.expect("> Message agent: needle-24", timeout=10)
            terminal.send("e-x")
            terminal.expect("Search records: needle-x")
            service.call({"op": "submit_notice", "notice": {"identity": "search-refresh-n", "agent": "agent", "work": "update", "result": "done"}})
            terminal.expect("Search records: needle-x")
            terminal.send("\r")
            terminal.expect("No matching records")
            terminal.send("\x1b")
            terminal.expect("needle decision")
            terminal.quit()
    print("Search refreshed across a page shift and reconnect without losing selection or draft")


if __name__ == "__main__":
    main()
