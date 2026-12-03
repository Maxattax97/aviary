#!/usr/bin/env python3
"""Exercise default selection without automatic submission."""
from support import Service, Terminal


def main():
    with Service() as service:
        first = service.call({"op": "submit", "request": {"identity": "default-suggested", "agent": "a", "question": "Choose first", "options": ["Proceed", "Wait"]}})["id"]
        with Terminal(service) as terminal:
            terminal.expect("Choose first")
            terminal.expect("> 1. Proceed")
            assert service.call({"op": "get", "id": first})["answer"] is None
            terminal.send("\r")
            service.wait_for(lambda: service.call({"op": "get", "id": first})["answer"] == {"type": "suggested", "index": 0, "value": "Proceed"}, "first answer")
            terminal.expect("No decisions")
            terminal.quit()
        second = service.call({"op": "submit", "request": {"identity": "default-custom", "agent": "a", "question": "Choose custom", "options": []}})["id"]
        with Terminal(service) as terminal:
            terminal.expect("Choose custom")
            terminal.expect("> 1. Custom answer")
            assert service.call({"op": "get", "id": second})["answer"] is None
            terminal.send("\r")
            terminal.expect("Enter submits")
            assert service.call({"op": "get", "id": second})["answer"] is None
            terminal.send("Exact custom response\r")
            service.wait_for(lambda: service.call({"op": "get", "id": second})["answer"] == {"type": "custom", "value": "Exact custom response"}, "custom answer")
            terminal.expect("No decisions")
            terminal.quit()
    print("Default suggested and custom selections required explicit action")


if __name__ == "__main__":
    main()
