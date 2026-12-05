#!/usr/bin/env python3
"""Verify grouped due decisions keep per-request acknowledgment semantics."""
from support import Service, Terminal


def main():
    with Service() as service:
        service.call({"op": "set_resurfacing_policy", "interval_seconds": 4, "max_importance": 0})
        ids = []
        for agent in ("agent-a", "agent-b"):
            ids.append(service.call({"op": "submit", "request": {"identity": f"due-{agent}",
                                    "agent": agent, "question": "Review together?", "options": []}})["id"])
        with Terminal(service) as terminal:
            terminal.expect("2 pending")
            terminal.send("r")
            terminal.expect("2 due/2 pending", timeout=12)
            terminal.send("G")
            terminal.expect("agent-a · pending")
            terminal.expect("agent-b · pending")
            terminal.send("jS")
            service.wait_for(lambda: service.call({"op": "operator_seen_state", "kind": "decision", "id": ids[1]})["state"] == "seen", "second original seen")
            assert service.call({"op": "operator_seen_state", "kind": "decision", "id": ids[0]})["state"] == "unseen"
            terminal.expect("[seen]")
            terminal.send("q")
            terminal.expect("2 due/2 pending")
            terminal.send("a")
            terminal.expect("1 due/2 pending")
            terminal.send("a")
            terminal.expect("No due decisions")
            for identifier in ids:
                assert service.call({"op": "get", "id": identifier})["answer"] is None
            terminal.expect("2 due/2 pending", timeout=12)
            terminal.send("r")
            terminal.expect("2 pending")
            terminal.quit()
    print("Grouped resurfacing preserved per-request acknowledgments and repeated timing")


if __name__ == "__main__":
    main()
