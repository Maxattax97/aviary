#!/usr/bin/env python3
"""Exercise source evidence and retry-safe feedback in the graphical client."""
import sys
import time
import tkinter as tk
from pathlib import Path
from support import Service
sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "examples"))
import operator_gui


def wait(root, predicate):
    deadline = time.monotonic() + 10
    while time.monotonic() < deadline:
        root.update()
        if predicate():
            return
        time.sleep(.01)
    raise AssertionError("graphical source view did not complete")


def main():
    with Service() as service:
        service.call({"op": "create_channel", "channel": {"name": "team", "members": ["a", "b"]}})
        service.call({"op": "send_message", "message": {"identity": "source-msg", "channel": "team", "sender": "a", "target": {"kind": "participant", "name": "b"}, "body": "Hello"}})
        root = tk.Tk()
        try:
            app = operator_gui.OperatorApp(root, service.address)
            wait(root, lambda: not app.busy)
            app.set_mode("sources")
            wait(root, lambda: not app.busy)
            app.listbox.selection_set(0)
            app.select()
            assert "Messages: 1" in app.detail.get("1.0", "end")
            assert "Last 24 hours: 1" in app.detail.get("1.0", "end")
            assert "Time unknown or in future: 0" in app.detail.get("1.0", "end")
            assert "1 in 24h" in app.listbox.get(0)
            recent = app.items[0].pop("recent_24h")
            unknown = app.items[0].pop("unknown_time")
            app.select()
            assert "Last 24 hours: unavailable" in app.detail.get("1.0", "end")
            assert "Time unknown or in future: unavailable" in app.detail.get("1.0", "end")
            app.items[0].update(recent_24h=recent, unknown_time=unknown)
            app.select()
            assert app.mark_button.winfo_ismapped(), "feedback controls must be visible"
            app.feedback_note.insert(0, "Repeated requests")
            original_client = operator_gui.Client
            class LostReceipt:
                dropped = False
                def __init__(self, address):
                    self.inner = original_client(address)
                def call(self, operation):
                    result = self.inner.call(operation)
                    if operation["op"] == "set_source_feedback" and not LostReceipt.dropped:
                        LostReceipt.dropped = True
                        raise RuntimeError("discarded receipt")
                    return result
                def close(self):
                    self.inner.close()
            operator_gui.Client = LostReceipt
            app.mark_button.invoke()
            wait(root, lambda: not app.busy)
            assert app.feedback_retry is not None and "unknown" in app.status.get()
            app.retry_feedback_button.invoke()
            wait(root, lambda: not app.busy)
            assert app.feedback_retry is None and "recorded" in app.status.get()
            app.refresh()
            wait(root, lambda: not app.busy)
            app.listbox.selection_set(0)
            app.select()
            detail = app.detail.get("1.0", "end")
            assert "unhelpful" in detail and "Repeated requests" in detail
            app.clear_button.invoke()
            wait(root, lambda: not app.busy)
            assert not service.call({"op": "source_attention_page"})["sources"][0]["feedback"]["unhelpful"]
            operator_gui.Client = original_client
        finally:
            root.destroy()
    print("Graphical source counts, feedback and lost-receipt retry passed")


if __name__ == "__main__":
    main()
