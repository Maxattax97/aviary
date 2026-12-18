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
        app.stale_after = 3600
        app.project_freshness = Mock()
        app.busy = False
        app.unknown_id = None
        app.current = None
        app.answer_drafts = {}
        app.feedback_retry = None
        app.reply_retry = None
        app.compose_retry = None
        app.policy_current = None
        app.policy_unknown = False
        app.policy_label = Mock()
        app.claim_retry = None
        app.claim_current = None
        app.claims_work_id = None
        app.claims_work_description = ""
        app.message_current = None
        app.inspected_message_id = None
        app.inspected_message_expects_reply = False
        app.inspected_message_detail = ""
        app.receipts_message_id = None
        app.reply_drafts = {}
        app.decision_reply_operation = None
        app.project_current = None
        app.project_update_unknown = False
        app.project_edit_drafts = {}
        app.project_edit_valid = False
        app.project_create_valid = True
        app.project_create_operation = None
        app.project_edit_id = None
        app.work_current = None
        app.work_independent = False
        app.work_completed = False
        app.attention_work = False
        app.attention_work_state = False
        app.work_state_button = Mock()
        app.attention_work_as_of = None
        app.work_attention_button = Mock()
        app.work_page_loaded = False
        app.work_freshness = Mock()
        app.work_kind_button = Mock()
        app.work_completed_button = Mock()
        app.agent_current = None
        app.agent_page_loaded = False
        app.agent_age = Mock()
        app.show_completed_projects = False
        app.attention_projects = False
        app.blocked_projects = False
        app.project_blocked_button = Mock()
        app.attention_as_of = None
        app.project_attention_button = Mock()
        app.project_page_loaded = True
        app.project_query = ""
        app.project_search_entry = Mock()
        app.list_title = Mock()
        app.custom = Mock()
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

    def project_editor(self):
        app = self.app()
        class Field:
            def __init__(self):
                self.value = ""
            def configure(self, **_kwargs):
                pass
            def get(self, *_args):
                return self.value
            def set(self, value):
                self.value = value
            def delete(self, *_args):
                self.value = ""
            def insert(self, _index, value):
                self.value = value
        app.project_edit_description = Field()
        app.project_edit_status = Field()
        app.project_edit_priority = Field()
        app.project_edit_review = Field()
        app.project_edit_header = Mock()
        app.mode = "projects"
        project = {"id": "alpha", "description": "Original full description", "status": "blocked", "priority": 3}
        app.project_current = project
        app.items = [project]
        app.save_reply_draft = Mock()
        app.save_answer_draft = Mock()
        app.root = Mock()
        return app

    def association_app(self):
        app = self.project_editor()
        field_type = type(app.project_edit_description)
        app.association_target = field_type()
        app.association_review = field_type()
        app.association_header = Mock()
        app.association_valid = False
        app.association_operation = None
        app.mode = "decisions"
        decision = {"id": 7, "project_id": "old-project", "request": {"question": "Complete question?", "options": []}}
        app.current = decision
        app.items = [decision]
        return app

    def test_association_review_preserves_source_and_expected_value(self):
        app = self.association_app()
        app.begin_association()
        app.association_target.set("new-project")
        app.prepare_association()
        operation = app.association_operation
        self.assertEqual(operation, {"op": "associate_decision_if", "id": 7, "expected_project_id": "old-project", "project_id": "new-project"})
        self.assertIn("Complete question?", app.association_review.value)
        self.assertIn("old-project", app.association_review.value)
        self.assertIn("new-project", app.association_review.value)
        app.association_target.set("unreviewed")
        app.submit = Mock()
        app.confirm_association()
        self.assertEqual(app.submit.call_args.args[0], operation)
        self.assertTrue(app.submit.call_args.kwargs["project_updating"])
        app.submit.call_args.args[1]({})
        self.assertFalse(app.association_valid)

    def test_association_requires_known_selected_snapshot(self):
        app = self.association_app()
        del app.current["project_id"]
        app.begin_association()
        self.assertEqual(app.mode, "decisions")
        app.current["project_id"] = None
        app.items = [dict(app.current)]
        app.begin_association()
        self.assertEqual(app.mode, "decisions")

    def test_missing_null_association_receipt_stays_locked(self):
        app = self.association_app()
        app.begin_association()
        app.association_target.set("")
        app.prepare_association()
        app.address = "unused"
        app.events = queue.Queue()
        client = Mock()
        client.call.return_value = {"id": 7, "compared": True}
        class InlineThread:
            def __init__(self, target, daemon):
                self.target = target
            def start(self):
                self.target()
        with patch.object(operator_gui, "Client", return_value=client), patch.object(operator_gui.threading, "Thread", InlineThread):
            app.confirm_association()
        app.process_events()
        self.assertTrue(app.project_update_unknown)
        with patch.object(operator_gui.messagebox, "askyesno", return_value=False):
            app.release_association_lock()
        self.assertTrue(app.project_update_unknown)
        with patch.object(operator_gui.messagebox, "askyesno", return_value=True):
            app.release_association_lock()
        self.assertFalse(app.project_update_unknown)
        self.assertFalse(app.association_valid)

    def test_project_creation_review_and_uncertain_receipt(self):
        app = self.project_editor()
        # Reuse lightweight field doubles; create and edit views have separate widgets.
        field_type = type(app.project_edit_description)
        app.project_create_id = field_type()
        app.project_create_description = field_type()
        app.project_create_status = field_type()
        app.project_create_priority = field_type()
        app.project_create_review = field_type()
        app.project_create_status.set("in_progress")
        app.project_create_priority.set("2")
        app.begin_project_create()
        app.prepare_project_create()
        self.assertIsNone(app.project_create_operation)
        app.project_create_id.set("new-project")
        app.project_create_description.set("New project description")
        app.prepare_project_create()
        operation = app.project_create_operation
        self.assertEqual(operation["id"], "new-project")
        self.assertIn("New project description", app.project_create_review.value)
        app.project_create_description.set("unreviewed mutation")
        app.address = "unused"
        app.events = queue.Queue()
        client = Mock()
        client.call.return_value = dict(operation, priority=True)
        class InlineThread:
            def __init__(self, target, daemon):
                self.target = target
            def start(self):
                self.target()
        with patch.object(operator_gui, "Client", return_value=client), patch.object(operator_gui.threading, "Thread", InlineThread):
            app.confirm_project_create()
        self.assertEqual(client.call.call_args.args[0]["description"], "New project description")
        app.process_events()
        self.assertTrue(app.project_update_unknown)
        with patch.object(operator_gui.messagebox, "askyesno", return_value=False):
            app.release_project_create_lock()
        self.assertTrue(app.project_update_unknown)
        with patch.object(operator_gui.messagebox, "askyesno", return_value=True):
            app.release_project_create_lock()
        self.assertFalse(app.project_update_unknown)
        self.assertFalse(app.project_create_valid)
        self.assertEqual(app.project_create_id.get(), "new-project")

    def test_project_creation_acknowledgment_clears_draft(self):
        app = self.project_editor()
        field_type = type(app.project_edit_description)
        app.project_create_id = field_type()
        app.project_create_description = field_type()
        app.project_create_status = field_type()
        app.project_create_priority = field_type()
        app.project_create_review = field_type()
        app.project_create_id.set("new-project")
        app.project_create_description.set("New description")
        app.project_create_status.set("in_progress")
        app.project_create_priority.set("2")
        app.begin_project_create()
        app.prepare_project_create()
        app.submit = Mock()
        app.confirm_project_create()
        app.submit.call_args.args[1]({})
        self.assertFalse(app.project_create_valid)
        self.assertEqual(app.project_create_id.get(), "")
        self.assertEqual(app.project_create_description.get(), "")

    def test_project_creation_rejects_long_utf8_id(self):
        app = self.project_editor()
        field_type = type(app.project_edit_description)
        app.project_create_id = field_type()
        app.project_create_description = field_type()
        app.project_create_status = field_type()
        app.project_create_priority = field_type()
        app.project_create_review = field_type()
        app.project_create_id.set("é" * 65)
        app.project_create_status.set("blocked")
        app.project_create_priority.set("1")
        app.begin_project_create()
        app.prepare_project_create()
        self.assertIsNone(app.project_create_operation)

    def test_project_edit_reviews_and_submits_snapshot(self):
        app = self.project_editor()
        app.begin_project_edit()
        app.prepare_project_update()
        self.assertIsNone(app.project_edit_operation)
        app.project_edit_description.value = "Changed full description"
        app.project_edit_status.value = "in_progress"
        app.prepare_project_update()
        operation = app.project_edit_operation
        self.assertEqual(operation["expected"]["description"], "Original full description")
        self.assertEqual(operation["replacement"]["description"], "Changed full description")
        self.assertIn("Original full description", app.project_edit_review.value)
        self.assertIn("Changed full description", app.project_edit_review.value)
        app.project_edit_description.value = "unreviewed mutation"
        app.submit = Mock()
        app.confirm_project_update()
        self.assertEqual(app.submit.call_args.args[0], operation)
        self.assertTrue(app.submit.call_args.kwargs["project_updating"])
        self.assertEqual(operation["replacement"]["description"], "Changed full description")
        app.submit.call_args.args[1]({})
        self.assertFalse(app.project_edit_valid)
        self.assertNotIn("alpha", app.project_edit_drafts)

    def test_invalid_project_receipt_locks_editor(self):
        app = self.project_editor()
        app.begin_project_edit()
        app.project_edit_description.value = "Draft"
        app.prepare_project_update()
        app.address = "unused"
        app.events = queue.Queue()
        client = Mock()
        client.call.return_value = {"id": "alpha", "compared": True, "description": "wrong", "status": "blocked", "priority": 3}
        class InlineThread:
            def __init__(self, target, daemon):
                self.target = target
            def start(self):
                self.target()
        with patch.object(operator_gui, "Client", return_value=client), patch.object(operator_gui.threading, "Thread", InlineThread):
            app.confirm_project_update()
        app.process_events()
        self.assertTrue(app.project_update_unknown)
        self.assertTrue(app.project_edit_valid)
        self.assertIn("unconfirmed", app.status.set.call_args.args[0])

    def test_project_editor_rejects_stale_selection_and_preserves_draft(self):
        app = self.project_editor()
        app.items = [dict(app.project_current)]
        app.begin_project_edit()
        self.assertEqual(app.mode, "projects")
        app.items = [app.project_current]
        app.begin_project_edit()
        app.project_edit_description.value = "Unsent draft"
        app.save_project_edit_draft()
        app.mode = "projects"
        fresh = dict(app.project_current, description="Concurrent description")
        app.project_current = fresh
        app.items = [fresh]
        app.begin_project_edit()
        self.assertEqual(app.project_edit_description.value, "Unsent draft")
        self.assertEqual(app.project_edit_expected["description"], "Concurrent description")

    def test_project_uncertain_update_requires_explicit_release(self):
        app = self.project_editor()
        app.begin_project_edit()
        app.project_edit_description.value = "Draft"
        app.prepare_project_update()
        app.project_update_unknown = True
        app.submit = Mock()
        app.confirm_project_update()
        app.submit.assert_not_called()
        with patch.object(operator_gui.messagebox, "askyesno", return_value=False):
            app.release_project_update_lock()
        self.assertTrue(app.project_update_unknown)
        with patch.object(operator_gui.messagebox, "askyesno", return_value=True):
            app.release_project_update_lock()
        self.assertFalse(app.project_update_unknown)
        self.assertFalse(app.project_edit_valid)
        self.assertEqual(app.project_edit_drafts["alpha"]["description"], "Draft")

    def test_message_response_reconciliation_preserves_original(self):
        app = self.app()
        app.mode = "waiting"
        app.items = [{"id": 9, "message": {"sender": "a", "target": {"kind": "participant", "name": "b"}, "channel": "all", "body": "Original request"}}]
        responses = [{"id": 9, "response": None}, {"id": 9, "response": {"id": 10, "message": {"sender": "b", "body": "Completed work", "context": "artifact"}}}]
        calls = []
        def submit(operation, callback):
            calls.append(operation)
            callback(responses.pop(0))
        app.submit = submit
        app.select()
        app.check_message_response()
        self.assertIn("Original request", app.show_detail.call_args.args[0])
        self.assertIn("does not establish a delivery failure", app.show_detail.call_args.args[0])
        app.check_message_response()
        self.assertIn("Original request", app.show_detail.call_args.args[0])
        self.assertIn("Completed work", app.show_detail.call_args.args[0])
        self.assertIn("artifact", app.show_detail.call_args.args[0])
        self.assertEqual(calls, [{"op": "get_message_response", "id": 9}] * 2)

    def test_message_response_rejects_stale_selection_and_mismatched_receipt(self):
        app = self.app()
        app.mode = "waiting"
        app.items = [{"id": 9}, {"id": 10}]
        app.inspected_message_id = 9
        app.inspected_message_expects_reply = True
        app.listbox.curselection.return_value = (1,)
        app.submit = Mock()
        app.check_message_response()
        app.submit.assert_not_called()
        app.listbox.curselection.return_value = (0,)
        app.submit = lambda operation, callback: callback({"id": 10, "response": None})
        app.check_message_response()
        self.assertIn("Invalid response lookup", app.status.set.call_args.args[0])

    def test_recipient_pages_preserve_selected_message_and_distinguish_states(self):
        app = self.app()
        app.mode = "waiting"
        app.items = [{"id": 9, "message": {"sender": "a", "target": {"kind": "participant", "name": "b"}, "channel": "all", "body": "request"}}]
        calls = []
        def submit(operation, callback):
            calls.append(operation)
            offset = operation["offset"]
            recipients = ([{"participant": "a", "state": "read"}, {"participant": "b", "state": "handled"}] if offset == 0
                          else [{"participant": "c", "state": "unacknowledged"}])
            callback({"id": 9, "audience_size": 3, "recipients": recipients, "next_offset": 2 if offset == 0 else None})
        app.submit = submit
        app.select()
        app.open_message_receipts()
        self.assertEqual(calls[0], {"op": "message_receipts_page", "id": 9, "offset": 0})
        self.assertEqual([item["state"] for item in app.items], ["read", "handled"])
        self.assertIn("does not establish a delivery failure", app.show_detail.call_args.args[0])
        app.next()
        self.assertEqual(calls[1]["offset"], 2)
        self.assertEqual(app.items[0]["state"], "unacknowledged")
        app.select()
        self.assertIn("not evidence of a delivery failure", app.show_detail.call_args.args[0])

    def test_recipient_page_rejects_mismatched_message_and_stale_selection(self):
        app = self.app()
        app.mode = "waiting"
        app.items = [{"id": 9}, {"id": 10}]
        app.inspected_message_id = 9
        app.listbox.curselection.return_value = (1,)
        app.submit = Mock()
        app.open_message_receipts()
        app.submit.assert_not_called()
        app.listbox.curselection.return_value = (0,)
        app.submit = lambda operation, callback: callback({"id": 10, "audience_size": 1, "recipients": [{"participant": "b", "state": "read"}], "next_offset": None})
        app.open_message_receipts()
        self.assertEqual(app.items, [])
        self.assertIn("Invalid recipient page", app.status.set.call_args.args[0])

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

    def test_switching_messages_restores_each_unsent_reply(self):
        app = self.app()
        class FakeText:
            value = ""
            def configure(self, **_kwargs):
                pass
            def get(self, *_args):
                return self.value
            def delete(self, *_args):
                self.value = ""
            def insert(self, _index, text):
                self.value = text
        app.reply_text = FakeText()
        app.items = [{"id": 7}, {"id": 8}]
        def submit(operation, callback):
            mid = operation["id"]
            callback({"messages": [{"id": mid, "message": {"sender": f"agent-{mid}", "target": {"kind": "participant", "name": "operator"}, "channel": "all", "body": "request", "expects_reply": True}}]})
        app.submit = submit
        app.select()
        app.reply_text.value = "Draft for seven"
        app.listbox.curselection.return_value = (1,)
        app.select()
        self.assertEqual(app.reply_text.value, "")
        app.reply_text.value = "Draft for eight"
        app.listbox.curselection.return_value = (0,)
        app.select()
        self.assertEqual(app.reply_text.value, "Draft for seven")
        self.assertEqual(app.message_current["id"], 7)
        self.assertEqual(app.reply_drafts[("message", 8)], "Draft for eight")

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
        _callback, result, error, _answering, _feedback, replying, _sending, _recovering, _policy_setting, _policy_reading, _project_updating = app.events.get_nowait()
        self.assertIsNone(result)
        self.assertIn("invalid reply receipt", error)
        self.assertTrue(replying)

    def test_instruction_destinations_and_unchanged_retry(self):
        app = self.app()
        app.mode = "compose"
        app.compose_channel = Mock()
        app.compose_channel.get.return_value = "all"
        app.compose_recipient = Mock()
        app.compose_recipient.get.return_value = ""
        app.compose_text = Mock()
        app.compose_text.get.return_value = "First instruction"
        calls = []
        app.submit = lambda operation, callback, **kwargs: calls.append((operation.copy(), callback, kwargs))
        app.send_instruction()
        self.assertEqual(calls[0][0]["message"]["target"], {"kind": "group"})
        self.assertEqual(calls[0][0]["message"]["channel"], "all")
        app.compose_text.get.return_value = "Changed instruction"
        app.retry_instruction()
        self.assertEqual(calls[0][0], calls[1][0])
        self.assertTrue(calls[1][2]["sending"])
        calls[1][1]({"id": 10})
        self.assertIsNone(app.compose_retry)
        app.compose_recipient.get.return_value = "agent"
        app.send_instruction()
        self.assertEqual(calls[-1][0]["message"]["target"], {"kind": "participant", "name": "agent"})
        self.assertNotEqual(calls[0][0]["message"]["identity"], calls[-1][0]["message"]["identity"])

    def test_shared_work_is_separate_and_retries_the_same_submission(self):
        app = self.app()
        app.mode = "compose_work"
        app.shared_compose_text = Mock()
        app.shared_compose_text.get.return_value = "Investigate build"
        app.compose_text = Mock()
        calls = []
        app.submit = lambda operation, callback, **kwargs: calls.append((operation.copy(), callback, kwargs))
        app.send_shared_work()
        action = calls[0][0]
        self.assertEqual(action["op"], "submit_work")
        self.assertEqual(action["work"]["body"], "Investigate build")
        self.assertNotIn("target", action["work"])
        app.shared_compose_text.get.return_value = "Changed"
        app.retry_instruction()
        self.assertEqual(calls[1][0], action)
        calls[1][1]({"id": 55})
        self.assertIsNone(app.compose_retry)
        app.shared_compose_text.delete.assert_called_once_with("1.0", "end")
        app.compose_text.delete.assert_not_called()
        self.assertIn("no claim is implied", app.status.set.call_args.args[0])

    def test_invalid_instruction_receipt_remains_unconfirmed(self):
        app = self.app()
        app.address = "unused"
        app.events = queue.Queue()
        client = Mock()
        client.call.return_value = {"id": 1, "audience_size": 0}
        operation = {"op": "send_message", "message": {"identity": "same", "sender": "operator", "channel": "all", "target": {"kind": "group"}, "body": "text"}}
        class InlineThread:
            def __init__(self, target, daemon):
                self.target = target
            def start(self):
                self.target()
        with patch.object(operator_gui, "Client", return_value=client), patch.object(operator_gui.threading, "Thread", InlineThread):
            app.submit(operation, Mock(), sending=True)
        _callback, result, error, _answering, _feedback, _replying, sending, _recovering, _policy_setting, _policy_reading, _project_updating = app.events.get_nowait()
        self.assertIsNone(result)
        self.assertIn("invalid instruction receipt", error)
        self.assertTrue(sending)

    def test_project_pages_show_results_and_linked_decision(self):
        app = self.app()
        app.mode = "projects"
        project = {"id": "release", "description": "Ship", "status": "blocked", "priority": 4,
                   "owners": ["agent"], "latest_update": "Waiting", "reported_at": 10,
                   "final_result": "Artifact", "result_author": "agent", "decision_count": 1,
                   "pending_decision": 7}
        def submit(operation, callback):
            if operation["op"] == "active_projects_page":
                callback({"projects": [project], "next_offset": 1})
            else:
                self.assertEqual(operation["id"], 7)
                callback({"decisions": [{"id": 7, "answer": None, "request": {"agent": "agent", "question": "Proceed?", "options": ["yes"]}}]})
        app.submit = submit
        app.load_page(0)
        self.assertEqual(app.next_offset, 1)
        app.select()
        self.assertIn("Artifact", app.show_detail.call_args.args[0])
        app.open_project_decision()
        self.assertEqual(app.current["id"], 7)
        self.assertIn("Proceed?", app.show_detail.call_args.args[0])

    def test_blocked_project_filter_pages_and_clears_age_filter(self):
        app = self.app()
        app.mode = "projects"
        app.project_query = "needle"
        app.attention_projects = True
        calls = []
        def submit(operation, callback):
            calls.append(operation)
            callback({"query": "needle", "projects": [{"id":"p", "description":"needle", "status":"blocked", "priority":1}], "next_offset": 1 if operation["offset"] == 0 else None})
        app.submit = submit
        app.toggle_blocked_projects()
        self.assertFalse(app.attention_projects)
        self.assertEqual(calls[0], {"op":"blocked_projects_page", "query":"needle", "offset":0})
        app.next()
        self.assertEqual(calls[1]["offset"], 1)
        self.assertEqual(app.items[0]["status"], "blocked")

    def test_project_status_and_age_filters_are_mutually_exclusive(self):
        app = self.app()
        app.mode = "projects"
        app.load_page = Mock()
        app.attention_projects = True
        app.toggle_blocked_projects()
        self.assertTrue(app.blocked_projects)
        self.assertFalse(app.attention_projects)
        app.toggle_attention_projects()
        self.assertTrue(app.attention_projects)
        self.assertFalse(app.blocked_projects)
        self.assertEqual(app.load_page.call_count, 2)

    def test_blocked_project_filter_rejects_wrong_state_and_query(self):
        app = self.app()
        app.mode = "projects"
        app.blocked_projects = True
        for value in ({"query":None,"projects":[{"id":"p","description":"work","status":"in_progress","priority":1}],"next_offset":None},
                      {"query":"wrong","projects":[],"next_offset":None}):
            app.submit = lambda operation, callback, result=value: callback(result)
            app.load_page(0)
            self.assertFalse(app.project_page_loaded)
            self.assertIn("Invalid blocked-project", app.status.set.call_args.args[0])

    def test_attention_projects_uses_stable_clock_across_pages(self):
        app = self.app()
        app.mode = "projects"
        app.stale_after = 10
        app.project_query = "needle"
        calls = []
        def submit(operation, callback):
            calls.append(operation)
            callback({"as_of": operation["as_of"], "stale_after": 10, "query": "needle", "projects": [{"id":"p", "description":"needle", "priority":1, "status":"blocked", "reported_at":None}], "next_offset": 1 if operation["offset"] == 0 else None})
        app.submit = submit
        with patch.object(operator_gui.time, "time", side_effect=[100, 101, 102]):
            app.toggle_attention_projects()
            app.next()
        self.assertEqual(calls[0]["as_of"], 100)
        self.assertEqual(calls[1]["as_of"], 100)
        self.assertEqual(calls[1]["offset"], 1)
        self.assertIn("refresh for newly stale", app.status.set.call_args.args[0])

    def test_attention_projects_rejects_wrong_filter_and_bad_clock(self):
        app = self.app()
        app.mode = "projects"
        app.stale_after = 10
        app.attention_projects = True
        app.submit = lambda operation, callback: callback({"as_of": 99, "stale_after": 10, "query": None, "projects": [], "next_offset": None})
        with patch.object(operator_gui.time, "time", return_value=100):
            app.load_page(0)
        self.assertFalse(app.project_page_loaded)
        self.assertIn("did not match", app.status.set.call_args.args[0])
        app.submit = Mock()
        with patch.object(operator_gui.time, "time", return_value=-1):
            app.load_page(0)
        app.submit.assert_not_called()
        self.assertIn("invalid clock", app.status.set.call_args.args[0])

    def test_project_search_checks_filter_and_continues_paging(self):
        app = self.app()
        app.mode = "projects"
        app.show_completed_projects = True
        app.project_search_entry.get.return_value = "release"
        calls = []
        def submit(operation, callback):
            calls.append(operation)
            callback({"query": "release", "completed": True, "projects": [], "next_offset": 100})
        app.submit = submit
        app.search_projects()
        self.assertEqual(calls[-1], {"op": "search_projects", "query": "release", "completed": True, "offset": 0})
        self.assertEqual(app.next_offset, 100)
        app.next()
        self.assertEqual(calls[-1]["offset"], 100)
        app.submit = lambda _operation, callback: callback({"query": "other", "completed": True, "projects": [{"id": "wrong"}], "next_offset": None})
        app.load_page(0)
        self.assertFalse(app.project_page_loaded)
        self.assertEqual(app.items, [])
        self.assertIn("did not match", app.status.set.call_args.args[0])

    def test_resolved_or_wrong_link_never_becomes_answer_target(self):
        app = self.app()
        app.mode = "projects"
        app.project_current = {"pending_decision": 7}
        for result in ({"decisions": [{"id": 8, "answer": None}]},
                       {"decisions": [{"id": 7, "answer": {"type": "custom", "value": "done"}, "request": {}}]},
                       {"decisions": [{"id": 7, "request": {}}]}):
            app.submit = lambda _op, callback, value=result: callback(value)
            app.open_project_decision()
            self.assertIsNone(app.current)

    def test_decision_reply_reviews_exact_target_and_retries_unchanged(self):
        app = self.project_editor()
        field_type = type(app.project_edit_description)
        app.reply_text = field_type()
        app.decision_reply_review = field_type()
        app.mode = "decisions"
        decision = {"id": 7, "request": {"agent": "agent-a", "question": "Full source question?", "options": []}}
        app.current = decision
        app.items = [decision]
        app.save_reply_draft = OperatorApp.save_reply_draft.__get__(app)
        app.start_decision_reply()
        app.reply_text.value = "Please clarify"
        app.send_message_reply()
        operation = app.decision_reply_operation.copy()
        self.assertEqual(operation["recipient"], "agent-a")
        self.assertEqual(operation["source_id"], 7)
        self.assertIn("Full source question?", app.decision_reply_review.value)
        self.assertIn("Please clarify", app.decision_reply_review.value)
        self.assertEqual(app.mode, "decision_reply_review")
        app.submit = Mock()
        app.confirm_decision_reply()
        app.retry_message_reply()
        self.assertEqual(app.submit.call_args_list[0].args[0], operation)
        self.assertEqual(app.submit.call_args_list[1].args[0], operation)
        self.assertEqual(app.reply_drafts[("decision", 7)], "Please clarify")
        app.submit.call_args.args[1]({"id": 55})
        self.assertNotIn(("decision", 7), app.reply_drafts)
        self.assertIsNone(app.reply_retry)
        self.assertIn("does not resolve", app.status.set.call_args.args[0])

    def test_decision_reply_rejects_stale_selection_and_retains_draft_on_refresh(self):
        app = self.project_editor()
        field_type = type(app.project_edit_description)
        app.reply_text = field_type()
        app.decision_reply_review = field_type()
        app.mode = "decisions"
        decision = {"id": 7, "request": {"agent": "agent-a", "question": "Question?", "options": []}}
        app.current = decision
        app.items = [decision]
        app.save_reply_draft = OperatorApp.save_reply_draft.__get__(app)
        app.start_decision_reply()
        app.reply_text.value = "Unsent draft"
        app.items = [dict(decision)]
        app.send_message_reply()
        self.assertIsNone(app.decision_reply_operation)
        self.assertIn("selection changed", app.status.set.call_args.args[0])
        app.submit = Mock()
        app.load_page(0)
        self.assertEqual(app.reply_drafts[("decision", 7)], "Unsent draft")
        self.assertIsNone(app.message_current)

    def test_project_report_reply_uses_exact_author_and_separate_drafts(self):
        app = self.app()
        app.mode = "projects"
        app.project_current = {"latest_report_id": 7, "report_author": "agent-a", "final_report_id": 8, "result_author": "agent-b"}
        app.reply_text.get.return_value = "draft for update"
        app.reply_drafts[("message", 7)] = "different message draft"
        app.start_project_reply(False)
        self.assertEqual(app.message_current, {"kind": "project_report", "id": 7, "sender": "agent-a"})
        app.reply_text.insert.assert_called_with("1.0", "")
        calls = []
        app.submit = lambda operation, callback, **kwargs: calls.append((operation.copy(), callback, kwargs))
        app.send_message_reply()
        self.assertEqual(calls[0][0]["op"], "reply_project_report")
        self.assertEqual(calls[0][0]["report_id"], 7)
        self.assertEqual(calls[0][0]["recipient"], "agent-a")
        app.retry_message_reply()
        self.assertEqual(calls[0][0], calls[1][0])
        calls[1][1]({"id": 50})
        self.assertEqual(app.reply_drafts[("message", 7)], "different message draft")
        self.assertNotIn(("project_report", 7), app.reply_drafts)
        app.start_project_reply(True)
        self.assertEqual(app.message_current["id"], 8)
        self.assertEqual(app.message_current["sender"], "agent-b")

    def test_project_reply_needs_known_author_and_source(self):
        app = self.app()
        app.mode = "projects"
        app.project_current = {"latest_report_id": 7, "report_author": None}
        app.start_project_reply(False)
        self.assertIsNone(app.message_current)
        self.assertIn("unavailable", app.status.set.call_args.args[0])

    def test_project_freshness_boundary_unknown_and_live_expiry(self):
        self.assertEqual(operator_gui.project_freshness(100, 109, 10), "fresh")
        self.assertEqual(operator_gui.project_freshness(100, 110, 10), "stale")
        self.assertEqual(operator_gui.project_freshness(111, 110, 10), "unknown")
        self.assertEqual(operator_gui.project_freshness(None, 110, 10), "unknown")
        self.assertEqual(operator_gui.project_freshness(100, None, 10), "unknown")
        app = self.app()
        app.mode = "projects"
        app.stale_after = 10
        app.project_page_loaded = False
        app.refresh_project_freshness()
        self.assertIn("unavailable", app.project_freshness.set.call_args.args[0])
        app.project_page_loaded = True
        app.items = [{"reported_at": 100}, {"reported_at": None}]
        app.project_current = app.items[0]
        with patch.object(operator_gui.time, "time", return_value=109):
            app.refresh_project_freshness()
        self.assertIn("selected: fresh", app.project_freshness.set.call_args.args[0])
        with patch.object(operator_gui.time, "time", return_value=110):
            app.refresh_project_freshness()
        label = app.project_freshness.set.call_args.args[0]
        self.assertIn("1 stale", label)
        self.assertIn("1 unknown", label)
        self.assertIn("selected: stale", label)
        self.assertIs(app.project_current, app.items[0])

    def test_recorded_answer_unlocks_only_matching_valid_status(self):
        app = self.app()
        app.unknown_id = 7
        app.current = {"id": 7}
        app.submit = lambda operation, callback: callback({"id": 8, "answer": {"type": "custom", "value": "done"}})
        app.check_answer()
        self.assertEqual(app.unknown_id, 7)
        app.submit = lambda operation, callback: callback({"id": 7, "answer": {"type": "custom", "value": "done"}})
        app.check_answer()
        self.assertIsNone(app.unknown_id)
        self.assertIsNone(app.current)
        self.assertIn("Answer recorded", app.status.set.call_args.args[0])

    def test_pending_answer_status_keeps_lock_until_explicit_release(self):
        app = self.app()
        app.unknown_id = 7
        app.current = {"id": 7}
        app.root = Mock()
        app.submit = lambda operation, callback: callback({"id": 7, "answer": None, "superseded_message_id": None})
        app.check_answer()
        self.assertEqual(app.unknown_id, 7)
        self.assertIn("remain locked", app.status.set.call_args.args[0])
        app.send_answer({"op": "answer", "id": 7, "index": 0})
        self.assertEqual(app.unknown_id, 7)
        with patch.object(operator_gui.messagebox, "askyesno", return_value=False):
            app.abandon_uncertain_answer()
        self.assertEqual(app.unknown_id, 7)
        with patch.object(operator_gui.messagebox, "askyesno", return_value=True):
            app.abandon_uncertain_answer()
        self.assertIsNone(app.unknown_id)
        self.assertIn("may still complete", app.status.set.call_args.args[0])

    def test_custom_answer_drafts_survive_selection_and_are_inspectable(self):
        app = self.app()
        app.mode = "decisions"
        app.root = Mock()
        class FakeEntry:
            value = ""
            def get(self):
                return self.value
            def delete(self, *_args):
                self.value = ""
            def insert(self, _index, text):
                self.value = text
        app.custom = FakeEntry()
        def decision(mid):
            return {"id": mid, "request": {"agent": "agent", "question": f"Question {mid}", "options": ["yes"]}}
        app.show_decision(decision(7))
        app.custom.value = "Exact unsent answer"
        app.show_decision(decision(8))
        self.assertEqual(app.custom.value, "")
        app.custom.value = "Other draft"
        app.show_decision(decision(7))
        self.assertEqual(app.custom.value, "Exact unsent answer")
        app.mode = "drafts"
        app.load_page(0)
        self.assertEqual([item["id"] for item in app.items], [7, 8])
        app.listbox.curselection.return_value = (0,)
        app.select()
        self.assertIn("Exact unsent answer", app.show_detail.call_args.args[0])
        with patch.object(operator_gui.messagebox, "askyesno", return_value=False):
            app.discard_answer_draft()
        self.assertIn(7, app.answer_drafts)
        with patch.object(operator_gui.messagebox, "askyesno", return_value=True):
            app.discard_answer_draft()
        self.assertNotIn(7, app.answer_drafts)
        self.assertIn(8, app.answer_drafts)

    def test_only_submitted_custom_answer_clears_its_draft(self):
        app = self.app()
        app.mode = "decisions"
        app.current = {"id": 7}
        app.custom.get.return_value = "Unsent custom"
        callbacks = []
        app.submit = lambda operation, callback, **kwargs: callbacks.append(callback)
        app.send_answer({"op": "answer", "id": 7, "index": 0})
        callbacks.pop()({"id": 7})
        self.assertEqual(app.answer_drafts[7], "Unsent custom")
        app.current = {"id": 8}
        app.custom.get.return_value = "Sent custom"
        app.send_answer({"op": "answer_custom", "id": 8, "value": "Sent custom"})
        callbacks.pop()({"id": 8})
        self.assertNotIn(8, app.answer_drafts)
        self.assertIn(7, app.answer_drafts)

    def test_agent_reports_age_without_changing_selection(self):
        self.assertEqual(operator_gui.report_age(100, 110), 10)
        self.assertIsNone(operator_gui.report_age(111, 110))
        self.assertIsNone(operator_gui.report_age(None, 110))
        self.assertIsNone(operator_gui.report_age(100, None))
        self.assertIsNone(operator_gui.report_age(-(1 << 63), 1))
        self.assertIsNone(operator_gui.report_age(True, 110))
        self.assertEqual(operator_gui.project_freshness(-(1 << 63), 1, 10), "unknown")
        self.assertEqual(operator_gui.report_time(None), "unknown")
        app = self.app()
        app.mode = "agents"
        app.agent_page_loaded = True
        app.items = [{"agent": "a", "status": "building", "reported_at": 100}, {"agent": "b", "status": None, "reported_at": None}]
        app.listbox.curselection.return_value = (1,)
        app.listbox.index.return_value = 1
        app.listbox.yview.return_value = (0.25, 0.75)
        with patch.object(operator_gui.time, "time", return_value=110):
            app.refresh_agent_ages()
        self.assertIn("age 10s", app.listbox.insert.call_args_list[0].args[1])
        self.assertIn("age unknown · unknown", app.listbox.insert.call_args_list[1].args[1])
        app.listbox.selection_set.assert_called_with(1)
        app.listbox.activate.assert_called_with(1)
        app.listbox.yview_moveto.assert_called_with(0.25)
        self.assertIn("not presence or health", app.agent_age.set.call_args.args[0])

    def test_agent_page_load_and_unknown_status_details(self):
        app = self.app()
        app.mode = "agents"
        app.listbox.curselection.return_value = (1,)
        app.listbox.index.return_value = 1
        app.listbox.yview.return_value = (0.0, 1.0)
        def submit(operation, callback):
            self.assertEqual(operation, {"op": "agent_status_page", "offset": 0})
            callback({"agents": [{"agent": "a", "status": "working", "reported_at": 100}, {"agent": "b", "status": None, "reported_at": None}], "next_offset": 2})
        app.submit = submit
        app.load_page(0)
        self.assertEqual(app.next_offset, 2)
        app.select()
        detail = app.show_detail.call_args.args[0]
        self.assertIn("Agent: b", detail)
        self.assertIn("unknown", detail)
        self.assertIn("does not establish connectivity or health", detail)

    def test_work_state_filter_handles_both_kinds_and_switches_modes(self):
        app = self.app()
        app.mode = "work"
        calls = []
        def submit(operation, callback):
            calls.append(operation)
            item = {"work_key": "task", "description": "work", "status": None, "reported_at": 99} if operation.get("independent", True) else {"id": 7, "body": "work", "status": "blocked", "reported_at": 99}
            callback({"independent": operation.get("independent", True), "items": [item], "next_offset": None})
        app.submit = submit
        app.toggle_work_state()
        self.assertEqual(calls[-1], {"op": "attention_work_state_page", "independent": False, "offset": 0})
        self.assertTrue(app.attention_work_state)
        app.toggle_work_kind()
        self.assertTrue(calls[-1]["independent"])
        self.assertIsNone(app.items[0]["status"])
        app.toggle_work_state()
        self.assertFalse(app.attention_work_state)
        self.assertEqual(calls[-1]["op"], "independent_work_page")

    def test_work_age_and_state_filters_are_mutually_exclusive(self):
        app = self.app()
        app.mode = "work"
        app.load_page = Mock()
        app.attention_work = True
        app.toggle_work_state()
        self.assertTrue(app.attention_work_state)
        self.assertFalse(app.attention_work)
        app.toggle_attention_work()
        self.assertTrue(app.attention_work)
        self.assertFalse(app.attention_work_state)
        self.assertEqual(app.load_page.call_count, 2)

    def test_work_state_filter_rejects_missing_or_nonmatching_state(self):
        app = self.app()
        app.mode = "work"
        app.attention_work_state = True
        for bad in ({"id": 7}, {"id": 7, "status": "in_progress"}):
            app.submit = lambda operation, callback, item=bad: callback({"independent": False, "items": [item], "next_offset": None})
            app.load_page(0)
            self.assertFalse(app.work_page_loaded)
            self.assertIn("Invalid work status", app.status.set.call_args.args[0])

    def test_attention_work_pages_keep_clock_and_kind(self):
        app = self.app()
        app.mode = "work"
        app.stale_after = 10
        calls = []
        def submit(operation, callback):
            calls.append(operation)
            item = {"work_key": "job", "description": "work", "status": "blocked", "reported_at": 90} if operation["independent"] else {"id": 4, "body": "work", "status": None, "reported_at": None}
            callback({"independent": operation["independent"], "as_of": operation["as_of"], "stale_after": 10, "items": [item], "next_offset": 1 if operation["offset"] == 0 else None})
        app.submit = submit
        with patch.object(operator_gui.time, "time", return_value=100):
            app.toggle_attention_work()
            app.next()
            app.toggle_work_kind()
        self.assertFalse(calls[0]["independent"])
        self.assertEqual(calls[1]["as_of"], calls[0]["as_of"])
        self.assertEqual(calls[1]["offset"], 1)
        self.assertTrue(calls[2]["independent"])
        self.assertEqual(app.items[0]["work_key"], "job")
        self.assertIn("refresh for newly stale", app.status.set.call_args.args[0])

    def test_attention_work_rejects_wrong_kind_and_bad_clock(self):
        app = self.app()
        app.mode = "work"
        app.stale_after = 10
        app.attention_work = True
        app.submit = lambda operation, callback: callback({"independent": True, "as_of": 100, "stale_after": 10, "items": [], "next_offset": None})
        with patch.object(operator_gui.time, "time", return_value=100):
            app.load_page(0)
        self.assertFalse(app.work_page_loaded)
        self.assertIn("Invalid work freshness", app.status.set.call_args.args[0])
        app.submit = Mock()
        with patch.object(operator_gui.time, "time", return_value=-1):
            app.load_page(0)
        app.submit.assert_not_called()
        self.assertIn("invalid clock", app.status.set.call_args.args[0])

    def test_work_views_show_reports_results_and_linked_decision(self):
        app = self.app()
        app.mode = "work"
        calls = []
        def submit(operation, callback):
            calls.append(operation)
            if operation["op"] == "history_page":
                callback({"decisions": [{"id": 7, "answer": None, "request": {"agent": "a", "question": "Proceed?", "options": ["yes"]}}]})
            elif operation["op"] == "shared_work_reports_page":
                callback({"items": [{"id": 2, "body": "Shared review", "owners": None, "status": None, "update": None, "reported_at": None, "pending_decision": 7}], "next_offset": 1})
            elif operation["op"] == "independent_work_page":
                callback({"items": [{"work_key": "task", "description": "Investigate", "owners": ["a"], "status": "blocked", "update": "Waiting", "reported_at": 100, "pending_decision": None}], "next_offset": None})
            else:
                self.assertEqual(operation, {"op": "completed_work_page", "independent": True, "offset": 0})
                callback({"items": [{"work_key": "task", "description": "Investigate", "status": "completed", "update": "Artifact: done", "reported_at": 100, "pending_decision": None}], "next_offset": None})
        app.submit = submit
        app.load_page(0)
        self.assertEqual(app.next_offset, 1)
        app.select()
        self.assertIn("unreported", app.show_detail.call_args.args[0])
        app.open_work_decision()
        self.assertEqual(app.current["id"], 7)
        app.toggle_work_kind()
        self.assertEqual(calls[-1]["op"], "independent_work_page")
        app.select()
        self.assertIn("Waiting", app.show_detail.call_args.args[0])
        app.toggle_completed_work()
        app.select()
        self.assertIn("Artifact: done", app.show_detail.call_args.args[0])

    def test_work_link_does_not_enable_wrong_decision(self):
        app = self.app()
        app.mode = "work"
        app.work_current = {"pending_decision": 7}
        app.submit = lambda operation, callback: callback({"decisions": [{"id": 8, "answer": None}]})
        app.open_work_decision()
        self.assertIsNone(app.current)
        self.assertIn("unavailable", app.status.set.call_args.args[0])

    def test_claim_recovery_targets_generation_and_retries_unchanged(self):
        app = self.app()
        app.mode = "claims"
        app.claims_work_id = 42
        app.root = Mock()
        app.claim_current = {"participant": "agent-a", "generation": 3, "state": "active"}
        app.items = [app.claim_current]
        calls = []
        app.submit = lambda operation, callback, **kwargs: calls.append((operation.copy(), callback, kwargs))
        with patch.object(operator_gui.messagebox, "askyesno", return_value=False):
            app.recover_selected_claim()
        self.assertEqual(calls, [])
        with patch.object(operator_gui.messagebox, "askyesno", return_value=True):
            app.recover_selected_claim()
        action = calls[0][0]
        self.assertEqual((action["id"], action["participant"], action["generation"]), (42, "agent-a", 3))
        self.assertTrue(calls[0][2]["recovering"])
        app.claim_current = {"participant": "replacement", "generation": 4, "state": "active"}
        app.retry_claim_recovery()
        self.assertEqual(calls[1][0], action)
        calls[1][1]({"id": 42, "released": True, "resolved": True})
        self.assertIsNone(app.claim_retry)
        self.assertIn("item resolved", app.status.set.call_args.args[0])

    def test_claim_page_rejects_wrong_or_unordered_targets(self):
        app = self.app()
        app.mode = "claims"
        app.claims_work_id = 42
        for result in (
            {"id": 43, "policy": "multiple", "history_complete": True, "claims": [], "next_after": None},
            {"id": 42, "policy": "multiple", "history_complete": True, "claims": [{"participant": "a", "generation": 2, "state": "active"}, {"participant": "b", "generation": 1, "state": "active"}], "next_after": None},
            {"id": 42, "policy": "single", "history_complete": True, "claims": [], "next_after": None},
        ):
            app.submit = lambda _operation, callback, value=result: callback(value)
            app.load_page(0)
            self.assertEqual(app.items, [])
            self.assertIsNone(app.claim_current)
            self.assertIn("Invalid claim page", app.status.set.call_args.args[0])

    def test_claim_page_paging_and_inactive_claim(self):
        app = self.app()
        app.mode = "claims"
        app.claims_work_id = 42
        calls = []
        def submit(operation, callback):
            calls.append(operation)
            if operation["after"] == 0:
                callback({"id": 42, "policy": "multiple", "history_complete": True,
                          "claims": [{"participant": "a", "generation": 2, "state": "completed", "result": "done"}], "next_after": 2})
            else:
                callback({"id": 42, "policy": "multiple", "history_complete": True, "claims": [], "next_after": None})
        app.submit = submit
        app.load_page(0)
        self.assertEqual(app.next_offset, 2)
        app.select()
        app.recover_selected_claim()
        self.assertEqual(len(calls), 1)
        app.next()
        self.assertEqual(calls[-1]["after"], 2)

    def test_claim_selection_change_during_confirmation_is_not_retargeted(self):
        app = self.app()
        app.mode = "claims"
        app.claims_work_id = 42
        app.root = Mock()
        app.claim_current = {"participant": "a", "generation": 1, "state": "active"}
        app.items = [app.claim_current, {"participant": "b", "generation": 2, "state": "active"}]
        app.submit = Mock()
        def change_selection(*_args, **_kwargs):
            app.listbox.curselection.return_value = (1,)
            return True
        with patch.object(operator_gui.messagebox, "askyesno", side_effect=change_selection):
            app.recover_selected_claim()
        self.assertIsNone(app.claim_retry)
        app.submit.assert_not_called()
        self.assertIn("Selection changed", app.status.set.call_args.args[0])

    def test_bad_claim_receipt_remains_unconfirmed(self):
        app = self.app()
        app.address = "unused"
        app.events = queue.Queue()
        client = Mock()
        client.call.return_value = {"id": 43, "released": True}
        operation = {"op": "recover_claim", "id": 42, "participant": "a", "generation": 1, "identity": "same"}
        class InlineThread:
            def __init__(self, target, daemon): self.target = target
            def start(self): self.target()
        with patch.object(operator_gui, "Client", return_value=client), patch.object(operator_gui.threading, "Thread", InlineThread):
            app.submit(operation, Mock(), recovering=True)
        _callback, result, error, _answering, _feedback, _replying, _sending, recovering, _policy_setting, _policy_reading, _project_updating = app.events.get_nowait()
        self.assertIsNone(result)
        self.assertIn("invalid claim recovery receipt", error)
        self.assertTrue(recovering)

    def test_policy_change_requires_read_confirmation_and_stable_view(self):
        app = self.app()
        app.mode = "policy"
        app.root = Mock()
        calls = []
        def submit(operation, callback, **flags):
            calls.append((operation, callback, flags))
            if operation["op"] == "get_work_policy":
                callback({"policy": "single"})
        app.submit = submit
        app.set_claim_policy("multiple")
        self.assertEqual(calls, [])
        app.read_claim_policy()
        self.assertEqual(app.policy_current, "single")
        with patch.object(operator_gui.messagebox, "askyesno", return_value=False):
            app.set_claim_policy("multiple")
        self.assertEqual(len(calls), 1)
        def changed(*_args, **_kwargs):
            app.policy_current = "multiple"
            return True
        with patch.object(operator_gui.messagebox, "askyesno", side_effect=changed):
            app.set_claim_policy("multiple")
        self.assertEqual(len(calls), 1)
        app.policy_current = "single"
        with patch.object(operator_gui.messagebox, "askyesno", return_value=True):
            app.set_claim_policy("multiple")
        self.assertEqual(calls[-1][0], {"op": "set_work_policy", "policy": "multiple"})
        self.assertTrue(calls[-1][2]["policy_setting"])
        calls[-1][1]({"policy": "multiple"})
        self.assertEqual(app.policy_current, "multiple")

    def test_unconfirmed_policy_read_does_not_release_lock(self):
        app = self.app()
        app.mode = "policy"
        app.root = Mock()
        app.policy_unknown = True
        app.submit = lambda operation, callback, **_flags: callback({"policy": "multiple"})
        app.read_claim_policy()
        self.assertTrue(app.policy_unknown)
        self.assertIn("earlier write may still complete", app.policy_label.set.call_args.args[0])
        with patch.object(operator_gui.messagebox, "askyesno", return_value=False):
            app.release_policy_lock()
        self.assertTrue(app.policy_unknown)
        with patch.object(operator_gui.messagebox, "askyesno", return_value=True):
            app.release_policy_lock()
        self.assertFalse(app.policy_unknown)
        self.assertIsNone(app.policy_current)
        self.assertIn("may still complete", app.status.set.call_args.args[0])

    def test_bad_policy_receipt_keeps_outcome_unconfirmed(self):
        app = self.app()
        app.mode = "policy"
        app.root = Mock()
        app.address = "unused"
        app.events = queue.Queue()
        client = Mock()
        client.call.return_value = {"policy": "single"}
        class InlineThread:
            def __init__(self, target, daemon): self.target = target
            def start(self): self.target()
        with patch.object(operator_gui, "Client", return_value=client), patch.object(operator_gui.threading, "Thread", InlineThread):
            app.submit({"op": "set_work_policy", "policy": "multiple"}, Mock(), policy_setting=True)
        app.process_events()
        self.assertTrue(app.policy_unknown)
        self.assertIsNone(app.policy_current)
        self.assertIn("unconfirmed", app.policy_label.set.call_args.args[0])

    def test_wrong_root_is_not_displayed(self):
        app = self.app()
        app.items = [{"id": 7}]
        app.submit = lambda _op, callback: callback({"messages": [{"id": 8}]})
        app.select()
        self.assertEqual(app.show_detail.call_args.args[0], "")
        self.assertIn("not returned", app.status.set.call_args.args[0])


if __name__ == "__main__":
    unittest.main()
