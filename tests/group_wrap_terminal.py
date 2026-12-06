#!/usr/bin/env python3
"""Exercise group requester boundary wrapping across real service pages."""
from support import Service, Terminal


def main():
    with Service() as service:
        ids = []
        for i in range(12):
            result = service.call({"op": "submit", "request": {"identity": f"group-wrap-{i}", "agent": f"agent{i:02}", "question": "Shared question", "options": [], "context": "x" * 120_000}})
            ids.append(result["id"])
        page = service.call({"op": "decision_group_page", "id": ids[0], "offset": 0})
        assert page["next_offset"] is not None, "fixture must cross a group page"
        with Terminal(service) as terminal:
            terminal.expect("Shared question")
            terminal.send("G")
            terminal.expect(f"> [unseen] #{ids[0]} agent00")
            terminal.send("k")
            terminal.expect(f"> [unseen] #{ids[-1]} agent11", timeout=15)
            terminal.send("j")
            terminal.expect(f"> [unseen] #{ids[0]} agent00", timeout=15)
            for ident in ids:
                assert service.call({"op": "get", "id": ident})["answer"] is None
            terminal.send("q")
            terminal.expect("Shared question")
            terminal.quit()
    print("Grouped requester wrapping crossed service pages without answering")


if __name__ == "__main__":
    main()
