#!/usr/bin/env python3
"""Show reply-waiting messages separately from reported communication failures."""
import sys
import time
import tkinter as tk
from pathlib import Path
from support import Service
from terminal_reconnect import stop, restart

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "examples"))
from operator_gui import OperatorApp


def wait(root, predicate):
    deadline = time.monotonic() + 10
    while time.monotonic() < deadline:
        root.update()
        if predicate():
            return
        time.sleep(.01)
    raise AssertionError("graphical view did not load")


def main():
    with Service() as service:
        service.call({"op": "create_channel", "channel": {"name": "team", "members": ["a", "b"]}})
        def request(identity, expects_reply=True):
            return {"op": "send_message", "message": {"identity": identity, "channel": "team", "sender": "a", "target": {"kind": "participant", "name": "b"}, "body": "Please inspect", "context": "work-42", "expects_reply": expects_reply}}
        pending = service.call(request("pending"))["id"]
        completed = service.call(request("answered"))["id"]
        service.call(request("no-reply", False))
        service.call({"op": "reply_message", "reply": {"identity": "response", "request_id": completed, "sender": "b", "body": "Done"}})
        failure = service.call({"op": "report_delivery_rejection", "report": {"identity": "failure-report", "sender": "a", "recipient": "b", "submission_identity": "failed-work-43", "context": "work-43", "reason": "Channel does not exist"}})["id"]
        page = service.call({"op": "unanswered_messages_page"})
        assert [item["id"] for item in page["messages"]] == [pending]
        assert page["messages"][0]["state"] == "awaiting_response"
        with_gui(service, pending, failure)
        stop(service)
        restart(service)
        assert service.call({"op": "unanswered_messages_page"})["messages"][0]["id"] == pending
        service.call({"op": "reply_message", "reply": {"identity": "pending-answer", "request_id": pending, "sender": "b", "body": "Done"}})
        assert service.call({"op": "unanswered_messages_page"})["messages"] == []
    with Service() as service:
        service.call({"op": "create_channel", "channel": {"name": "team", "members": ["a", "b"]}})
        for i in range(101):
            service.call({"op": "send_message", "message": {"identity": f"page-{i}", "channel": "team", "sender": "a", "target": {"kind": "participant", "name": "b"}, "body": str(i), "expects_reply": True}})
        first = service.call({"op": "unanswered_messages_page"})
        assert len(first["messages"]) == 100 and first["next_offset"] == 100
        last = service.call({"op": "unanswered_messages_page", "offset": first["next_offset"]})
        assert len(last["messages"]) == 1 and last["next_offset"] is None
    print("Reply-waiting and reported failure visibility, resolution and restart passed")


def with_gui(service, pending, failure):
    root = tk.Tk()
    try:
        app = OperatorApp(root, service.address)
        wait(root, lambda: not app.busy)
        app.set_mode("waiting")
        wait(root, lambda: not app.busy)
        assert app.items[0]["id"] == pending
        app.listbox.selection_set(0)
        app.select()
        detail = app.detail.get("1.0", "end")
        assert "work-42" in detail and "delivery status unknown" in detail
        app.set_mode("failures")
        wait(root, lambda: not app.busy)
        assert app.items[0]["id"] == failure
        app.listbox.selection_set(0)
        app.select()
        detail = app.detail.get("1.0", "end")
        assert "Reported delivery rejection" in detail and "Channel does not exist" in detail
    finally:
        root.destroy()


if __name__ == "__main__":
    main()
