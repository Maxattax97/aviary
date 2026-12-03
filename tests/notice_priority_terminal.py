#!/usr/bin/env python3
"""Exercise notice priorities and independent dismissal through the TUI."""
from support import Service, Terminal


def main():
    with Service() as service:
        ids = []
        for identity, priority in (("low", 0), ("high", 5), ("missing", None)):
            notice = {"identity": identity, "agent": "a", "work": identity, "result": "done"}
            if priority is not None:
                notice["priority"] = priority
            ids.append(service.call({"op": "submit_notice", "notice": notice})["id"])
        with Terminal(service) as terminal:
            terminal.expect("No decisions")
            terminal.send("n")
            terminal.expect("Priority: 0")
            terminal.send("l")
            terminal.expect("Priority: 5")
            terminal.send("d")
            terminal.expect("Notice dismissed")
            terminal.expect("Priority: 0")
            terminal.send("l")
            terminal.expect("Priority: unspecified")
            terminal.send("h")
            terminal.expect("Priority: 0")
            terminal.send("n")
            terminal.expect("No decisions")
            terminal.quit()
        remaining = service.call({"op": "notices_page"})["notices"]
        assert [item["id"] for item in remaining] == [ids[0], ids[2]]
    print("Notice priorities and independent dismissal passed")


if __name__ == "__main__":
    main()
