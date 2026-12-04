#!/usr/bin/env python3
"""Inspect grouped requesters and retain independent decision answers."""
from support import Service, Terminal
from terminal_reconnect import restart, stop


def main():
    with Service() as service:
        def submit(identity, agent, question, importance=0):
            return service.call({"op": "submit", "request": {"identity": identity, "agent": agent,
                                "question": question, "options": ["yes", "no"],
                                "importance": importance}})["id"]

        first = submit("group-ui-a", "agent-a", "Deploy grouped?", 3)
        second = submit("group-ui-b", "agent-b", "Deploy grouped?")
        other = submit("group-ui-c", "agent-c", "Restart separately?")
        with Terminal(service) as terminal:
            terminal.expect("2 pending")
            terminal.expect(f"Answer applies to #{first} only")
            terminal.send("G")
            terminal.expect("Decision group")
            terminal.expect("agent-a · pending")
            terminal.expect("agent-b · pending")
            service.call({"op": "answer", "id": second, "index": 1})
            terminal.expect("agent-b · answered")
            stop(service)
            terminal.expect("Unavailable: connection disconnected")
            restart(service)
            terminal.expect("agent-b · answered")
            terminal.send("j")
            terminal.expect("Answer: no")
            terminal.send("\r")
            terminal.expect("History | decisions")
            terminal.send("q")
            terminal.expect("Decision group")
            terminal.send("q")
            terminal.expect("Deploy grouped?")
            terminal.expect("1 pending of 2")
            terminal.send("\r")
            terminal.expect("Action accepted")
            assert service.call({"op": "get", "id": first})["answer"]["value"] == "yes"
            assert service.call({"op": "get", "id": second})["answer"]["value"] == "no"
            assert service.call({"op": "get", "id": other})["answer"] is None
            terminal.expect("Restart separately?")
            terminal.quit()
    with Service() as service:
        for index in range(9):
            service.call({"op": "submit", "request": {"identity": f"large-ui-{index}",
                          "agent": f"agent-{index}", "question": "Large group",
                          "options": [], "context": "x" * 120_000}})
        with Terminal(service) as terminal:
            terminal.expect("9 pending")
            terminal.send("G")
            terminal.expect("agent-0 · pending")
            terminal.expect("More requesters available")
            terminal.send("n")
            terminal.expect("agent-8 · pending")
            terminal.send("b")
            terminal.expect("agent-0 · pending")
            terminal.send("q")
            terminal.expect("Large group")
            terminal.quit()
    with Service() as service:
        first = service.call({"op": "submit", "request": {"identity": "draft-first", "agent": "a",
                             "question": "Concurrent group", "options": []}})["id"]
        with Terminal(service) as terminal:
            terminal.expect("Concurrent group")
            terminal.send("\rdraft")
            terminal.expect("draft")
            second = service.call({"op": "submit", "request": {"identity": "draft-second", "agent": "b",
                                  "question": "Concurrent group", "options": [], "importance": 5}})["id"]
            terminal.expect("draft retained")
            terminal.send("\r")
            terminal.expect("Action accepted")
            assert service.call({"op": "get", "id": first})["answer"]["value"] == "draft"
            assert service.call({"op": "get", "id": second})["answer"] is None
            terminal.expect("Concurrent group")
            terminal.quit()
    print("Grouped terminal inspection and independent decision answers passed")


if __name__ == "__main__":
    main()
