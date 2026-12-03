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
            terminal.expect("Plain question?")
            assert service.call({"op": "get", "id": second})["answer"] is None
            assert not marker.exists()
            terminal.quit()
    print("Optional action detail inspection and correlated answer passed")


if __name__ == "__main__":
    main()
