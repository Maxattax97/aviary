#!/usr/bin/env python3
"""Exercise the graphical reference client against an isolated local service."""
import sys
import time
import tkinter as tk
from pathlib import Path
from support import Service

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "examples"))
import operator_gui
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
        service.join_all("a")
        request_id = service.call({"op": "submit", "request": {"identity": "gui-request", "agent": "a", "question": "Proceed?", "context": "Review complete", "options": ["Wait", "Proceed"]}})["id"]
        root = tk.Tk()
        try:
            app = OperatorApp(root, service.address)
            wait(root, lambda: not app.busy and len(app.items) == 1)
            app.listbox.selection_set(0)
            root.update()
            app.select()
            assert "Review complete" in app.detail.get("1.0", "end")
            app.decision_reply_button.invoke()
            app.reply_text.insert("1.0", "Please clarify this decision")
            app.reply_button.invoke()
            assert "Proceed?" in app.decision_reply_review.get("1.0", "end")
            assert "Please clarify this decision" in app.decision_reply_review.get("1.0", "end")
            app.decision_reply_confirm.invoke()
            wait(root, lambda: not app.busy and app.reply_retry is None)
            replies = service.call({"op": "inbox", "participant": "a"})["messages"]
            linked = next(item for item in replies if item["message"]["body"] == "Please clarify this decision")
            assert service.call({"op": "get_followup", "id": linked["id"]})["source"]["id"] == request_id
            assert service.call({"op": "get", "id": request_id})["answer"] is None
            app.set_mode("decisions")
            wait(root, lambda: not app.busy and len(app.items) == 1)
            app.listbox.selection_set(0)
            app.select()
            app.answer()
            assert service.call({"op": "get", "id": request_id})["answer"] is None
            app.custom.insert(0, "Unsent alternative for later review")
            app.options.selection_set(1)
            app.answer_button.invoke()
            wait(root, lambda: not app.busy)
            assert "accepted" in app.status.get()
            assert service.call({"op": "get", "id": request_id})["answer"]["value"] == "Proceed"
            app.set_mode("drafts")
            assert len(app.items) == 1 and app.items[0]["id"] == request_id
            app.listbox.selection_set(0)
            app.select()
            assert "Unsent alternative for later review" in app.detail.get("1.0", "end")
            app.set_mode("decisions")
            wait(root, lambda: not app.busy)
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
            third = service.call({"op": "submit", "request": {"identity": "gui-lost", "agent": "a", "question": "Recover?", "options": ["Yes"]}})["id"]
            app.refresh()
            wait(root, lambda: not app.busy and len(app.items) == 1)
            app.listbox.selection_set(0)
            app.select()
            app.options.selection_set(0)
            real_client = operator_gui.Client
            class LostReceipt:
                def __init__(self, address):
                    self.inner = real_client(address)
                def call(self, operation):
                    result = self.inner.call(operation)
                    if operation["op"] == "answer":
                        raise RuntimeError("simulated lost receipt")
                    return result
                def close(self):
                    self.inner.close()
            operator_gui.Client = LostReceipt
            app.answer_button.invoke()
            wait(root, lambda: not app.busy)
            assert app.unknown_id == third and str(app.answer_button["state"]) == "disabled"
            assert service.call({"op": "get", "id": third})["answer"]["value"] == "Yes"
            app.check_button.invoke()
            wait(root, lambda: not app.busy)
            assert app.unknown_id is None and "Answer recorded" in app.status.get()
            assert "Yes" in app.detail.get("1.0", "end")
            operator_gui.Client = real_client
            fourth = service.call({"op": "submit", "request": {"identity": "gui-unsent", "agent": "a", "question": "Pending?", "options": ["Later"]}})["id"]
            app.refresh()
            wait(root, lambda: not app.busy and len(app.items) == 1)
            app.listbox.selection_set(0)
            app.select()
            app.options.selection_set(0)
            class Unsent(LostReceipt):
                def call(self, operation):
                    if operation["op"] == "answer":
                        raise RuntimeError("simulated interrupted send")
                    return self.inner.call(operation)
            operator_gui.Client = Unsent
            app.answer_button.invoke()
            wait(root, lambda: not app.busy)
            assert app.unknown_id == fourth
            app.check_button.invoke()
            wait(root, lambda: not app.busy)
            assert app.unknown_id == fourth and "earlier submission may still complete" in app.status.get()
            assert str(app.answer_button["state"]) == "disabled"
            assert service.call({"op": "get", "id": fourth})["answer"] is None
            original_ask = operator_gui.messagebox.askyesno
            operator_gui.messagebox.askyesno = lambda *args, **kwargs: True
            try:
                app.abandon_answer_button.invoke()
            finally:
                operator_gui.messagebox.askyesno = original_ask
            assert app.unknown_id is None and "earlier answer may still complete" in app.status.get()
            operator_gui.Client = real_client
            service.join_all("a")
            message_id = service.call({"op": "send_message", "message": {"identity": "gui-search-message", "channel": "all", "sender": "a", "target": {"kind": "participant", "name": "operator"}, "body": "Searchable graphical message", "context": "GUI work context", "expects_reply": True}})["id"]
            app.set_mode("messages")
            app.search_query.insert(0, "graphical message")
            app.search_button.invoke()
            wait(root, lambda: not app.busy and len(app.items) == 1)
            assert app.items[0]["id"] == message_id
            app.listbox.selection_set(0)
            app.select()
            wait(root, lambda: not app.busy and "Searchable graphical message" in app.detail.get("1.0", "end"))
            assert "GUI work context" in app.detail.get("1.0", "end")
            assert "does not mark it handled" in app.status.get()
            app.message_response_button.invoke()
            wait(root, lambda: not app.busy and "No response recorded" in app.detail.get("1.0", "end"))
            app.reply_text.insert("1.0", "Graphical response")
            app.reply_button.invoke()
            wait(root, lambda: not app.busy and app.reply_retry is None)
            response = service.call({"op": "get_message_response", "id": message_id})["response"]
            assert response["message"]["body"] == "Graphical response"
            assert "does not mark" in app.status.get()
            app.listbox.selection_set(0)
            app.select()
            wait(root, lambda: not app.busy and app.inspected_message_id == message_id)
            app.message_response_button.invoke()
            wait(root, lambda: not app.busy and "Graphical response" in app.detail.get("1.0", "end"))
            app.receipts_button.invoke()
            wait(root, lambda: not app.busy and len(app.items) == 1)
            assert app.items[0] == {"participant": "operator", "state": "unacknowledged"}
            assert "does not establish a delivery failure" in app.detail.get("1.0", "end")
            service.call({"op": "set_message_state", "id": message_id, "participant": "operator", "state": "handled"})
            app.refresh()
            wait(root, lambda: not app.busy and app.items and app.items[0]["state"] == "handled")
            app.set_mode("messages")
            wait(root, lambda: not app.busy)
            for number in (1, 2):
                service.call({"op": "send_message", "message": {"identity": f"gui-draft-{number}", "channel": "all", "sender": "a", "target": {"kind": "participant", "name": "operator"}, "body": f"Draft switching request {number}", "expects_reply": True}})
            app.search_query.delete(0, "end")
            app.search_query.insert(0, "Draft switching request")
            app.search_button.invoke()
            wait(root, lambda: not app.busy and len(app.items) == 2)
            app.listbox.selection_clear(0, "end")
            app.listbox.selection_set(0)
            app.select()
            wait(root, lambda: not app.busy and app.message_current is not None)
            app.reply_text.insert("1.0", "Unsent exact reply")
            app.listbox.selection_clear(0, "end")
            app.listbox.selection_set(1)
            app.select()
            wait(root, lambda: not app.busy and app.message_current is not None)
            app.listbox.selection_clear(0, "end")
            app.listbox.selection_set(0)
            app.select()
            wait(root, lambda: not app.busy and app.message_current is not None)
            assert app.reply_text.get("1.0", "end-1c") == "Unsent exact reply"
            app.set_mode("compose")
            app.compose_text.insert("1.0", "Graphical group instruction")
            app.compose_send_button.invoke()
            wait(root, lambda: not app.busy and app.compose_retry is None)
            agent_inbox = service.call({"op": "inbox", "participant": "a"})["messages"]
            assert any(item["message"]["body"] == "Graphical group instruction" and item["message"]["target"]["kind"] == "group" for item in agent_inbox)
            app.compose_recipient.insert(0, "a")
            app.compose_text.insert("1.0", "Graphical direct instruction")
            app.compose_send_button.invoke()
            wait(root, lambda: not app.busy and app.compose_retry is None)
            agent_inbox = service.call({"op": "inbox", "participant": "a"})["messages"]
            assert any(item["message"]["body"] == "Graphical direct instruction" and item["message"]["target"] == {"kind": "participant", "name": "a"} for item in agent_inbox)
            project = {"op": "create_project", "id": "gui-project", "description": "Graphical project", "status": "blocked", "priority": 3}
            app.set_mode("projects")
            wait(root, lambda: not app.busy)
            app.project_create_button.invoke()
            app.project_create_id.insert(0, project["id"])
            app.project_create_description.insert("1.0", project["description"])
            app.project_create_status.set(project["status"])
            app.project_create_priority.set(str(project["priority"]))
            app.project_create_prepare.invoke()
            assert "gui-project" in app.project_create_review.get("1.0", "end")
            app.project_create_confirm.invoke()
            wait(root, lambda: not app.busy and not app.project_create_valid)
            associate_id = service.call({"op": "submit", "request": {"identity": "gui-association", "agent": "a", "question": "Associate this decision?", "options": ["yes"]}})["id"]
            app.set_mode("decisions")
            wait(root, lambda: not app.busy and len(app.items) == 1)
            app.listbox.selection_set(0)
            app.select()
            app.association_button.invoke()
            app.association_target.insert(0, "gui-project")
            app.association_prepare.invoke()
            assert "Associate this decision?" in app.association_review.get("1.0", "end")
            app.association_confirm.invoke()
            wait(root, lambda: not app.busy and not app.association_valid)
            app.set_mode("decisions")
            wait(root, lambda: not app.busy and len(app.items) == 1)
            assert app.items[0]["project_id"] == "gui-project"
            app.listbox.selection_set(0)
            app.select()
            app.association_button.invoke()
            app.association_target.delete(0, "end")
            app.association_prepare.invoke()
            app.association_confirm.invoke()
            wait(root, lambda: not app.busy and not app.association_valid)
            service.call({"op": "answer", "id": associate_id, "index": 0})
            report = service.call({"op": "report_project_work", "identity": "gui-project-report", "project_id": "gui-project", "owners": ["a"], "author": "a", "update": "Waiting for approval", "result": "Artifact: result.tar"})
            project_decision = service.call({"op": "submit_project_decision", "project_id": "gui-project", "request": {"identity": "gui-project-decision", "agent": "a", "question": "Approve project?", "options": ["yes"]}})["id"]
            app.set_mode("projects")
            wait(root, lambda: not app.busy and len(app.items) == 1)
            app.listbox.selection_set(0)
            app.select()
            assert "Waiting for approval" in app.detail.get("1.0", "end")
            app.project_blocked_button.invoke()
            wait(root, lambda: not app.busy and len(app.items) == 1)
            assert app.items[0]["id"] == "gui-project" and app.items[0]["status"] == "blocked"
            app.project_blocked_button.invoke()
            wait(root, lambda: not app.busy and len(app.items) == 1)
            app.listbox.selection_set(0)
            app.select()
            assert "selected: fresh" in app.project_freshness.get()
            app.stale_after = 1
            wait(root, lambda: "selected: stale" in app.project_freshness.get())
            app.project_attention_button.invoke()
            wait(root, lambda: not app.busy and len(app.items) == 1)
            assert app.items[0]["id"] == "gui-project"
            assert "Stale or unknown" in app.list_title.get()
            app.project_attention_button.invoke()
            wait(root, lambda: not app.busy and len(app.items) == 1)
            app.listbox.selection_set(0)
            app.select()
            app.stale_after = 3600
            assert "Artifact: result.tar" in app.detail.get("1.0", "end")
            app.project_edit_button.invoke()
            app.project_edit_status.set("in_progress")
            app.project_prepare_button.invoke()
            assert '"blocked"' in app.project_edit_review.get("1.0", "end")
            assert '"in_progress"' in app.project_edit_review.get("1.0", "end")
            app.project_confirm_button.invoke()
            wait(root, lambda: not app.busy and not app.project_edit_valid)
            app.set_mode("projects")
            wait(root, lambda: not app.busy and len(app.items) == 1)
            assert app.items[0]["status"] == "in_progress"
            app.listbox.selection_set(0)
            app.select()
            app.project_reply_update_button.invoke()
            app.reply_text.insert("1.0", "Project report response")
            app.reply_button.invoke()
            wait(root, lambda: not app.busy and app.reply_retry is None)
            messages = service.call({"op": "inbox", "participant": "a"})["messages"]
            reply = next(item for item in messages if item["message"]["body"] == "Project report response")
            source = service.call({"op": "get_followup", "id": reply["id"]})["source"]
            assert source["kind"] == "project_report" and source["id"] == report["id"]
            app.project_decision_button.invoke()
            wait(root, lambda: not app.busy and app.current is not None)
            assert app.current["id"] == project_decision
            app.options.selection_set(0)
            app.answer_button.invoke()
            wait(root, lambda: not app.busy)
            assert service.call({"op": "get", "id": project_decision})["answer"]["value"] == "yes"
            service.call(dict(project, op="update_project", status="completed"))
            app.project_toggle.invoke()
            wait(root, lambda: not app.busy and len(app.items) == 1)
            app.listbox.selection_set(0)
            app.select()
            assert "Artifact: result.tar" in app.detail.get("1.0", "end")
            app.project_search_entry.insert(0, "GUI-PROJECT")
            app.project_search_button.invoke()
            wait(root, lambda: not app.busy and len(app.items) == 1)
            assert app.items[0]["id"] == "gui-project"
            app.project_search_entry.delete(0, "end")
            app.project_search_entry.insert(0, "not found")
            app.project_search_button.invoke()
            wait(root, lambda: not app.busy and not app.items)
            service.join_all("b")
            service.call({"op": "report_agent_status", "identity": "gui-agent-status", "agent": "a", "status": "Building release"})
            app.set_mode("agents")
            wait(root, lambda: not app.busy and len(app.items) >= 2)
            names = [item["agent"] for item in app.items]
            agent_index = names.index("a")
            unknown_index = names.index("b")
            assert "Building release" in app.listbox.get(agent_index)
            assert "unknown" in app.listbox.get(unknown_index)
            app.listbox.selection_set(agent_index)
            app.select()
            assert "Building release" in app.detail.get("1.0", "end")
            assert "not presence or health" in app.agent_age.get()
            app.set_mode("work")
            wait(root, lambda: not app.busy)
            app.work_policy_button.invoke()
            wait(root, lambda: not app.busy and app.policy_current == "single")
            old_confirm = operator_gui.messagebox.askyesno
            operator_gui.messagebox.askyesno = lambda *args, **kwargs: True
            try:
                app.policy_multiple_button.invoke()
            finally:
                operator_gui.messagebox.askyesno = old_confirm
            wait(root, lambda: not app.busy and app.policy_current == "multiple")
            assert service.call({"op": "get_work_policy"})["policy"] == "multiple"
            shared_id = service.call({"op": "submit_work", "work": {"identity": "gui-shared", "body": "Shared GUI work"}})["id"]
            claim_a = service.call({"op": "claim_work", "id": shared_id, "participant": "a", "identity": "gui-claim-a"})
            claim_b = service.call({"op": "claim_work", "id": shared_id, "participant": "b", "identity": "gui-claim-b"})
            work_decision = service.call({"op": "submit", "request": {"identity": "gui-work-decision", "agent": "a", "question": "Unblock work?", "options": ["yes"]}})["id"]
            service.call({"op": "report_shared_work", "identity": "gui-shared-report", "id": shared_id, "owners": ["a"], "status": "blocked", "update": "Waiting on decision", "decision_id": work_decision})
            service.call({"op": "report_independent_work", "identity": "gui-independent", "work_key": "gui-task", "description": "Standalone GUI task", "owners": ["a"], "status": "completed", "update": "Artifact: gui.txt"})
            app.set_mode("work")
            wait(root, lambda: not app.busy and len(app.items) == 1)
            app.listbox.selection_set(0)
            app.select()
            assert "Waiting on decision" in app.detail.get("1.0", "end")
            app.work_state_button.invoke()
            wait(root, lambda: not app.busy and len(app.items) == 1)
            assert app.items[0]["id"] == shared_id and app.items[0]["status"] == "blocked"
            app.work_state_button.invoke()
            wait(root, lambda: not app.busy and len(app.items) == 1)
            app.listbox.selection_set(0)
            app.select()
            app.stale_after = 1
            wait(root, lambda: "selected: stale" in app.work_freshness.get())
            app.work_attention_button.invoke()
            wait(root, lambda: not app.busy and len(app.items) == 1)
            assert app.items[0]["id"] == shared_id
            app.work_attention_button.invoke()
            wait(root, lambda: not app.busy and len(app.items) == 1)
            app.listbox.selection_set(0)
            app.select()
            app.stale_after = 3600
            app.work_claims_button.invoke()
            wait(root, lambda: not app.busy and len(app.items) == 2)
            app.listbox.selection_set(0)
            app.select()
            assert app.claim_current["generation"] == claim_a["generation"]
            old_confirm = operator_gui.messagebox.askyesno
            operator_gui.messagebox.askyesno = lambda *args, **kwargs: True
            try:
                app.recover_claim_button.invoke()
            finally:
                operator_gui.messagebox.askyesno = old_confirm
            wait(root, lambda: not app.busy and app.claim_retry is None)
            claims = service.call({"op": "work_claims_page", "id": shared_id})["claims"]
            assert next(item for item in claims if item["generation"] == claim_a["generation"])["state"] == "recovered"
            assert next(item for item in claims if item["generation"] == claim_b["generation"])["state"] == "active"
            app.set_mode("work")
            wait(root, lambda: not app.busy and len(app.items) == 1)
            app.listbox.selection_set(0)
            app.select()
            app.work_decision_button.invoke()
            wait(root, lambda: not app.busy and app.current is not None)
            assert app.current["id"] == work_decision
            app.work_kind_button.invoke()
            wait(root, lambda: not app.busy)
            app.work_completed_button.invoke()
            wait(root, lambda: not app.busy and len(app.items) == 1)
            app.listbox.selection_set(0)
            app.select()
            assert "Artifact: gui.txt" in app.detail.get("1.0", "end")
            before = service.call({"op": "inbox", "participant": "a"})["messages"]
            app.work_submit_button.invoke()
            assert app.mode == "compose_work"
            app.shared_compose_text.insert("1.0", "Graphical shared submission")
            app.shared_submit_button.invoke()
            wait(root, lambda: not app.busy and app.compose_retry is None)
            queue = service.call({"op": "work_page"})["items"]
            assert any(item["preview"] == "Graphical shared submission" for item in queue)
            after = service.call({"op": "inbox", "participant": "a"})["messages"]
            assert len(after) == len(before)
        finally:
            root.destroy()
    print("Graphical reference: list, context, explicit answer and refresh passed")


if __name__ == "__main__":
    main()
