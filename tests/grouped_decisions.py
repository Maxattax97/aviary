#!/usr/bin/env python3
"""Exercise conservative grouping without merging decision records."""
import json
import subprocess

from support import BINARY, Service
from terminal_reconnect import restart, stop


def main():
    with Service() as service:
        def submit(identity, agent, question="Deploy?", importance=0, context="same"):
            request = {"identity": identity, "agent": agent, "question": question,
                       "options": ["yes", "no"], "context": context, "importance": importance}
            return service.call({"op": "submit", "request": request})["id"]

        first = submit("group-first", "agent-a", importance=0)
        second = submit("group-second", "agent-b", importance=3)
        unrelated = submit("group-unrelated", "agent-c", question="Restart?", importance=2)
        other_context = submit("group-context", "agent-d", context="different")
        def queue():
            return service.call({"op": "grouped_decision_queue", "offset": 0})["requests"]
        def members(root):
            return service.call({"op": "decision_group_page", "id": root, "offset": 0})["members"]

        items = queue()
        assert [item["id"] for item in items] == [second, unrelated, other_context]
        assert items[0]["pending_count"] == 2 and items[0]["total_count"] == 2
        assert [(item["id"], item["request"]["agent"], item["answer"]) for item in members(first)] == [
            (first, "agent-a", None), (second, "agent-b", None)]
        assert len(service.call({"op": "decision_queue"})["requests"]) == 4
        service.call({"op": "answer", "id": second, "index": 0})
        items = queue()
        assert [item["id"] for item in items] == [unrelated, first, other_context]
        assert items[1]["pending_count"] == 1 and items[1]["total_count"] == 2
        assert members(first)[1]["answer"]["value"] == "yes"
        assert service.call({"op": "get", "id": first})["answer"] is None
        assert service.run({"op": "decision_group_page", "id": 999999}).returncode != 0
        stop(service)
        restart(service)
        assert [item["id"] for item in members(second)] == [first, second]
        assert members(second)[1]["answer"]["value"] == "yes"
        assert [item["id"] for item in queue()] == [unrelated, first, other_context]
    with Service() as service:
        context = "x" * 350_000
        ids = []
        for number in range(3):
            operation = {"op": "submit", "request": {"identity": f"large-{number}",
                         "agent": f"agent-{number}", "question": "Large?", "options": [],
                         "context": context}}
            result = subprocess.run([str(BINARY), "call", service.address, "-"], input=json.dumps(operation),
                                    text=True, capture_output=True, timeout=15, check=True)
            ids.append(json.loads(result.stdout)["id"])
        first_page = service.call({"op": "decision_group_page", "id": ids[0], "offset": 0})
        assert [item["id"] for item in first_page["members"]] == ids[:2]
        assert first_page["next_offset"] == 2
        second_page = service.call({"op": "decision_group_page", "id": ids[0], "offset": 2})
        assert [item["id"] for item in second_page["members"]] == ids[2:]
        assert second_page["next_offset"] is None
    print("Exact decision groups retain individual requesters, answers and order across restart")


if __name__ == "__main__":
    main()
