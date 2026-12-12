#!/usr/bin/env python3
"""Verify project context follows a decision through updates and restart."""
from support import Service, Terminal
from terminal_reconnect import restart, stop


def main():
    with Service() as service:
        service.call({"op": "create_project", "id": "release", "description": "First project description", "status": "in_progress", "priority": 4})
        linked = service.call({"op": "submit", "request": {"identity": "linked-context", "agent": "a", "question": "Linked question", "options": [], "importance": 1}})["id"]
        unlinked = service.call({"op": "submit", "request": {"identity": "unlinked-context", "agent": "b", "question": "Unlinked question", "options": [], "importance": 0}})["id"]
        service.call({"op": "associate_decision", "id": linked, "project_id": "release"})
        service.call({"op": "set_resurfacing_policy", "interval_seconds": 1, "max_importance": 5})
        resurfacing = lambda: service.call({"op": "grouped_resurfacing_page"})["requests"]
        service.wait_for(lambda: any(item["id"] == linked for item in resurfacing()), "linked decision to resurface")
        assert next(item for item in resurfacing() if item["id"] == linked)["project_description"] == "First project description"
        with Terminal(service) as terminal:
            terminal.expect("Linked question")
            terminal.expect("Project: release")
            terminal.expect("Project description: First project description")
            service.call({"op": "update_project", "id": "release", "description": "Updated description", "status": "blocked", "priority": 3})
            terminal.expect("Project description: Updated description")
            service.call({"op": "set_importance", "id": linked, "importance": 5})
            service.call({"op": "update_project", "id": "release", "description": "Override retained", "status": "blocked", "priority": 2})
            terminal.expect("Project description: Override retained")
            page = service.call({"op": "grouped_decision_queue"})["requests"]
            assert next(item for item in page if item["id"] == linked)["importance"] == 5
            terminal.quit()
        stop(service)
        restart(service)
        page = service.call({"op": "grouped_decision_queue"})["requests"]
        assert next(item for item in page if item["id"] == linked)["project_description"] == "Override retained"
        assert next(item for item in page if item["id"] == unlinked)["project_description"] is None
        service.call({"op": "update_project", "id": "release", "description": "x" * 300, "status": "blocked", "priority": 2})
        page = service.call({"op": "grouped_decision_queue"})["requests"]
        assert next(item for item in page if item["id"] == linked)["project_description"] == "x" * 256 + "…"
        service.call({"op": "associate_decision", "id": linked, "project_id": None})
        page = service.call({"op": "grouped_decision_queue"})["requests"]
        assert next(item for item in page if item["id"] == linked)["project_id"] is None
        service.call({"op": "answer_custom", "id": unlinked, "value": "done"})
        assert service.call({"op": "get", "id": unlinked})["answer"]["value"] == "done"
    print("Decision project context, update, override, restart and disassociation passed")


if __name__ == "__main__":
    main()
