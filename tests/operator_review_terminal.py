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
            terminal.send("u")
            terminal.expect("Inspection states (unseen/changed)")
            filtered = terminal.expect("unseen · Decision b: Second review decision")
            assert b"First review decision" not in filtered
            terminal.send("u")
            terminal.expect("seen · Decision a: First review decision")
            terminal.send("\x1b")
            terminal.expect("First review decision")
            terminal.quit()
        stop(service)
        restart(service)
        items = service.call({"op": "operator_review_page"})["items"]
        assert items[0]["state"] == "seen" and items[1]["state"] == "unseen"
        for i in range(26):
            page_id = service.call({"op": "submit", "request": {"identity": f"review-page-{i}", "agent": "a", "question": f"Review page {i}", "options": []}})["id"]
            version = service.call({"op": "operator_seen_state", "kind": "decision", "id": page_id})["revision"]
            service.call({"op": "mark_operator_seen", "kind": "decision", "id": page_id, "revision": version})
        page = service.call({"op": "operator_review_page"})
        assert len(page["items"]) == 25 and page["next_after"] is not None
        next_page = service.call({"op": "operator_review_page", "after": page["next_after"]})
        assert next_page["items"] and next_page["items"][0]["id"] != page["items"][-1]["id"]
        pending = service.call({"op": "operator_review_page", "attention_only": True})
        assert pending["attention_filter_applied"] is True
        assert [(item["kind"], item["id"]) for item in pending["items"]] == [("decision", second), ("message", visible), ("notice", notice)]
        assert pending["next_after"] is None and all(item["state"] != "seen" for item in pending["items"])
    with Service() as service:
        first = service.call({"op": "submit", "request": {"identity": "filtered-first", "agent": "a", "question": "Filtered first", "options": []}})["id"]
        service.call({"op": "submit", "request": {"identity": "filtered-second", "agent": "b", "question": "Filtered second", "options": []}})
        with Terminal(service) as terminal:
            terminal.expect("Filtered first")
            terminal.send("!")
            terminal.expect("unseen · Decision a: Filtered first")
            terminal.send("u")
            terminal.expect("Inspection states (unseen/changed)")
            terminal.expect("unseen · Decision a: Filtered first")
            terminal.send("\r")
            terminal.expect("History | decisions")
            terminal.send("V")
            terminal.expect("Filtered first")
            terminal.send("S")
            service.wait_for(lambda: service.call({"op": "operator_seen_state", "kind": "decision", "id": first})["state"] == "seen", "filtered item marked")
            terminal.send("q")
            terminal.expect("unseen · Decision b: Filtered second")
            terminal.send("\x1b")
            terminal.expect("Filtered first")
            terminal.quit()
    with Service() as service:
        ids = [service.call({"op": "submit", "request": {"identity": f"filtered-page-{i}", "agent": "a", "question": f"Filtered page {i:02}", "options": []}})["id"] for i in range(26)]
        with Terminal(service) as terminal:
            terminal.expect("Filtered page 00")
            terminal.send("!")
            terminal.expect("Inspection states:")
            terminal.expect("unseen · Decision a: Filtered page 00")
            terminal.send("u")
            terminal.expect("Inspection states (unseen/changed)")
            terminal.expect("unseen · Decision a: Filtered page 00")
            terminal.send("n")
            terminal.expect("Filtered page 25")
            terminal.send("\r")
            terminal.expect("History | decisions")
            terminal.send("V")
            terminal.expect("Filtered page 25")
            terminal.send("S")
            service.wait_for(lambda: service.call({"op": "operator_seen_state", "kind": "decision", "id": ids[25]})["state"] == "seen", "last filtered item marked")
            terminal.send("q")
            terminal.expect("Filtered page 00")
            terminal.send("\x1b")
            terminal.expect("Filtered page 00")
            terminal.quit()
    print("Inspection review states, explicit marking, restart and pagination passed")


if __name__ == "__main__":
    main()
