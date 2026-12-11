#!/usr/bin/env python3
"""Exercise zero, two and many suggested answers through the operator workflow."""
from support import Service, Terminal
from terminal_reconnect import restart, stop


def main():
    with Service() as service:
        requests = [
            {"identity": "suggestions-none", "agent": "agent", "question": "No suggestions", "options": []},
            {"identity": "suggestions-two", "agent": "agent", "question": "Two suggestions", "options": ["Yes", "No"]},
            {"identity": "suggestions-many", "agent": "agent", "question": "Many suggestions",
             "options": [f"Option {i}" for i in range(11)], "recommendation": 10, "reason": "Last is best"},
        ]
        ids = [service.call({"op": "submit", "request": request})["id"] for request in requests]
        for request in [
            {"identity": "suggestions-bad-index", "agent": "agent", "question": "Bad", "options": ["Only"], "recommendation": 1, "reason": "Invalid"},
            {"identity": "suggestions-no-reason", "agent": "agent", "question": "Bad", "options": ["Only"], "recommendation": 0},
            {"identity": "suggestions-empty-reason", "agent": "agent", "question": "Bad", "options": ["Only"], "recommendation": 0, "reason": ""},
        ]:
            assert service.run({"op": "submit", "request": request}).returncode != 0
        stop(service)
        restart(service)
        listed = service.call({"op": "list"})["requests"]
        assert [entry["id"] for entry in listed] == ids
        for entry, request in zip(listed, requests):
            assert all(entry["request"].get(key) == value for key, value in request.items())

        with Terminal(service) as terminal:
            terminal.expect("No suggestions")
            assert service.call({"op": "get", "id": ids[0]})["answer"] is None
            terminal.send("\r")
            terminal.expect("Custom answer:")
            terminal.send("Custom result\r")
            service.wait_for(lambda: service.call({"op": "get", "id": ids[0]})["answer"] is not None, "custom answer")
            assert service.call({"op": "get", "id": ids[0]})["answer"] == {"type": "custom", "value": "Custom result"}

            terminal.expect("Two suggestions")
            terminal.expect("1. Yes")
            assert service.call({"op": "get", "id": ids[1]})["answer"] is None
            terminal.send("j")
            terminal.expect("> 2. No")
            terminal.send("\r")
            service.wait_for(lambda: service.call({"op": "get", "id": ids[1]})["answer"] is not None, "two-option answer")
            assert service.call({"op": "get", "id": ids[1]})["answer"] == {"type": "suggested", "index": 1, "value": "No"}

            terminal.expect("Many suggestions")
            terminal.expect("[recommended] Option 10")
            terminal.expect("Option 0")
            terminal.expect("Recommendation reason: Last is best")
            assert service.call({"op": "get", "id": ids[2]})["answer"] is None
            for index in range(10):
                terminal.send("j")
                terminal.expect(f"> {index + 2}. Option {index}")
            for _ in range(10):
                terminal.send("k")
            terminal.expect("> 1. [recommended] Option 10")
            assert service.call({"op": "get", "id": ids[2]})["answer"] is None
            terminal.send("\r")
            service.wait_for(lambda: service.call({"op": "get", "id": ids[2]})["answer"] is not None, "recommended answer")
            assert service.call({"op": "get", "id": ids[2]})["answer"] == {"type": "suggested", "index": 10, "value": "Option 10"}
            terminal.expect("No decisions")
            terminal.quit()
    print("Zero, two and many suggestions remained usable after restart; invalid recommendations rejected")


if __name__ == "__main__":
    main()
