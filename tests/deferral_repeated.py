#!/usr/bin/env python3
"""Exercise SYS-005 repeated deferral, retry and restart through the service."""

from support import Service
from terminal_reconnect import restart, stop


def main() -> None:
    with Service() as service:
        def submit(identity: str) -> int:
            return service.call({"op": "submit", "request": {
                "identity": identity, "agent": "requester", "question": "Proceed?",
                "options": [], "importance": 3,
            }})["id"]

        def queue() -> list[int]:
            return [item["id"] for item in service.call({"op": "decision_queue"})["requests"]]

        first, second = submit("first"), submit("second")
        once = {"op": "defer_decision", "id": first, "identity": "defer-once"}
        twice = {"op": "defer_decision", "id": first, "identity": "defer-twice"}
        receipt1 = service.call(once)
        assert queue() == [second, first]
        third = submit("third")
        assert queue() == [second, first, third]
        receipt2 = service.call(twice)
        assert receipt1["event_id"] != receipt2["event_id"]
        assert queue() == [second, third, first]
        assert service.call(once) == receipt1
        assert service.call(twice) == receipt2
        assert queue() == [second, third, first]
        assert service.call({"op": "get", "id": first})["answer"] is None
        events = service.call({"op": "decision_events", "agent": "requester"})["events"]
        assert events == [
            {"id": receipt1["event_id"], "request_id": first, "kind": "deferred"},
            {"id": receipt2["event_id"], "request_id": first, "kind": "deferred"},
        ]
        stop(service)
        restart(service)
        assert queue() == [second, third, first]
        assert service.call(once) == receipt1
        assert service.call(twice) == receipt2
        assert service.call({"op": "get", "id": first})["answer"] is None
        assert service.call({"op": "decision_events", "agent": "requester"})["events"] == events
    print("Repeated deferral, stable retries and service restart passed")


if __name__ == "__main__":
    main()
