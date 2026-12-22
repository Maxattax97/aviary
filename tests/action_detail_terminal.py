#!/usr/bin/env python3
"""Exercise optional action details and correlated approval through the TUI."""
from pathlib import Path

from support import Service, Terminal


def main():
    with Service() as service:
        marker = Path(service.directory.name) / "must-not-exist"
        detail = "touch must-not-exist"
        first = service.call({"op": "submit", "request": {"identity": "detail-one", "agent": "a", "question": "Approve action?", "options": ["Approve"], "recommendation": 0, "reason": "Ready", "action_detail": detail}})["id"]
        second = service.call({"op": "submit", "request": {"identity": "detail-two", "agent": "a", "question": "Plain question?", "options": []}})["id"]
        with Terminal(service, cwd=Path(service.directory.name)) as terminal:
            terminal.expect("Approve action?")
            terminal.expect(detail)
            terminal.send("c")
            terminal.expect("Action details (escaped)")
            terminal.expect(detail)
            terminal.send("q")
            terminal.expect("Approve action?")
            terminal.send("\r")
            service.wait_for(lambda: service.call({"op": "get", "id": first})["answer"] is not None, "decision answer")
            # The list already contains the second question before the answer
            # refresh. Wait for its selected detail before checking its fields.
            screen = terminal.expect("Question: Plain question?")
            assert b"Action details (escaped)" not in screen and detail.encode() not in screen
            assert service.call({"op": "get", "id": second})["answer"] is None
            terminal.send("\r")
            terminal.expect("Custom answer:")
            terminal.send("Plain response\r")
            service.wait_for(lambda: service.call({"op": "get", "id": second})["answer"] is not None,
                             "plain decision answer")
            assert service.call({"op": "get", "id": second})["answer"] == {"type": "custom", "value": "Plain response"}
            assert service.call({"op": "get", "id": first})["answer"] is not None
            assert not marker.exists()
            terminal.quit()
    print("Optional action detail inspection and correlated answer passed")


if __name__ == "__main__":
    main()
