#!/usr/bin/env python3
"""Exercise the partial resurfacing service contract across a restart."""
from support import Service
from terminal_reconnect import restart, stop


def main():
    with Service() as service:
        request = {"identity": "resurface", "agent": "a", "question": "Proceed?", "options": []}
        identifier = service.call({"op": "submit", "request": request})["id"]
        assert service.call({"op": "resurfacing_policy"})["interval_seconds"] is None
        service.call({"op": "set_resurfacing_policy", "interval_seconds": 1, "max_importance": 0})
        page = lambda: service.call({"op": "resurfacing_page", "offset": 0})["requests"]
        service.wait_for(lambda: len(page()) == 1, "decision to resurface")
        assert page()[0]["id"] == identifier
        action = {"op": "acknowledge_resurfacing", "id": identifier, "identity": "resurface-ack"}
        service.call(action)
        service.call(action)
        assert page() == []
        stop(service)
        restart(service)
        assert service.call({"op": "resurfacing_policy"})["interval_seconds"] == 1
        service.wait_for(lambda: len(page()) == 1, "decision to resurface after restart")
        assert page()[0]["id"] == identifier
        assert service.call({"op": "get", "id": identifier})["answer"] is None
    print("Resurfacing policy and retry-safe acknowledgment survived restart")


if __name__ == "__main__":
    main()
