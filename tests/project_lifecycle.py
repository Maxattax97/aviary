#!/usr/bin/env python3
"""Exercise documented project management and decision association."""

from support import Service
from terminal_reconnect import restart, stop


def main():
    with Service() as service:
        project = {"id": "release", "description": "Original", "status": "in_progress", "priority": 0}
        service.call({"op": "create_project", **project})
        decision = service.call({"op": "submit", "request": {
            "identity": "project-lifecycle", "agent": "worker", "question": "Decide",
            "options": [], "activity": "independent-activity",
        }})["id"]
        service.call({"op": "associate_decision", "id": decision, "project_id": "release"})

        def check_link(expected, count):
            queue = service.call({"op": "decision_queue"})["requests"]
            item = next(entry for entry in queue if entry["id"] == decision)
            assert item["project_id"] == expected
            assert item["request"]["activity"] == "independent-activity"
            listed = service.call({"op": "list_projects"})["projects"]
            row = next(entry for entry in listed if entry["id"] == "release")
            assert row["decision_count"] == count
            return row

        check_link("release", 1)
        updated = dict(project, description="Revised", status="blocked", priority=5)
        service.call({"op": "update_project", **updated})
        row = check_link("release", 1)
        for field in ("description", "status", "priority"):
            assert row[field] == updated[field]
        stop(service)
        restart(service)
        row = check_link("release", 1)
        for field in ("description", "status", "priority"):
            assert row[field] == updated[field]

        service.call({"op": "associate_decision", "id": decision, "project_id": None})
        check_link(None, 0)
        stop(service)
        restart(service)
        check_link(None, 0)

        service.call({"op": "update_project", **dict(updated, status="completed")})
        assert check_link(None, 0)["status"] == "completed"
    print("Project fields and association survive restart; unlink preserves activity")


if __name__ == "__main__":
    main()
