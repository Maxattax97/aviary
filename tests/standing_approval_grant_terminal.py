#!/usr/bin/env python3
"""Create a scoped standing approval only after reviewing its fields."""
from support import Service, Terminal


def main():
    with Service() as service:
        with Terminal(service, columns=40, rows=12) as terminal:
            terminal.expect("No decisions")
            terminal.send("v")
            terminal.expect("Standing approvals")
            terminal.send("P")
            terminal.expect("No approvals on this page")
            terminal.send("g")
            terminal.expect("Participant (exact label)")
            terminal.send("worker?one\r")
            terminal.expect("Action class (exact label)")
            terminal.send("push:project-one\r")
            terminal.expect("Report-back instruction")
            terminal.send("Report the result and exact revision\r")
            screen = terminal.expect("Review standing approval")
            assert service.call({"op":"standing_approvals_page"})["approvals"] == []
            for _ in range(20):
                if b"Enter grants" in screen:
                    break
                terminal.send("\r")
                screen = terminal.expect("Review standing approval")
                assert service.call({"op":"standing_approvals_page"})["approvals"] == []
            else:
                raise AssertionError("Review never reached the final page")
            terminal.send("\r")
            terminal.expect("Standing approval recorded", timeout=12)
            result = service.call({"op":"check_standing_approval", "participant":"worker?one", "action_class":"push:project-one"})
            assert result["outcome"] == "standing_approval" and result["report_back"] == "Report the result and exact revision"
            terminal.send("q")
            terminal.expect("Standing approvals")
            terminal.send("q")
            terminal.expect("No decisions")
            terminal.quit()
    print("Terminal reviewed and explicitly granted exact-scope standing approval")


if __name__ == "__main__":
    main()
