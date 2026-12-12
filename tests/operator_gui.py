#!/usr/bin/env python3
"""Exercise the graphical reference client against an isolated local service."""
import sys
import time
import tkinter as tk
from pathlib import Path
from support import Service

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "examples"))
from operator_gui import OperatorApp


def wait(root, predicate):
    deadline = time.monotonic() + 10
    while time.monotonic() < deadline:
        root.update()
        if predicate():
            return
        time.sleep(0.01)
    raise AssertionError("timed out waiting for graphical client")


def main():
    with Service() as service:
        request_id = service.call({"op": "submit", "request": {"identity": "gui-request", "agent": "a", "question": "Proceed?", "context": "Review complete", "options": ["Wait", "Proceed"]}})["id"]
        root = tk.Tk()
        try:
            app = OperatorApp(root, service.address)
            wait(root, lambda: not app.busy and len(app.items) == 1)
            app.listbox.selection_set(0)
            root.update()
            app.select()
            assert "Review complete" in app.detail.get("1.0", "end")
            app.answer()
            assert service.call({"op": "get", "id": request_id})["answer"] is None
            app.options.selection_set(1)
            app.answer_button.invoke()
            wait(root, lambda: not app.busy)
            assert "accepted" in app.status.get()
            assert service.call({"op": "get", "id": request_id})["answer"]["value"] == "Proceed"
            app.refresh()
            wait(root, lambda: not app.busy)
            assert not app.items
            second = service.call({"op": "submit", "request": {"identity": "gui-custom", "agent": "a", "question": "Next?", "options": []}})["id"]
            app.refresh()
            wait(root, lambda: not app.busy and len(app.items) == 1)
            app.listbox.selection_set(0)
            app.select()
            app.custom.insert(0, "Investigate")
            app.custom_button.invoke()
            wait(root, lambda: not app.busy)
            assert service.call({"op": "get", "id": second})["answer"]["value"] == "Investigate"
        finally:
            root.destroy()
    print("Graphical reference: list, context, explicit answer and refresh passed")


if __name__ == "__main__":
    main()
