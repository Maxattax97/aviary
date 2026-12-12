#!/usr/bin/env python3
"""Wheel scrolling in help and search results without activating records."""
from support import Service, Terminal
from mouse_wheel import snapshot, wheel, wait_for_change, assert_wheel_inert, wheel_until_boundary


def main():
    with Service() as service:
        for n in range(15):
            service.call({"op":"submit", "request":{"identity":f"wheel-search-{n}", "agent":"agent", "question":f"wheel-search-item-{n:02}", "options":[]}})
        with Terminal(service) as terminal:
            terminal.expect("wheel-search-item-00")
            terminal.send("?")
            terminal.expect("Keyboard help")
            before = snapshot(terminal)
            assert_wheel_inert(terminal, True, 10, 0, before)
            wheel(terminal, True, 10, 4)
            after = wait_for_change(terminal, before)
            assert after != before
            bottom = wheel_until_boundary(terminal, True, 10, 4)
            assert_wheel_inert(terminal, True, 10, 4, bottom)
            wheel(terminal, False, 10, 4)
            wait_for_change(terminal, bottom)
            terminal.send("\x1b")
            terminal.expect("wheel-search-item-00")
            terminal.send("/wheel-search-item\r")
            terminal.expect("wheel-search-item-00")
            before = snapshot(terminal)
            assert_wheel_inert(terminal, True, 10, 0, before)
            wheel(terminal, True, 10, 4)
            after = wait_for_change(terminal, before)
            assert "> Decision agent: wheel-search-item-03" in after
            bottom = wheel_until_boundary(terminal, True, 10, 4)
            assert "> Decision agent: wheel-search-item-14" in bottom
            assert_wheel_inert(terminal, True, 10, 4, bottom)
            wheel(terminal, False, 10, 4)
            after = wait_for_change(terminal, bottom)
            assert "> Decision agent: wheel-search-item-11" in after
            terminal.send("\x1b")
            terminal.expect("wheel-search-item-00")
            terminal.quit()
        assert len(service.call({"op":"decision_queue"})["requests"]) == 15
    print("Help and search wheel scrolling respected boundaries without activating records")


if __name__ == "__main__":
    main()
