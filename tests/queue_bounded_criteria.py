#!/usr/bin/env python3
"""Verify mixed-priority queue pages and an answered-item stale swap."""
from support import Service


def main():
    with Service() as service:
        priorities = [1, 4, 2, 5, 4, 0, 3, 4, 1]
        entries = []
        for number, priority in enumerate(priorities):
            result = service.call({"op": "submit", "request": {
                "identity": f"bounded-{number}", "agent": "queue-agent",
                "question": f"Question {number}", "context": "x" * 120_000,
                "options": [], "importance": priority,
            }})
            entries.append((result["id"], priority))
        expected = sorted(entries, key=lambda item: (-item[1], item[0]))
        actual = []
        offset = 0
        pages = 0
        while True:
            page = service.call({"op": "decision_queue", "offset": offset})
            actual.extend(page["requests"])
            pages += 1
            next_offset = page["next_offset"]
            if next_offset is None:
                break
            assert next_offset > offset
            offset = next_offset
        assert pages > 1
        assert [(item["id"], item["importance"]) for item in actual] == expected
        tied = [item for item in actual if item["importance"] == 4]
        first, other = tied[0], tied[-1]
        service.call({"op": "answer_custom", "id": first["id"], "value": "done"})
        stale = {"op": "swap_decisions", "first": first["id"], "second": other["id"],
                 "first_version": first["version"], "second_version": other["version"],
                 "identity": "answered-item-swap"}
        assert service.run(stale).returncode != 0
        after = []
        offset = 0
        while True:
            page = service.call({"op": "decision_queue", "offset": offset})
            after.extend(page["requests"])
            if page["next_offset"] is None:
                break
            offset = page["next_offset"]
        assert [(item["id"], item["importance"], item["position"], item["version"]) for item in after] == [
            (item["id"], item["importance"], item["position"], item["version"])
            for item in actual if item["id"] != first["id"]
        ]
        service.call({"op": "set_importance", "id": other["id"], "importance": 2})
        current = []
        offset = 0
        while True:
            page = service.call({"op": "decision_queue", "offset": offset})
            current.extend(page["requests"])
            if page["next_offset"] is None:
                break
            offset = page["next_offset"]
        by_id = {item["id"]: item for item in current}
        remaining = tied[1]["id"]
        unequal = {"op": "swap_decisions", "first": remaining, "second": other["id"],
                   "first_version": by_id[remaining]["version"], "second_version": by_id[other["id"]]["version"],
                   "identity": "unequal-importance-swap"}
        assert service.run(unequal).returncode != 0
        final = []
        offset = 0
        while True:
            page = service.call({"op": "decision_queue", "offset": offset})
            final.extend(page["requests"])
            if page["next_offset"] is None:
                break
            offset = page["next_offset"]
        assert [(item["id"], item["position"], item["version"]) for item in final] == [
            (item["id"], item["position"], item["version"]) for item in current
        ]
    print("Mixed-priority bounded queue and answered-item stale swap passed")


if __name__ == "__main__":
    main()
