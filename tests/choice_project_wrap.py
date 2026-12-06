#!/usr/bin/env python3
"""Exercise choice and project boundary wrapping through a local PTY."""
from support import Service, Terminal


def main():
    with Service() as service:
        for ident, description in [("alpha", "First project"), ("zeta", "Last project")]:
            service.call({"op": "create_project", "id": ident, "description": description, "status": "in_progress", "priority": 0})
        with Terminal(service) as terminal:
            terminal.expect("No decisions")
            terminal.send("v")
            terminal.expect("Pending decisions: 0")
            terminal.send("p")
            terminal.expect("First project")
            terminal.send("k")
            terminal.expect("Last project")
            terminal.send("j")
            terminal.expect("First project")
            terminal.send("q")
            terminal.expect("No decisions")
            decision = service.call({"op": "submit", "request": {"identity": "wrap-choice", "agent": "a", "question": "Wrap choice", "options": ["First", "Second"], "recommendation": 1, "reason": "Recommended"}})["id"]
            terminal.expect("> 1. [recommended] Second")
            terminal.send("k")
            terminal.expect("> 3. Custom answer")
            assert service.call({"op": "get", "id": decision})["answer"] is None
            terminal.send("j")
            terminal.expect("> 1. [recommended] Second")
            assert service.call({"op": "get", "id": decision})["answer"] is None
            terminal.send("\r")
            service.wait_for(lambda: service.call({"op": "get", "id": decision})["answer"] is not None, "explicit choice")
            terminal.quit()
    print("Choice and project boundary wrapping preserved previews and explicit confirmation")


if __name__ == "__main__":
    main()
