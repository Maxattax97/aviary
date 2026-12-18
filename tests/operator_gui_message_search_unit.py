#!/usr/bin/env python3
"""Exercise graphical message lookup logic without a display or network."""
import queue
import sys
import unittest
from pathlib import Path
from unittest.mock import Mock, patch

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "examples"))
import operator_gui
from operator_gui import OperatorApp


class MessageSearch(unittest.TestCase):
    def app(self):
        app = OperatorApp.__new__(OperatorApp)
        app.mode = "messages"
        app.busy = False
        app.unknown_id = None
        app.feedback_retry = None
        app.reply_retry = None
        app.message_current = None
        app.reply_target = Mock()
        app.reply_text = Mock()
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

    def test_reply_retry_preserves_exact_identity_and_body(self):
        app = self.app()
        app.message_current = {"id": 7, "sender": "agent"}
        app.reply_text.get.return_value = "Original reply"
        calls = []
        app.submit = lambda operation, callback, **kwargs: calls.append((operation.copy(), callback, kwargs))
        app.send_message_reply()
        self.assertEqual(calls[0][0]["reply"]["request_id"], 7)
        self.assertEqual(calls[0][0]["reply"]["body"], "Original reply")
        app.reply_text.get.return_value = "Changed text"
        app.retry_message_reply()
        self.assertEqual(calls[0][0], calls[1][0])
        self.assertTrue(calls[1][2]["replying"])
        calls[1][1]({"id": 9, "request_id": 7})
        self.assertIsNone(app.reply_retry)
        self.assertIsNone(app.message_current)

    def test_invalid_reply_receipt_remains_unconfirmed(self):
        app = self.app()
        app.address = "unused"
        app.events = queue.Queue()
        client = Mock()
        client.call.return_value = {"id": 9, "request_id": 8}
        operation = {"op": "reply_message", "reply": {"identity": "same", "request_id": 7, "sender": "operator", "body": "text"}}
        class InlineThread:
            def __init__(self, target, daemon):
                self.target = target
            def start(self):
                self.target()
        with patch.object(operator_gui, "Client", return_value=client), patch.object(operator_gui.threading, "Thread", InlineThread):
            app.submit(operation, Mock(), replying=True)
        _callback, result, error, _answering, _feedback, replying = app.events.get_nowait()
        self.assertIsNone(result)
        self.assertIn("invalid reply receipt", error)
        self.assertTrue(replying)

    def test_wrong_root_is_not_displayed(self):
        app = self.app()
        app.items = [{"id": 7}]
        app.submit = lambda _op, callback: callback({"messages": [{"id": 8}]})
        app.select()
        self.assertEqual(app.show_detail.call_args.args[0], "")
        self.assertIn("not returned", app.status.set.call_args.args[0])


if __name__ == "__main__":
    unittest.main()
