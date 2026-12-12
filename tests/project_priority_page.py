#!/usr/bin/env python3
"""Exercise active-project ordering across bounded pages and in the terminal."""
from support import Service, Terminal


def main():
    with Service() as service:
        for index in range(104):
            service.call({"op": "create_project", "id": f"item-{index:03}",
                          "description": f"Project {index:03}",
                          "status": "blocked" if index % 2 else "in_progress",
                          "priority": 4 if index < 102 else 1})
        service.call({"op": "create_project", "id": "finished", "description": "Done",
                      "status": "completed", "priority": 5})
        offset = 0
        items = []
        pages = 0
        while offset is not None:
            page = service.call({"op": "active_projects_page", "offset": offset})
            items.extend(page["projects"])
            pages += 1
            offset = page["next_offset"]
        assert pages >= 2
        assert [p["id"] for p in items] == [f"item-{i:03}" for i in range(104)]
        assert all(p["status"] != "completed" for p in items)
        with Terminal(service) as terminal:
            terminal.expect("No decisions")
            terminal.send("v")
            terminal.expect("Pending decisions")
            terminal.send("p")
            terminal.expect("item-000 — in progress · unknown · priority 4")
            terminal.expect("Project 000")
            terminal.send("j" * 102)
            terminal.expect("item-102 — in progress · unknown · priority 1", timeout=20)
            terminal.expect("Project 102")
            terminal.send("q")
            terminal.expect("No decisions")
            terminal.quit()
    print("Active project priority, stable ties, bounded pages and terminal traversal passed")


if __name__ == "__main__":
    main()
