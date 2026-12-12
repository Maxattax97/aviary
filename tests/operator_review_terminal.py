#!/usr/bin/env python3
"""Review durable inspection states without badges in the ordinary queues."""
from support import Service, Terminal
from terminal_reconnect import restart, stop


def main():
    with Service() as service:
        first = service.call({"op": "submit", "request": {"identity": "review-first", "agent": "a", "question": "First review decision", "options": []}})["id"]
        second = service.call({"op": "submit", "request": {"identity": "review-second", "agent": "b", "question": "Second review decision", "options": []}})["id"]
        notice = service.call({"op": "submit_notice", "notice": {"identity": "review-notice", "agent": "c", "work": "Review notice", "result": "done"}})["id"]
        service.call({"op": "create_channel", "channel": {"name": "review-team", "members": ["a", "b", "operator"]}})
        visible = service.call({"op": "send_message", "message": {"identity": "review-message", "channel": "review-team", "sender": "a", "target": {"kind": "participant", "name": "operator"}, "body": "Review message"}})["id"]
        hidden = service.call({"op": "send_message", "message": {"identity": "review-private", "channel": "review-team", "sender": "a", "target": {"kind": "participant", "name": "b"}, "body": "Not operator inbox"}})["id"]
        state = service.call({"op": "operator_seen_state", "kind": "decision", "id": first})
        service.call({"op": "mark_operator_seen", "kind": "decision", "id": first, "revision": state["revision"]})
        service.call({"op": "set_importance", "id": first, "importance": 3})
        items = service.call({"op": "operator_review_page"})["items"]
        assert [(item["kind"], item["id"], item["state"]) for item in items] == [("decision", first, "changed"), ("decision", second, "unseen"), ("message", visible, "unseen"), ("notice", notice, "unseen")]
        assert all(item["id"] != hidden or item["kind"] != "message" for item in items)
        with Terminal(service) as terminal:
            terminal.expect("First review decision")
            terminal.send("!")
            terminal.expect("Inspection states:")
            terminal.expect("changed · Decision a: First review decision")
            terminal.expect("unseen · Decision b: Second review decision")
            assert service.call({"op": "operator_seen_state", "kind": "decision", "id": first})["state"] == "changed"
            terminal.send("\r")
            terminal.expect("History | decisions")
            terminal.send("V")
            terminal.expect("History | record")
            terminal.expect("First review decision")
            terminal.send("S")
            service.wait_for(lambda: service.call({"op": "operator_seen_state", "kind": "decision", "id": first})["state"] == "seen", "reviewed decision marked")
            terminal.send("q")
            terminal.expect("Inspection states:")
            terminal.expect("seen · Decision a: First review decision")
            terminal.send("\x1b")
            terminal.expect("First review decision")
            terminal.quit()
        stop(service)
        restart(service)
        items = service.call({"op": "operator_review_page"})["items"]
        assert items[0]["state"] == "seen" and items[1]["state"] == "unseen"
        for i in range(26):
            service.call({"op": "submit", "request": {"identity": f"review-page-{i}", "agent": "a", "question": f"Review page {i}", "options": []}})
        page = service.call({"op": "operator_review_page"})
        assert len(page["items"]) == 25 and page["next_after"] is not None
        next_page = service.call({"op": "operator_review_page", "after": page["next_after"]})
        assert next_page["items"] and next_page["items"][0]["id"] != page["items"][-1]["id"]
    print("Inspection review states, explicit marking, restart and pagination passed")


if __name__ == "__main__":
    main()
