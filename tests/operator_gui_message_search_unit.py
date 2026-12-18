#!/usr/bin/env python3
"""Exercise graphical message lookup logic without a display or network."""
import sys
import unittest
from pathlib import Path
from unittest.mock import Mock

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "examples"))
from operator_gui import OperatorApp


class MessageSearch(unittest.TestCase):
    def app(self):
        app = OperatorApp.__new__(OperatorApp)
        app.mode = "messages"
        app.busy = False
        app.unknown_id = None
        app.feedback_retry = None
        app.message_query = "needle"
        app.search_query = Mock()
        app.search_query.get.return_value = "needle"
        app.listbox = Mock()
        app.listbox.curselection.return_value = (0,)
        app.options = Mock()
        app.status = Mock()
        app.show_detail = Mock()
        app.update_controls = Mock()
        return app

    def test_search_paging_and_full_message_lookup(self):
        app = self.app()
        def submit(operation, callback):
            if operation["op"] == "search_messages":
                self.assertEqual(operation["after"], 0)
                callback({"messages": [{"id": 7, "sender": "agent", "body": "needle", "context": ""}], "next_after": 7})
            else:
                self.assertEqual(operation, {"op": "history_page", "kind": "message", "id": 7, "section": "messages", "root_first": True})
                callback({"messages": [{"id": 7, "message": {"sender": "agent", "target": {"kind": "participant", "name": "operator"}, "channel": "all", "body": "needle full text", "context": "work", "activity": "issue"}, "source": {"kind": "decision", "id": 3}}]})
        app.submit = submit
        app.load_page(0)
        self.assertEqual(app.next_offset, 7)
        app.select()
        rendered = app.show_detail.call_args.args[0]
        self.assertIn("needle full text", rendered)
        self.assertIn("decision", rendered)
        self.assertIn("does not mark it handled", app.status.set.call_args.args[0])

    def test_wrong_root_is_not_displayed(self):
        app = self.app()
        app.items = [{"id": 7}]
        app.submit = lambda _op, callback: callback({"messages": [{"id": 8}]})
        app.select()
        self.assertEqual(app.show_detail.call_args.args[0], "")
        self.assertIn("not returned", app.status.set.call_args.args[0])


if __name__ == "__main__":
    unittest.main()
