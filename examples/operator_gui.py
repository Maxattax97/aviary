#!/usr/bin/env python3
"""Small graphical reference client for Aviary's provisional trusted-network API."""
import argparse
from datetime import datetime
import json
import queue
import threading
import time
import tkinter as tk
import uuid
from tkinter import messagebox, ttk

from operator_client import Client, MAX_REQUEST


def report_age(reported_at, now):
    limit = (1 << 63) - 1
    if (type(reported_at) is not int or type(now) is not int or now < 0 or now > limit
            or reported_at < -limit - 1 or reported_at > limit or reported_at > now):
        return None
    age = now - reported_at
    return age if age <= limit else None


def report_time(reported_at):
    if type(reported_at) is not int:
        return "unknown"
    try:
        return datetime.fromtimestamp(reported_at).astimezone().isoformat(timespec="seconds")
    except (OverflowError, OSError, ValueError):
        return "unknown"


def project_freshness(reported_at, now, stale_after):
    """Classify report age; a recent report is not proof of health."""
    age = report_age(reported_at, now)
    if age is None:
        return "unknown"
    return "stale" if age >= stale_after else "fresh"


def positive_seconds(value):
    seconds = int(value)
    if seconds <= 0:
        raise argparse.ArgumentTypeError("stale threshold must be positive")
    return seconds


def project_detail(project):
    """Describe retained project state without inferring health or delivery."""
    owners = project.get("owners")
    return "\n\n".join([
        f'Project: {project["id"]}', f'Description: {project["description"]}',
        f'State: {project["status"]} · priority {project["priority"]}',
        f'Owners: {", ".join(owners) if owners is not None else "unknown"}',
        f'Latest update: {project.get("latest_update") if project.get("latest_update") is not None else "unreported"}',
        f'Update author: {project.get("report_author") if project.get("report_author") is not None else "unknown"}',
        f'Update report ID: {project.get("latest_report_id") if project.get("latest_report_id") is not None else "unknown"}',
        f'Reported at (Unix seconds): {project.get("reported_at") if project.get("reported_at") is not None else "unknown"}',
        f'Final result: {project.get("final_result") if project.get("final_result") is not None else "unreported"}',
        f'Result author: {project.get("result_author") if project.get("result_author") is not None else "unknown"}',
        f'Result report ID: {project.get("final_report_id") if project.get("final_report_id") is not None else "unknown"}',
        f'Pending decision: {project.get("pending_decision") if project.get("pending_decision") is not None else "none reported"}',
        f'Associated decisions: {project.get("decision_count", "unknown")}',
    ])


def work_detail(item, independent):
    owners = item.get("owners")
    key = item.get("work_key") if independent else item.get("id")
    description = item.get("description") if independent else item.get("body")
    return "\n\n".join([
        f'{"Independent work" if independent else "Shared work"}: {key}',
        f'Description: {description if description is not None else "unknown"}',
        f'Owners: {", ".join(owners) if owners is not None else "unknown"}',
        f'Status: {item.get("status") if item.get("status") is not None else "unknown"}',
        f'Latest update or result: {item.get("update") if item.get("update") is not None else "unreported"}',
        f'Reported time: {report_time(item.get("reported_at"))}',
        f'Pending decision: {item.get("pending_decision") if item.get("pending_decision") is not None else "none reported"}',
    ])


class OperatorApp:
    def __init__(self, root, address, stale_after=3600):
        self.root, self.address = root, address
        self.stale_after = stale_after
        self.events = queue.Queue()
        self.items = []
        self.mode = "decisions"
        self.current = None
        self.answer_drafts = {}
        self.offset = 0
        self.next_offset = None
        self.busy = False
        self.unknown_id = None
        self.feedback_retry = None
        self.reply_retry = None
        self.compose_retry = None
        self.claim_retry = None
        self.claim_current = None
        self.claims_work_id = None
        self.claims_work_description = ""
        self.policy_current = None
        self.policy_unknown = False
        self.message_current = None
        self.inspected_message_id = None
        self.inspected_message_expects_reply = False
        self.inspected_message_detail = ""
        self.receipts_message_id = None
        self.reply_drafts = {}
        self.decision_reply_operation = None
        self.project_current = None
        self.project_edit_id = None
        self.project_edit_expected = None
        self.project_edit_operation = None
        self.project_edit_valid = False
        self.project_update_unknown = False
        self.project_edit_drafts = {}
        self.project_create_operation = None
        self.project_create_valid = True
        self.association_valid = False
        self.association_operation = None
        self.association_expected = None
        self.association_decision = None
        self.agent_current = None
        self.agent_page_loaded = False
        self.work_current = None
        self.work_independent = False
        self.work_completed = False
        self.attention_work = False
        self.attention_work_state = False
        self.attention_work_as_of = None
        self.work_page_loaded = False
        self.show_completed_projects = False
        self.attention_projects = False
        self.blocked_projects = False
        self.attention_as_of = None
        self.project_page_loaded = False
        self.project_query = ""
        self.source_current = None
        root.title("Aviary reference operator")
        root.geometry("850x600")
        outer = ttk.Frame(root, padding=10)
        outer.pack(fill="both", expand=True)
        toolbar = ttk.Frame(outer)
        toolbar.pack(fill="x")
        secondary_toolbar = ttk.Frame(outer)
        secondary_toolbar.pack(fill="x")
        self.decisions_button = ttk.Button(toolbar, text="Decisions", command=lambda: self.set_mode("decisions"))
        self.decisions_button.pack(side="left")
        self.waiting_button = ttk.Button(secondary_toolbar, text="Awaiting replies", command=lambda: self.set_mode("waiting"))
        self.waiting_button.pack(side="left")
        self.failures_button = ttk.Button(secondary_toolbar, text="Delivery failures", command=lambda: self.set_mode("failures"))
        self.failures_button.pack(side="left")
        self.drafts_button = ttk.Button(toolbar, text="Drafts", command=lambda: self.set_mode("drafts"))
        self.drafts_button.pack(side="left")
        self.agents_button = ttk.Button(toolbar, text="Agents", command=lambda: self.set_mode("agents"))
        self.agents_button.pack(side="left")
        self.work_button = ttk.Button(toolbar, text="Work", command=lambda: self.set_mode("work"))
        self.work_button.pack(side="left")
        self.projects_button = ttk.Button(toolbar, text="Projects", command=lambda: self.set_mode("projects"))
        self.projects_button.pack(side="left")
        self.compose_button = ttk.Button(toolbar, text="Compose", command=lambda: self.set_mode("compose"))
        self.compose_button.pack(side="left")
        self.messages_button = ttk.Button(toolbar, text="Find messages", command=lambda: self.set_mode("messages"))
        self.messages_button.pack(side="left")
        self.sources_button = ttk.Button(toolbar, text="Sources", command=lambda: self.set_mode("sources"))
        self.sources_button.pack(side="left")
        self.refresh_button = ttk.Button(secondary_toolbar, text="Refresh", command=self.refresh)
        self.refresh_button.pack(side="left")
        self.previous_button = ttk.Button(secondary_toolbar, text="First page", command=self.previous)
        self.previous_button.pack(side="left")
        self.next_button = ttk.Button(secondary_toolbar, text="Next page", command=self.next)
        self.next_button.pack(side="left")
        self.message_response_button = ttk.Button(secondary_toolbar, text="Check message response", command=self.check_message_response)
        self.message_response_button.pack(side="left")
        self.receipts_button = ttk.Button(secondary_toolbar, text="Inspect message recipients", command=self.open_message_receipts)
        self.receipts_button.pack(side="left")
        self.status = tk.StringVar(value="Loading pending decisions")
        ttk.Label(outer, textvariable=self.status).pack(fill="x")
        self.search_frame = ttk.Frame(outer)
        ttk.Label(self.search_frame, text="Message text, sender or context:").pack(side="left")
        self.search_query = ttk.Entry(self.search_frame)
        self.search_query.pack(side="left", fill="x", expand=True)
        self.search_button = ttk.Button(self.search_frame, text="Search", command=self.search_messages)
        self.search_button.pack(side="left")
        self.message_query = ""
        self.work_frame = ttk.Frame(outer)
        work_modes = ttk.Frame(self.work_frame)
        work_modes.pack(fill="x")
        work_actions = ttk.Frame(self.work_frame)
        work_actions.pack(fill="x")
        self.work_kind_button = ttk.Button(work_modes, text="Show independent work", command=self.toggle_work_kind)
        self.work_kind_button.pack(side="left")
        self.work_completed_button = ttk.Button(work_modes, text="Show completed work", command=self.toggle_completed_work)
        self.work_completed_button.pack(side="left")
        self.work_attention_button = ttk.Button(work_modes, text="Stale/unknown age", command=self.toggle_attention_work)
        self.work_attention_button.pack(side="left")
        self.work_state_button = ttk.Button(work_modes, text="Blocked/unknown state", command=self.toggle_work_state)
        self.work_state_button.pack(side="left")
        self.work_decision_button = ttk.Button(work_actions, text="Open linked decision", command=self.open_work_decision)
        self.work_decision_button.pack(side="left")
        self.work_claims_button = ttk.Button(work_actions, text="Inspect claims", command=self.open_work_claims)
        self.work_claims_button.pack(side="left")
        self.work_submit_button = ttk.Button(work_actions, text="Submit shared work", command=lambda: self.set_mode("compose_work"))
        self.work_submit_button.pack(side="left")
        self.work_policy_button = ttk.Button(work_modes, text="Claim policy", command=lambda: self.set_mode("policy"))
        self.work_policy_button.pack(side="left")
        self.policy_frame = ttk.Frame(outer)
        self.policy_label = tk.StringVar(value="Claim policy unavailable")
        ttk.Label(self.policy_frame, textvariable=self.policy_label).pack(anchor="w")
        ttk.Label(self.policy_frame, text="Changes affect new shared work only; existing items keep their policy.").pack(anchor="w")
        policy_actions = ttk.Frame(self.policy_frame)
        policy_actions.pack(fill="x")
        self.policy_single_button = ttk.Button(policy_actions, text="Use single claimant", command=lambda: self.set_claim_policy("single"))
        self.policy_single_button.pack(side="left")
        self.policy_multiple_button = ttk.Button(policy_actions, text="Use multiple claimants", command=lambda: self.set_claim_policy("multiple"))
        self.policy_multiple_button.pack(side="left")
        self.policy_check_button = ttk.Button(policy_actions, text="Check current policy", command=self.read_claim_policy)
        self.policy_check_button.pack(side="left")
        self.policy_release_button = ttk.Button(policy_actions, text="Release uncertain lock", command=self.release_policy_lock)
        self.policy_release_button.pack(side="left")
        self.claim_frame = ttk.Frame(outer)
        self.recover_claim_button = ttk.Button(self.claim_frame, text="Recover selected claim", command=self.recover_selected_claim)
        self.recover_claim_button.pack(side="left")
        self.retry_claim_button = ttk.Button(self.claim_frame, text="Retry unchanged", command=self.retry_claim_recovery)
        self.retry_claim_button.pack(side="left")
        self.discard_claim_button = ttk.Button(self.claim_frame, text="Discard retry", command=self.discard_claim_retry)
        self.discard_claim_button.pack(side="left")
        self.work_freshness = tk.StringVar(value="")
        self.work_freshness_label = ttk.Label(outer, textvariable=self.work_freshness)
        self.draft_frame = ttk.Frame(outer)
        self.discard_answer_draft_button = ttk.Button(self.draft_frame, text="Discard selected draft", command=self.discard_answer_draft)
        self.discard_answer_draft_button.pack(side="left")
        self.project_search_row = ttk.Frame(outer)
        ttk.Label(self.project_search_row, text="Project name or ID:").pack(side="left")
        self.project_search_entry = ttk.Entry(self.project_search_row)
        self.project_search_entry.pack(side="left", fill="x", expand=True)
        self.project_search_button = ttk.Button(self.project_search_row, text="Find projects", command=self.search_projects)
        self.project_search_button.pack(side="left")
        self.project_clear_button = ttk.Button(self.project_search_row, text="Clear", command=self.clear_project_search)
        self.project_clear_button.pack(side="left")
        self.project_attention_button = ttk.Button(self.project_search_row, text="Stale or unknown", command=self.toggle_attention_projects)
        self.project_attention_button.pack(side="left")
        self.project_blocked_button = ttk.Button(self.project_search_row, text="Blocked", command=self.toggle_blocked_projects)
        self.project_blocked_button.pack(side="left")
        self.agent_age = tk.StringVar(value="")
        self.agent_age_label = ttk.Label(outer, textvariable=self.agent_age)
        self.project_freshness = tk.StringVar(value="")
        self.project_freshness_label = ttk.Label(outer, textvariable=self.project_freshness)
        self.project_frame = ttk.Frame(outer)
        self.project_toggle = ttk.Button(self.project_frame, text="Show completed projects", command=self.toggle_projects)
        self.project_toggle.pack(side="left")
        self.project_decision_button = ttk.Button(self.project_frame, text="Open linked decision", command=self.open_project_decision)
        self.project_decision_button.pack(side="left")
        self.project_create_button = ttk.Button(self.project_frame, text="New project", command=self.begin_project_create)
        self.project_create_button.pack(side="left")
        self.project_edit_button = ttk.Button(self.project_frame, text="Edit project", command=self.begin_project_edit)
        self.project_edit_button.pack(side="left")
        self.project_reply_update_button = ttk.Button(self.project_frame, text="Reply to update", command=lambda: self.start_project_reply(False))
        self.project_reply_update_button.pack(side="left")
        self.project_reply_result_button = ttk.Button(self.project_frame, text="Reply to result", command=lambda: self.start_project_reply(True))
        self.project_reply_result_button.pack(side="left")
        self.project_edit_frame = ttk.Frame(outer)
        self.project_edit_header = tk.StringVar(value="Project editor")
        ttk.Label(self.project_edit_frame, textvariable=self.project_edit_header).pack(anchor="w")
        ttk.Label(self.project_edit_frame, text="Description").pack(anchor="w")
        self.project_edit_description = tk.Text(self.project_edit_frame, height=4, wrap="word")
        self.project_edit_description.pack(fill="x")
        project_fields = ttk.Frame(self.project_edit_frame)
        project_fields.pack(fill="x")
        ttk.Label(project_fields, text="Status:").pack(side="left")
        self.project_edit_status = ttk.Combobox(project_fields, values=("in_progress", "blocked", "completed"), state="readonly")
        self.project_edit_status.pack(side="left")
        ttk.Label(project_fields, text="Priority (0–5):").pack(side="left")
        self.project_edit_priority = ttk.Combobox(project_fields, values=tuple(str(n) for n in range(6)), state="readonly")
        self.project_edit_priority.pack(side="left")
        ttk.Label(self.project_edit_frame, text="Full before/after review (scroll before confirming)").pack(anchor="w")
        project_review = ttk.Frame(self.project_edit_frame)
        project_review.pack(fill="both", expand=True)
        self.project_edit_review = tk.Text(project_review, height=8, wrap="word", state="disabled")
        project_scroll = ttk.Scrollbar(project_review, orient="vertical", command=self.project_edit_review.yview)
        self.project_edit_review.configure(yscrollcommand=project_scroll.set)
        project_scroll.pack(side="right", fill="y")
        self.project_edit_review.pack(side="left", fill="both", expand=True)
        project_actions = ttk.Frame(self.project_edit_frame)
        project_actions.pack(fill="x")
        self.project_prepare_button = ttk.Button(project_actions, text="Review update", command=self.prepare_project_update)
        self.project_prepare_button.pack(side="left")
        self.project_confirm_button = ttk.Button(project_actions, text="Confirm update", command=self.confirm_project_update)
        self.project_confirm_button.pack(side="left")
        self.project_reedit_button = ttk.Button(project_actions, text="Edit again", command=self.reedit_project_update)
        self.project_reedit_button.pack(side="left")
        self.project_release_button = ttk.Button(project_actions, text="Release uncertain lock", command=self.release_project_update_lock)
        self.project_release_button.pack(side="left")
        self.project_create_frame = ttk.Frame(outer)
        ttk.Label(self.project_create_frame, text="New project — choose a stable ID").pack(anchor="w")
        ttk.Label(self.project_create_frame, text="Project ID (up to 128 UTF-8 bytes)").pack(anchor="w")
        self.project_create_id = ttk.Entry(self.project_create_frame)
        self.project_create_id.pack(fill="x")
        ttk.Label(self.project_create_frame, text="Description").pack(anchor="w")
        self.project_create_description = tk.Text(self.project_create_frame, height=4, wrap="word")
        self.project_create_description.pack(fill="x")
        create_fields = ttk.Frame(self.project_create_frame)
        create_fields.pack(fill="x")
        ttk.Label(create_fields, text="Status:").pack(side="left")
        self.project_create_status = ttk.Combobox(create_fields, values=("in_progress", "blocked", "completed"), state="readonly")
        self.project_create_status.set("in_progress")
        self.project_create_status.pack(side="left")
        ttk.Label(create_fields, text="Priority (0–5):").pack(side="left")
        self.project_create_priority = ttk.Combobox(create_fields, values=tuple(str(n) for n in range(6)), state="readonly")
        self.project_create_priority.set("0")
        self.project_create_priority.pack(side="left")
        ttk.Label(self.project_create_frame, text="Full project review (scroll before confirming)").pack(anchor="w")
        create_review = ttk.Frame(self.project_create_frame)
        create_review.pack(fill="both", expand=True)
        self.project_create_review = tk.Text(create_review, height=8, wrap="word", state="disabled")
        create_scroll = ttk.Scrollbar(create_review, orient="vertical", command=self.project_create_review.yview)
        self.project_create_review.configure(yscrollcommand=create_scroll.set)
        create_scroll.pack(side="right", fill="y")
        self.project_create_review.pack(side="left", fill="both", expand=True)
        create_actions = ttk.Frame(self.project_create_frame)
        create_actions.pack(fill="x")
        self.project_create_prepare = ttk.Button(create_actions, text="Review project", command=self.prepare_project_create)
        self.project_create_prepare.pack(side="left")
        self.project_create_confirm = ttk.Button(create_actions, text="Create project", command=self.confirm_project_create)
        self.project_create_confirm.pack(side="left")
        self.project_create_reedit = ttk.Button(create_actions, text="Edit again", command=self.reedit_project_create)
        self.project_create_reedit.pack(side="left")
        self.project_create_release = ttk.Button(create_actions, text="Release uncertain lock", command=self.release_project_create_lock)
        self.project_create_release.pack(side="left")
        self.association_frame = ttk.Frame(outer)
        self.association_header = tk.StringVar(value="Decision project")
        ttk.Label(self.association_frame, textvariable=self.association_header, wraplength=750).pack(anchor="w")
        ttk.Label(self.association_frame, text="New project ID; leave empty to remove the association").pack(anchor="w")
        self.association_target = ttk.Entry(self.association_frame)
        self.association_target.pack(fill="x")
        ttk.Label(self.association_frame, text="Decision ID, question and change review (scroll before confirming)").pack(anchor="w")
        association_review = ttk.Frame(self.association_frame)
        association_review.pack(fill="both", expand=True)
        self.association_review = tk.Text(association_review, height=10, wrap="word", state="disabled")
        association_scroll = ttk.Scrollbar(association_review, orient="vertical", command=self.association_review.yview)
        self.association_review.configure(yscrollcommand=association_scroll.set)
        association_scroll.pack(side="right", fill="y")
        self.association_review.pack(side="left", fill="both", expand=True)
        association_actions = ttk.Frame(self.association_frame)
        association_actions.pack(fill="x")
        self.association_prepare = ttk.Button(association_actions, text="Review association", command=self.prepare_association)
        self.association_prepare.pack(side="left")
        self.association_confirm = ttk.Button(association_actions, text="Confirm change", command=self.confirm_association)
        self.association_confirm.pack(side="left")
        self.association_reedit = ttk.Button(association_actions, text="Edit again", command=self.reedit_association)
        self.association_reedit.pack(side="left")
        self.association_release = ttk.Button(association_actions, text="Release uncertain lock", command=self.release_association_lock)
        self.association_release.pack(side="left")
        self.decision_reply_review_frame = ttk.Frame(outer)
        ttk.Label(self.decision_reply_review_frame, text="Review linked decision reply; sending does not resolve the decision").pack(anchor="w")
        review_area = ttk.Frame(self.decision_reply_review_frame)
        review_area.pack(fill="both", expand=True)
        self.decision_reply_review = tk.Text(review_area, height=12, wrap="word", state="disabled")
        review_scroll = ttk.Scrollbar(review_area, orient="vertical", command=self.decision_reply_review.yview)
        self.decision_reply_review.configure(yscrollcommand=review_scroll.set)
        review_scroll.pack(side="right", fill="y")
        self.decision_reply_review.pack(side="left", fill="both", expand=True)
        review_actions = ttk.Frame(self.decision_reply_review_frame)
        review_actions.pack(fill="x")
        self.decision_reply_confirm = ttk.Button(review_actions, text="Confirm reply", command=self.confirm_decision_reply)
        self.decision_reply_confirm.pack(side="left")
        self.decision_reply_edit = ttk.Button(review_actions, text="Edit again", command=self.reedit_decision_reply)
        self.decision_reply_edit.pack(side="left")
        self.decision_reply_retry_button = ttk.Button(review_actions, text="Retry unchanged", command=self.retry_message_reply)
        self.decision_reply_retry_button.pack(side="left")
        self.decision_reply_discard_button = ttk.Button(review_actions, text="Discard retry", command=self.discard_message_reply)
        self.decision_reply_discard_button.pack(side="left")
        self.compose_frame = ttk.Frame(outer)
        ttk.Label(self.compose_frame, text="New instruction — operator sender").pack(anchor="w")
        route = ttk.Frame(self.compose_frame)
        route.pack(fill="x")
        ttk.Label(route, text="Channel:").pack(side="left")
        self.compose_channel = ttk.Entry(route)
        self.compose_channel.insert(0, "all")
        self.compose_channel.pack(side="left", fill="x", expand=True)
        ttk.Label(route, text="Recipient (blank = group):").pack(side="left")
        self.compose_recipient = ttk.Entry(route)
        self.compose_recipient.pack(side="left", fill="x", expand=True)
        ttk.Label(self.compose_frame, text="Message text").pack(anchor="w")
        self.compose_text = tk.Text(self.compose_frame, height=8, wrap="word")
        self.compose_text.pack(fill="both", expand=True)
        compose_actions = ttk.Frame(self.compose_frame)
        compose_actions.pack(fill="x")
        self.compose_send_button = ttk.Button(compose_actions, text="Send instruction", command=self.send_instruction)
        self.compose_send_button.pack(side="left")
        self.compose_retry_button = ttk.Button(compose_actions, text="Retry unchanged", command=self.retry_instruction)
        self.compose_retry_button.pack(side="left")
        self.compose_discard_button = ttk.Button(compose_actions, text="Discard retry", command=self.discard_instruction_retry)
        self.compose_discard_button.pack(side="left")
        self.shared_compose_frame = ttk.Frame(outer)
        ttk.Label(self.shared_compose_frame, text="New shared work — queued for claim; does not send a group message").pack(anchor="w")
        ttk.Label(self.shared_compose_frame, text="The service applies its configured claim policy to this new item.").pack(anchor="w")
        self.shared_compose_text = tk.Text(self.shared_compose_frame, height=8, wrap="word")
        self.shared_compose_text.pack(fill="both", expand=True)
        shared_actions = ttk.Frame(self.shared_compose_frame)
        shared_actions.pack(fill="x")
        self.shared_submit_button = ttk.Button(shared_actions, text="Submit shared work", command=self.send_shared_work)
        self.shared_submit_button.pack(side="left")
        self.shared_retry_button = ttk.Button(shared_actions, text="Retry unchanged", command=self.retry_instruction)
        self.shared_retry_button.pack(side="left")
        self.shared_discard_button = ttk.Button(shared_actions, text="Discard retry", command=self.discard_instruction_retry)
        self.shared_discard_button.pack(side="left")
        content = ttk.Panedwindow(outer, orient="horizontal")
        self.content = content
        content.pack(fill="both", expand=True, pady=8)
        left = ttk.Frame(content)
        right = ttk.Frame(content)
        content.add(left, weight=1)
        content.add(right, weight=3)
        self.list_title = tk.StringVar(value="Pending decisions")
        ttk.Label(left, textvariable=self.list_title).pack(anchor="w")
        self.listbox = tk.Listbox(left, exportselection=False)
        self.listbox.pack(fill="both", expand=True)
        self.listbox.bind("<<ListboxSelect>>", self.select)
        ttk.Label(right, text="Decision and context").pack(anchor="w")
        self.detail = tk.Text(right, wrap="word", height=12, state="disabled")
        self.detail.pack(fill="both", expand=True)
        self.decision_reply_button = ttk.Button(right, text="Reply to decision", command=self.start_decision_reply)
        self.decision_reply_button.pack(anchor="w")
        self.association_button = ttk.Button(right, text="Change project association", command=self.begin_association)
        self.association_button.pack(anchor="w")
        ttk.Label(right, text="Select an option before answering").pack(anchor="w", pady=(8, 0))
        self.options = tk.Listbox(right, exportselection=False, height=4)
        self.options.pack(fill="x")
        self.answer_button = ttk.Button(right, text="Submit selected answer", command=self.answer)
        self.answer_button.pack(anchor="w", pady=4)
        ttk.Label(right, text="Or enter a custom answer").pack(anchor="w")
        self.custom = ttk.Entry(right)
        self.custom.pack(fill="x")
        self.custom_button = ttk.Button(right, text="Submit custom answer", command=self.answer_custom)
        self.custom_button.pack(anchor="w", pady=4)
        self.check_button = ttk.Button(right, text="Check answer status", command=self.check_answer)
        self.check_button.pack(anchor="w", pady=4)
        self.abandon_answer_button = ttk.Button(right, text="Release uncertain answer lock", command=self.abandon_uncertain_answer)
        self.abandon_answer_button.pack(anchor="w", pady=4)
        self.reply_frame = ttk.Frame(right)
        self.reply_target = tk.StringVar(value="Select an operator-addressed request")
        ttk.Label(self.reply_frame, textvariable=self.reply_target).pack(anchor="w")
        self.reply_text = tk.Text(self.reply_frame, height=4, wrap="word")
        self.reply_text.pack(fill="x")
        self.reply_button = ttk.Button(self.reply_frame, text="Send reply", command=self.send_message_reply)
        self.reply_button.pack(side="left")
        self.retry_reply_button = ttk.Button(self.reply_frame, text="Retry unchanged", command=self.retry_message_reply)
        self.retry_reply_button.pack(side="left")
        self.discard_reply_button = ttk.Button(self.reply_frame, text="Discard retry", command=self.discard_message_reply)
        self.discard_reply_button.pack(side="left")
        self.feedback_frame = ttk.Frame(right)
        self.feedback_note = ttk.Entry(self.feedback_frame)
        self.feedback_note.pack(fill="x")
        self.mark_button = ttk.Button(self.feedback_frame, text="Mark source unhelpful (note required)", command=lambda: self.send_feedback(True))
        self.mark_button.pack(anchor="w")
        self.clear_button = ttk.Button(self.feedback_frame, text="Clear source feedback", command=lambda: self.send_feedback(False))
        self.clear_button.pack(anchor="w")
        self.retry_feedback_button = ttk.Button(self.feedback_frame, text="Retry feedback", command=self.retry_feedback)
        self.retry_feedback_button.pack(anchor="w")
        self.root.after(50, self.process_events)
        self.root.after(1000, self.freshness_tick)
        self.refresh()

    def submit(self, operation, callback, *, answering=False, feedback=False, replying=False, sending=False, recovering=False, policy_setting=False, policy_reading=False, project_updating=False):
        if self.busy:
            return
        self.busy = True
        self.update_controls()
        self.status.set("Contacting service…")
        def worker():
            client = None
            try:
                client = Client(self.address)
                result = client.call(operation)
                if answering and (type(result.get("id")) is not int or result["id"] != operation["id"]):
                    raise RuntimeError("invalid answer receipt")
                if feedback and (type(result.get("id")) is not int or result["id"] <= 0 or any(result.get(key) != operation[key] for key in ("source", "unhelpful", "note"))):
                    raise RuntimeError("invalid feedback receipt")
                if replying:
                    valid_id = type(result.get("id")) is int and result["id"] > 0
                    if operation["op"] == "reply_message":
                        valid = valid_id and type(result.get("request_id")) is int and result["request_id"] == operation["reply"]["request_id"]
                    else:
                        valid = (valid_id and ("audience_size" not in result or (type(result["audience_size"]) is int and result["audience_size"] > 0))
                                 and ("listener_presence" not in result or result["listener_presence"] == "unknown"))
                    if not valid:
                        raise RuntimeError("invalid reply receipt")
                if sending and (type(result.get("id")) is not int or result["id"] <= 0 or ("audience_size" in result and (type(result["audience_size"]) is not int or result["audience_size"] <= 0)) or ("listener_presence" in result and result["listener_presence"] != "unknown")):
                    raise RuntimeError("invalid instruction receipt")
                if recovering and (type(result.get("id")) is not int or result["id"] != operation["id"] or result.get("released") is not True or ("resolved" in result and type(result["resolved"]) is not bool)):
                    raise RuntimeError("invalid claim recovery receipt")
                if policy_setting and result.get("policy") != operation["policy"]:
                    raise RuntimeError("invalid policy receipt")
                if project_updating:
                    creating = operation["op"] == "create_project"
                    associating = operation["op"] == "associate_decision_if"
                    fields = ({key: operation[key] for key in ("id", "description", "status", "priority")} if creating
                              else {"id": operation["id"], "project_id": operation["project_id"]} if associating
                              else {"id": operation["id"], **operation["replacement"]})
                    if (not creating and result.get("compared") is not True) or any(k not in result or result[k] != v or type(result[k]) is not type(v) for k, v in fields.items()):
                        raise RuntimeError("invalid project write receipt")
                self.events.put((callback, result, None, answering, feedback, replying, sending, recovering, policy_setting, policy_reading, project_updating))
            except Exception as exc:
                self.events.put((callback, None, str(exc), answering, feedback, replying, sending, recovering, policy_setting, policy_reading, project_updating))
            finally:
                if client is not None:
                    client.close()
        threading.Thread(target=worker, daemon=True).start()

    def process_events(self):
        try:
            while True:
                callback, result, error, answering, feedback, replying, sending, recovering, policy_setting, policy_reading, project_updating = self.events.get_nowait()
                self.busy = False
                self.update_controls()
                if error:
                    if answering:
                        self.unknown_id = self.current["id"]
                    if policy_setting:
                        self.policy_unknown = True
                        self.policy_current = None
                        self.policy_label.set("Policy write unconfirmed; check current policy")
                    if policy_reading:
                        self.policy_current = None
                        self.policy_label.set("Policy unavailable; check again")
                    if project_updating:
                        self.project_update_unknown = True
                    self.status.set(("Answer outcome may be unknown; check status before retrying: " if answering else "Feedback outcome may be unknown; retry unchanged: " if feedback else "Reply outcome may be unknown; retry unchanged: " if replying else "Submission outcome may be unknown; retry unchanged: " if sending else "Claim recovery outcome may be unknown; retry unchanged: " if recovering else "Policy write may be unconfirmed; check before acting: " if policy_setting else "Project write may be unconfirmed; inspect before another action: " if project_updating else "Request failed: ") + error)
                else:
                    callback(result)
                self.update_controls()
        except queue.Empty:
            pass
        self.root.after(50, self.process_events)

    def update_controls(self):
        if self.mode in ("compose", "compose_work", "policy", "project_edit", "project_create", "association", "decision_reply_review"):
            self.content.pack_forget()
            frames = {"compose": self.compose_frame, "compose_work": self.shared_compose_frame, "policy": self.policy_frame, "project_edit": self.project_edit_frame, "project_create": self.project_create_frame, "association": self.association_frame, "decision_reply_review": self.decision_reply_review_frame}
            for name, candidate in frames.items():
                if name != self.mode:
                    candidate.pack_forget()
            frame = frames[self.mode]
            if frame.winfo_manager() != "pack":
                frame.pack(fill="both", expand=True, pady=8)
        else:
            self.compose_frame.pack_forget()
            self.shared_compose_frame.pack_forget()
            self.policy_frame.pack_forget()
            self.project_edit_frame.pack_forget()
            self.project_create_frame.pack_forget()
            self.association_frame.pack_forget()
            self.decision_reply_review_frame.pack_forget()
            if self.content.winfo_manager() != "pack":
                self.content.pack(fill="both", expand=True, pady=8)
        if self.mode == "claims":
            if self.claim_frame.winfo_manager() != "pack":
                self.claim_frame.pack(fill="x", before=self.content)
        else:
            self.claim_frame.pack_forget()
        if self.mode == "work":
            if self.work_frame.winfo_manager() != "pack":
                self.work_frame.pack(fill="x", before=self.content)
            if self.work_freshness_label.winfo_manager() != "pack":
                self.work_freshness_label.pack(fill="x", before=self.content)
        else:
            self.work_frame.pack_forget()
            self.work_freshness_label.pack_forget()
        if self.mode == "drafts":
            if self.draft_frame.winfo_manager() != "pack":
                self.draft_frame.pack(fill="x", before=self.content)
        else:
            self.draft_frame.pack_forget()
        if self.mode == "agents":
            if self.agent_age_label.winfo_manager() != "pack":
                self.agent_age_label.pack(fill="x", before=self.content)
        else:
            self.agent_age_label.pack_forget()
        if self.mode == "projects":
            if self.project_frame.winfo_manager() != "pack":
                self.project_frame.pack(fill="x", before=self.content)
            if self.project_search_row.winfo_manager() != "pack":
                self.project_search_row.pack(fill="x", before=self.content)
            if self.project_freshness_label.winfo_manager() != "pack":
                self.project_freshness_label.pack(fill="x", before=self.content)
        else:
            self.project_frame.pack_forget()
            self.project_search_row.pack_forget()
            self.project_freshness_label.pack_forget()
        if self.mode == "messages":
            if not self.search_frame.winfo_ismapped():
                self.search_frame.pack(fill="x", before=self.detail.master.master)
        else:
            self.search_frame.pack_forget()
        if self.mode in ("messages", "projects") or (self.mode == "decisions" and self.message_current is not None and self.message_current.get("kind") == "decision"):
            if not self.reply_frame.winfo_ismapped():
                self.reply_frame.pack(fill="x", before=self.options)
        else:
            self.reply_frame.pack_forget()
        if self.mode == "sources":
            if not self.feedback_frame.winfo_ismapped():
                self.feedback_frame.pack(fill="x")
        else:
            self.feedback_frame.pack_forget()
        locked = self.busy or self.unknown_id is not None or self.feedback_retry is not None or self.reply_retry is not None or self.compose_retry is not None or self.claim_retry is not None or self.policy_unknown or self.project_update_unknown
        for widget in (self.decisions_button, self.waiting_button, self.failures_button, self.drafts_button, self.agents_button, self.work_button, self.projects_button, self.compose_button, self.messages_button, self.sources_button, self.listbox, self.options, self.custom, self.feedback_note, self.search_query, self.search_button):
            widget.configure(state="disabled" if locked else "normal")
        self.message_response_button.configure(state="normal" if not locked and self.mode in ("messages", "waiting") and self.inspected_message_id is not None and self.inspected_message_expects_reply else "disabled")
        self.receipts_button.configure(state="normal" if not locked and self.mode in ("messages", "waiting") and self.inspected_message_id is not None else "disabled")
        self.refresh_button.configure(state="normal" if not locked and self.mode not in ("compose", "compose_work", "policy", "project_edit", "project_create", "association", "decision_reply_review") else "disabled")
        self.previous_button.configure(state="normal" if not locked and self.mode not in ("compose", "compose_work", "policy", "project_edit", "project_create", "association", "decision_reply_review") and self.offset > 0 else "disabled")
        self.next_button.configure(state="normal" if not locked and self.mode not in ("compose", "compose_work", "policy", "project_edit", "project_create", "association", "decision_reply_review") and self.next_offset is not None else "disabled")
        self.discard_answer_draft_button.configure(state="normal" if not locked and self.mode == "drafts" and bool(self.listbox.curselection()) else "disabled")
        self.work_kind_button.configure(state="normal" if not locked and self.mode == "work" else "disabled")
        self.work_submit_button.configure(state="normal" if not locked and self.mode == "work" else "disabled")
        self.work_policy_button.configure(state="normal" if not locked and self.mode == "work" else "disabled")
        policy_ready = not locked and self.mode == "policy" and self.policy_current in ("single", "multiple")
        self.policy_single_button.configure(state="normal" if policy_ready else "disabled")
        self.policy_multiple_button.configure(state="normal" if policy_ready else "disabled")
        self.policy_check_button.configure(state="normal" if not self.busy and self.mode == "policy" else "disabled")
        self.policy_release_button.configure(state="normal" if not self.busy and self.mode == "policy" and self.policy_unknown else "disabled")
        self.work_completed_button.configure(state="normal" if not locked and self.mode == "work" else "disabled")
        self.work_attention_button.configure(state="normal" if not locked and self.mode == "work" and not self.work_completed else "disabled")
        self.work_state_button.configure(state="normal" if not locked and self.mode == "work" and not self.work_completed else "disabled")
        work_link = self.work_current.get("pending_decision") if self.work_current else None
        self.work_decision_button.configure(state="normal" if not locked and self.mode == "work" and type(work_link) is int and work_link > 0 else "disabled")
        work_id = self.work_current.get("id") if self.work_current else None
        self.work_claims_button.configure(state="normal" if not locked and self.mode == "work" and not self.work_independent and type(work_id) is int and work_id > 0 else "disabled")
        active_claim = self.claim_current is not None and self.claim_current.get("state") == "active"
        self.recover_claim_button.configure(state="normal" if not locked and self.mode == "claims" and active_claim else "disabled")
        self.retry_claim_button.configure(state="normal" if not self.busy and self.claim_retry is not None else "disabled")
        self.discard_claim_button.configure(state="normal" if not self.busy and self.claim_retry is not None else "disabled")
        self.project_toggle.configure(state="normal" if not locked and self.mode == "projects" else "disabled")
        self.project_attention_button.configure(state="normal" if not locked and self.mode == "projects" and not self.show_completed_projects else "disabled")
        self.project_blocked_button.configure(state="normal" if not locked and self.mode == "projects" and not self.show_completed_projects else "disabled")
        decision = self.current or {}
        requester = decision.get("request", {}).get("agent") if isinstance(decision.get("request"), dict) else None
        self.decision_reply_button.configure(state="normal" if not locked and self.mode == "decisions" and type(decision.get("id")) is int and decision["id"] > 0 and isinstance(requester, str) and bool(requester.strip()) else "disabled")
        review_ready = not locked and self.mode == "decision_reply_review" and self.decision_reply_operation is not None
        self.decision_reply_confirm.configure(state="normal" if review_ready else "disabled")
        self.decision_reply_edit.configure(state="normal" if review_ready else "disabled")
        review_retry = not self.busy and self.mode == "decision_reply_review" and self.reply_retry is not None
        self.decision_reply_retry_button.configure(state="normal" if review_retry else "disabled")
        self.decision_reply_discard_button.configure(state="normal" if review_retry else "disabled")
        self.association_button.configure(state="normal" if not locked and self.mode == "decisions" and self.current is not None and "project_id" in self.current else "disabled")
        associating = not locked and self.mode == "association" and self.association_valid and self.association_operation is None
        self.association_target.configure(state="normal" if associating else "disabled")
        self.association_prepare.configure(state="normal" if associating else "disabled")
        association_prepared = not locked and self.mode == "association" and self.association_valid and self.association_operation is not None
        self.association_confirm.configure(state="normal" if association_prepared else "disabled")
        self.association_reedit.configure(state="normal" if association_prepared else "disabled")
        self.association_release.configure(state="normal" if not self.busy and self.mode == "association" and self.project_update_unknown else "disabled")
        self.project_create_button.configure(state="normal" if not locked and self.mode == "projects" else "disabled")
        self.project_edit_button.configure(state="normal" if not locked and self.mode == "projects" and self.project_current is not None else "disabled")
        editing = not locked and self.mode == "project_edit" and self.project_edit_valid and self.project_edit_operation is None
        self.project_edit_description.configure(state="normal" if editing else "disabled")
        self.project_edit_status.configure(state="readonly" if editing else "disabled")
        self.project_edit_priority.configure(state="readonly" if editing else "disabled")
        self.project_prepare_button.configure(state="normal" if editing else "disabled")
        prepared = not locked and self.mode == "project_edit" and self.project_edit_valid and self.project_edit_operation is not None
        self.project_confirm_button.configure(state="normal" if prepared else "disabled")
        self.project_reedit_button.configure(state="normal" if prepared else "disabled")
        self.project_release_button.configure(state="normal" if not self.busy and self.mode == "project_edit" and self.project_update_unknown else "disabled")
        creating = not locked and self.mode == "project_create" and self.project_create_valid and self.project_create_operation is None
        for widget in (self.project_create_id, self.project_create_description):
            widget.configure(state="normal" if creating else "disabled")
        for widget in (self.project_create_status, self.project_create_priority):
            widget.configure(state="readonly" if creating else "disabled")
        self.project_create_prepare.configure(state="normal" if creating else "disabled")
        create_prepared = not locked and self.mode == "project_create" and self.project_create_valid and self.project_create_operation is not None
        self.project_create_confirm.configure(state="normal" if create_prepared else "disabled")
        self.project_create_reedit.configure(state="normal" if create_prepared else "disabled")
        self.project_create_release.configure(state="normal" if not self.busy and self.mode == "project_create" and self.project_update_unknown else "disabled")
        for widget in (self.project_search_entry, self.project_search_button, self.project_clear_button):
            widget.configure(state="normal" if not locked and self.mode == "projects" else "disabled")
        linked = self.project_current.get("pending_decision") if self.project_current else None
        self.project_decision_button.configure(state="normal" if not locked and self.mode == "projects" and type(linked) is int and linked > 0 else "disabled")
        for button, id_key, author_key in ((self.project_reply_update_button, "latest_report_id", "report_author"), (self.project_reply_result_button, "final_report_id", "result_author")):
            report = self.project_current or {}
            valid = type(report.get(id_key)) is int and report[id_key] > 0 and isinstance(report.get(author_key), str) and bool(report[author_key].strip())
            button.configure(state="normal" if not locked and self.mode == "projects" and valid else "disabled")
        source_state = "normal" if not locked and self.mode == "sources" and self.source_current is not None else "disabled"
        self.mark_button.configure(state=source_state)
        self.clear_button.configure(state=source_state)
        self.retry_feedback_button.configure(state="normal" if not self.busy and self.feedback_retry is not None else "disabled")
        reply_ready = not locked and self.mode in ("messages", "projects", "decisions") and self.message_current is not None
        self.reply_text.configure(state="normal" if reply_ready else "disabled")
        self.reply_button.configure(state="normal" if reply_ready else "disabled",
                                    text="Review reply" if self.mode == "decisions" else "Send reply")
        self.retry_reply_button.configure(state="normal" if not self.busy and self.reply_retry is not None else "disabled")
        self.discard_reply_button.configure(state="normal" if not self.busy and self.reply_retry is not None else "disabled")
        compose_ready = not locked and self.mode == "compose"
        for widget in (self.compose_channel, self.compose_recipient, self.compose_text, self.compose_send_button):
            widget.configure(state="normal" if compose_ready else "disabled")
        shared_ready = not locked and self.mode == "compose_work"
        self.shared_compose_text.configure(state="normal" if shared_ready else "disabled")
        self.shared_submit_button.configure(state="normal" if shared_ready else "disabled")
        self.shared_retry_button.configure(state="normal" if not self.busy and self.compose_retry is not None and self.mode == "compose_work" else "disabled")
        self.shared_discard_button.configure(state="normal" if not self.busy and self.compose_retry is not None and self.mode == "compose_work" else "disabled")
        self.compose_retry_button.configure(state="normal" if not self.busy and self.compose_retry is not None else "disabled")
        self.compose_discard_button.configure(state="normal" if not self.busy and self.compose_retry is not None else "disabled")
        self.check_button.configure(state="normal" if not self.busy and self.unknown_id is not None else "disabled")
        self.abandon_answer_button.configure(state="normal" if not self.busy and self.unknown_id is not None else "disabled")
        state = "normal" if not locked and self.current is not None else "disabled"
        self.answer_button.configure(state=state)
        self.custom_button.configure(state=state)

    def refresh_project_freshness(self):
        if self.mode != "projects":
            return
        if not self.project_page_loaded:
            self.project_freshness.set("Project freshness unavailable until a page loads")
            return
        try:
            clock = time.time()
            now = int(clock) if clock >= 0 else None
        except (OSError, OverflowError, ValueError):
            now = None
        states = [project_freshness(item.get("reported_at"), now, self.stale_after) for item in self.items]
        selected = project_freshness(self.project_current.get("reported_at"), now, self.stale_after) if self.project_current else "no project selected"
        self.project_freshness.set(f'Cached page: {states.count("stale")} stale · {states.count("unknown")} unknown; selected: {selected}. Freshness is report age, not health.')

    def refresh_work_freshness(self):
        if self.mode != "work":
            return
        if not self.work_page_loaded:
            self.work_freshness.set("Work freshness unavailable until a page loads")
            return
        try:
            clock = time.time()
            now = int(clock) if clock >= 0 else None
        except (OSError, OverflowError, ValueError):
            now = None
        states = [project_freshness(item.get("reported_at"), now, self.stale_after) for item in self.items]
        selected = project_freshness(self.work_current.get("reported_at"), now, self.stale_after) if self.work_current else "no work selected"
        self.work_freshness.set(f'Cached page: {states.count("stale")} stale · {states.count("unknown")} unknown; selected: {selected}. Report age is not health.')

    def refresh_agent_ages(self):
        if self.mode != "agents":
            return
        if not self.agent_page_loaded:
            self.agent_age.set("Agent report ages unavailable until a page loads")
            return
        try:
            clock = time.time()
            now = int(clock) if clock >= 0 else None
        except (OSError, OverflowError, ValueError):
            now = None
        selected = self.listbox.curselection()
        active = self.listbox.index("active") if self.items else None
        yview = self.listbox.yview()
        self.listbox.delete(0, "end")
        for item in self.items:
            age = report_age(item.get("reported_at"), now)
            state = item.get("status") if item.get("status") is not None else "unknown"
            self.listbox.insert("end", f'{item["agent"]} · age {str(age) + "s" if age is not None else "unknown"} · {state}')
        if selected and selected[0] < len(self.items):
            self.listbox.selection_set(selected[0])
        if active is not None and active < len(self.items):
            self.listbox.activate(active)
        if yview:
            self.listbox.yview_moveto(yview[0])
        self.agent_age.set("Report age uses the local clock; it is not presence or health.")

    def freshness_tick(self):
        self.refresh_project_freshness()
        self.refresh_work_freshness()
        if not self.busy:
            self.refresh_agent_ages()
        self.root.after(1000, self.freshness_tick)

    def save_answer_draft(self):
        if self.current is not None and self.unknown_id is None:
            text = self.custom.get()
            if text:
                self.answer_drafts[self.current["id"]] = text
            else:
                self.answer_drafts.pop(self.current["id"], None)

    def save_reply_draft(self):
        if self.message_current is not None and self.reply_retry is None:
            self.reply_drafts[(self.message_current.get("kind", "message"), self.message_current["id"])] = self.reply_text.get("1.0", "end-1c")

    def set_mode(self, mode):
        if self.busy or self.unknown_id is not None or self.feedback_retry is not None or self.reply_retry is not None or self.compose_retry is not None or self.claim_retry is not None or self.policy_unknown or self.project_update_unknown:
            return
        if self.mode != mode:
            self.save_reply_draft()
            self.save_answer_draft()
            self.save_project_edit_draft()
        if mode == "policy":
            self.mode = mode
            self.current = None
            self.message_current = None
            self.policy_current = None
            self.policy_label.set("Reading claim policy…")
            self.update_controls()
            self.read_claim_policy()
            return
        if mode in ("compose", "compose_work"):
            self.mode = mode
            self.current = None
            self.message_current = None
            self.update_controls()
            self.status.set("Review shared work before submission" if mode == "compose_work" else "Review channel and destination before sending")
            return
        if self.mode != mode:
            self.mode = mode
            self.items = []
            self.current = None
            self.source_current = None
            self.message_current = None
            self.project_current = None
            self.inspected_message_id = None
            self.agent_current = None
            self.agent_page_loaded = False
            self.work_current = None
            self.work_page_loaded = False
            self.claim_current = None
            self.offset = 0
            self.next_offset = None
            self.listbox.delete(0, "end")
            self.options.delete(0, "end")
            self.custom.delete(0, "end")
            self.show_detail("")
            self.list_title.set({"decisions": "Pending decisions", "waiting": "Awaiting responses (not delivery failures)", "failures": "Reported delivery failures", "sources": "Source activity", "messages": "Retained messages", "projects": "Projects", "drafts": "Unsent decision drafts", "agents": "Agent reports", "work": "Work reports", "claims": "Shared-work claims"}[mode])
            self.update_controls()
        if mode == "messages":
            if not self.message_query:
                self.status.set("Enter a query to search retained messages")
            else:
                self.load_page(0)
        else:
            self.load_page(0)

    def search_messages(self):
        query = self.search_query.get()
        if not query.strip() or len(query) > 256:
            self.status.set("Enter a nonempty query of at most 256 characters")
            return
        self.message_query = query
        self.load_page(0)

    def search_projects(self):
        query = self.project_search_entry.get()
        if query and (not query.strip() or len(query) > 256):
            self.status.set("Use a nonblank project query of at most 256 characters")
            return
        self.project_query = query
        self.load_page(0)

    def clear_project_search(self):
        self.project_search_entry.delete(0, "end")
        self.project_query = ""
        self.load_page(0)

    def toggle_projects(self):
        if self.busy or self.mode != "projects":
            return
        self.show_completed_projects = not self.show_completed_projects
        if self.show_completed_projects:
            self.attention_projects = False
            self.blocked_projects = False
            self.attention_as_of = None
            self.project_attention_button.configure(text="Stale or unknown")
            self.project_blocked_button.configure(text="Blocked")
        self.project_toggle.configure(text="Show active projects" if self.show_completed_projects else "Show completed projects")
        self.load_page(0)

    def toggle_attention_projects(self):
        if self.busy or self.mode != "projects" or self.show_completed_projects:
            return
        self.attention_projects = not self.attention_projects
        self.blocked_projects = False
        self.project_blocked_button.configure(text="Blocked")
        self.attention_as_of = None
        self.project_attention_button.configure(text="Show all active" if self.attention_projects else "Stale or unknown")
        self.load_page(0)

    def toggle_blocked_projects(self):
        if self.busy or self.mode != "projects" or self.show_completed_projects:
            return
        self.blocked_projects = not self.blocked_projects
        self.attention_projects = False
        self.attention_as_of = None
        self.project_attention_button.configure(text="Stale or unknown")
        self.project_blocked_button.configure(text="Show all active" if self.blocked_projects else "Blocked")
        self.load_page(0)

    def open_work_claims(self):
        if self.busy or self.mode != "work" or self.work_independent or self.work_current is None:
            return
        work_id = self.work_current.get("id")
        if type(work_id) is not int or work_id <= 0:
            return
        self.claims_work_id = work_id
        self.claims_work_description = self.work_current.get("body") or ""
        self.set_mode("claims")

    def read_claim_policy(self):
        if self.busy or self.mode != "policy":
            return
        self.policy_current = None
        self.policy_label.set("Reading claim policy…")
        def loaded(result):
            policy = result.get("policy")
            if policy not in ("single", "multiple"):
                self.policy_label.set("Invalid policy response; unavailable")
                self.status.set("Could not verify claim policy")
                return
            self.policy_current = policy
            suffix = "; earlier write may still complete" if self.policy_unknown else ""
            self.policy_label.set(f'Current policy: {policy}{suffix}')
            self.status.set("Policy is a point-in-time read; existing items keep their policy")
        self.submit({"op": "get_work_policy"}, loaded, policy_reading=True)

    def set_claim_policy(self, policy):
        if self.busy or self.policy_unknown or self.mode != "policy" or self.policy_current not in ("single", "multiple") or policy not in ("single", "multiple"):
            return
        old = self.policy_current
        if not messagebox.askyesno("Set claim policy?", f'Set policy to {policy}? This affects new shared work only; existing items retain their policies.', parent=self.root):
            return
        if self.busy or self.mode != "policy" or self.policy_unknown or self.policy_current != old:
            self.status.set("Policy view changed; check again")
            return
        def accepted(result):
            self.policy_current = result["policy"]
            self.policy_label.set(f'Last acknowledged policy: {self.policy_current}')
            self.status.set("Policy acknowledged; concurrent changes may occur")
        self.submit({"op": "set_work_policy", "policy": policy}, accepted, policy_setting=True)

    def release_policy_lock(self):
        if self.busy or not self.policy_unknown or self.mode != "policy":
            return
        if messagebox.askyesno("Release policy lock?", "The earlier policy write may still complete and race a later change. Release the lock?", parent=self.root):
            self.policy_unknown = False
            self.policy_current = None
            self.policy_label.set("Policy unknown; check before changing")
            self.status.set("Lock released; the earlier policy write may still complete")
            self.update_controls()

    def toggle_work_kind(self):
        if self.busy or self.mode != "work":
            return
        self.work_independent = not self.work_independent
        self.work_kind_button.configure(text="Show shared work" if self.work_independent else "Show independent work")
        self.load_page(0)

    def toggle_completed_work(self):
        if self.busy or self.mode != "work":
            return
        self.work_completed = not self.work_completed
        if self.work_completed:
            self.attention_work = False
            self.attention_work_state = False
            self.attention_work_as_of = None
            self.work_attention_button.configure(text="Stale/unknown age")
            self.work_state_button.configure(text="Blocked/unknown state")
        self.work_completed_button.configure(text="Show active work" if self.work_completed else "Show completed work")
        self.load_page(0)

    def toggle_attention_work(self):
        if self.busy or self.mode != "work" or self.work_completed:
            return
        self.attention_work = not self.attention_work
        self.attention_work_state = False
        self.work_state_button.configure(text="Blocked/unknown state")
        self.attention_work_as_of = None
        self.work_attention_button.configure(text="Show all active" if self.attention_work else "Stale/unknown age")
        self.load_page(0)

    def toggle_work_state(self):
        if self.busy or self.mode != "work" or self.work_completed:
            return
        self.attention_work_state = not self.attention_work_state
        self.attention_work = False
        self.attention_work_as_of = None
        self.work_attention_button.configure(text="Stale/unknown age")
        self.work_state_button.configure(text="Show all active" if self.attention_work_state else "Blocked/unknown state")
        self.load_page(0)

    def load_page(self, offset):
        self.save_answer_draft()
        if self.mode == "decisions":
            self.save_reply_draft()
            self.message_current = None
        if self.mode in ("messages", "waiting"):
            self.inspected_message_id = None
        if self.mode == "drafts":
            self.current = None
            self.project_current = None
            self.items = [{"id": key, "draft": value} for key, value in sorted(self.answer_drafts.items())]
            self.offset = 0
            self.next_offset = None
            self.listbox.delete(0, "end")
            self.options.delete(0, "end")
            self.show_detail("")
            for item in self.items:
                self.listbox.insert("end", f'Decision #{item["id"]}: {item["draft"][:100]}')
            self.status.set("Session drafts; select one to inspect or explicitly discard")
            self.update_controls()
            return
        if self.mode == "receipts":
            message_id = self.receipts_message_id
            if type(message_id) is not int or message_id <= 0:
                self.status.set("No message selected")
                return
            self.items = []
            self.next_offset = None
            self.listbox.delete(0, "end")
            self.show_detail("")
            def loaded_receipts(result):
                recipients = result.get("recipients")
                audience = result.get("audience_size")
                next_offset = result.get("next_offset")
                valid = (type(result.get("id")) is int and result["id"] == message_id
                         and type(audience) is int and audience >= 0
                         and isinstance(recipients, list) and len(recipients) <= 100
                         and all(isinstance(item, dict) and isinstance(item.get("participant"), str)
                                 and bool(item["participant"]) and item.get("state") in ("read", "handled", "unacknowledged") for item in recipients)
                         and all(a["participant"] < b["participant"] for a, b in zip(recipients, recipients[1:]))
                         and "next_offset" in result and (next_offset is None or
                              (bool(recipients) and type(next_offset) is int and next_offset == offset + len(recipients)))
                         and offset + len(recipients) <= audience
                         and (next_offset is None or next_offset < audience))
                if not valid:
                    self.status.set("Invalid recipient page; refresh before relying on it")
                    return
                self.offset = offset
                self.next_offset = next_offset
                self.items = recipients
                self.list_title.set(f'Recipients for message #{message_id}')
                for item in recipients:
                    self.listbox.insert("end", f'{item["participant"]!r} · {item["state"]}')
                self.show_detail(f'Message #{message_id}\n\nRetained audience: {audience}\n\nRead and handled are recorded recipient states. Unacknowledged means no state was recorded; it does not establish a delivery failure, absence or neglect.\n\nPages are independent snapshots.')
                self.status.set(f'{len(recipients)} recipients on this page; follow all pages')
            self.submit({"op": "message_receipts_page", "id": message_id, "offset": offset}, loaded_receipts)
            return
        if self.mode == "claims":
            work_id = self.claims_work_id
            if type(work_id) is not int or work_id <= 0:
                self.status.set("No shared work selected")
                return
            self.claim_current = None
            self.current = None
            self.items = []
            self.next_offset = None
            self.listbox.delete(0, "end")
            self.options.delete(0, "end")
            self.show_detail("")
            def loaded_claims(result):
                claims = result.get("claims")
                next_after = result.get("next_after")
                valid = (type(result.get("id")) is int and result["id"] == work_id
                         and result.get("policy") in ("single", "multiple") and type(result.get("history_complete")) is bool
                         and isinstance(claims, list) and len(claims) <= 100
                         and result["history_complete"] is (result["policy"] == "multiple")
                         and all(isinstance(c, dict) and isinstance(c.get("participant"), str) and bool(c["participant"])
                                 and type(c.get("generation")) is int and c["generation"] > offset
                                 and c.get("state") in ("active", "completed", "released", "recovered") for c in claims)
                         and all(a["generation"] < b["generation"] for a, b in zip(claims, claims[1:]))
                         and (next_after is None or (bool(claims) and type(next_after) is int and next_after == claims[-1]["generation"])))
                if not valid:
                    self.status.set("Invalid claim page; recovery unavailable")
                    return
                self.offset = offset
                self.next_offset = next_after
                self.items = claims
                self.list_title.set(f'Claims for shared work #{work_id}')
                for claim in claims:
                    self.listbox.insert("end", f'{claim["participant"]!r} · generation {claim["generation"]} · {claim["state"]}')
                completeness = "history retained; follow all pages" if result["history_complete"] else "earlier single-claim history unavailable"
                self.status.set(f'{completeness}; pages are separate snapshots')
            self.submit({"op": "work_claims_page", "id": work_id, "after": offset}, loaded_claims)
            return
        if self.mode == "work":
            self.work_page_loaded = False
            self.work_current = None
            self.current = None
            self.items = []
            self.next_offset = None
            self.listbox.delete(0, "end")
            self.options.delete(0, "end")
            self.show_detail("")
            self.refresh_work_freshness()
            if self.attention_work:
                if offset == 0:
                    try:
                        self.attention_work_as_of = int(time.time())
                    except (OSError, OverflowError, ValueError):
                        self.attention_work_as_of = None
                if (type(self.attention_work_as_of) is not int or not 0 <= self.attention_work_as_of <= (1 << 63) - 1
                        or type(self.stale_after) is not int or not 0 < self.stale_after <= (1 << 63) - 1):
                    self.status.set("Work freshness filter unavailable: invalid clock or threshold")
                    self.update_controls()
                    return
            def loaded_work(result):
                if self.attention_work_state:
                    items, next_offset = result.get("items"), result.get("next_offset")
                    valid = (result.get("independent") is self.work_independent
                             and isinstance(items, list) and len(items) <= 100 and "next_offset" in result
                             and all(isinstance(item, dict) and (isinstance(item.get("work_key"), str) and bool(item["work_key"]) if self.work_independent else type(item.get("id")) is int and item["id"] > 0)
                                     and "status" in item and item["status"] in (None, "blocked") for item in items)
                             and (next_offset is None or (bool(items) and type(next_offset) is int and next_offset == offset + len(items))))
                    if not valid:
                        self.status.set("Invalid work status page; refresh before relying on it")
                        return
                if self.attention_work:
                    items, next_offset = result.get("items"), result.get("next_offset")
                    valid = (result.get("independent") is self.work_independent
                             and type(result.get("as_of")) is int and result["as_of"] == self.attention_work_as_of
                             and type(result.get("stale_after")) is int and result["stale_after"] == self.stale_after
                             and isinstance(items, list) and len(items) <= 100 and "next_offset" in result
                             and all(isinstance(item, dict) and (isinstance(item.get("work_key"), str) and bool(item["work_key"]) if self.work_independent else type(item.get("id")) is int and item["id"] > 0)
                                     and item.get("status") in (None, "in_progress", "blocked")
                                     and project_freshness(item.get("reported_at"), self.attention_work_as_of, self.stale_after) in ("stale", "unknown") for item in items)
                             and (next_offset is None or (bool(items) and type(next_offset) is int and next_offset == offset + len(items))))
                    if not valid:
                        self.status.set("Invalid work freshness page; refresh before relying on it")
                        return
                self.offset = offset
                self.next_offset = result["next_offset"]
                self.items = result["items"]
                self.work_page_loaded = True
                self.list_title.set(("Blocked/unknown state active " if self.attention_work_state else "Stale/unknown age active " if self.attention_work else "Completed " if self.work_completed else "Active ") + ("independent work" if self.work_independent else "shared work"))
                for item in self.items:
                    key = item.get("work_key") if self.work_independent else item.get("id")
                    description = item.get("description") if self.work_independent else item.get("body")
                    state = item.get("status") if item.get("status") is not None else "unknown"
                    self.listbox.insert("end", f'{key}: {description} · {state}')
                self.refresh_work_freshness()
                self.status.set(f'{len(self.items)} work records on this page; pages can change' + (f'; filter uses clock snapshot {self.attention_work_as_of}, refresh for newly stale work' if self.attention_work else ''))
            if self.attention_work_state:
                operation = {"op": "attention_work_state_page", "independent": self.work_independent, "offset": offset}
            elif self.attention_work:
                operation = {"op": "attention_work_page", "independent": self.work_independent, "as_of": self.attention_work_as_of, "stale_after": self.stale_after, "offset": offset}
            elif self.work_completed:
                operation = {"op": "completed_work_page", "independent": self.work_independent, "offset": offset}
            else:
                operation = {"op": "independent_work_page" if self.work_independent else "shared_work_reports_page", "offset": offset}
            self.submit(operation, loaded_work)
            return
        if self.mode == "agents":
            self.agent_page_loaded = False
            self.current = None
            self.agent_current = None
            self.items = []
            self.next_offset = None
            self.listbox.delete(0, "end")
            self.options.delete(0, "end")
            self.show_detail("")
            self.refresh_agent_ages()
            def loaded_agents(result):
                self.offset = offset
                self.next_offset = result["next_offset"]
                self.items = result["agents"]
                self.agent_page_loaded = True
                self.list_title.set("Agent reports")
                self.refresh_agent_ages()
                self.status.set(f'{len(self.items)} known agents on this page; pages can change')
            self.submit({"op": "agent_status_page", "offset": offset}, loaded_agents)
            return
        if self.mode == "projects":
            self.save_reply_draft()
            self.project_page_loaded = False
            self.current = None
            self.project_current = None
            self.message_current = None
            self.items = []
            self.next_offset = None
            self.listbox.delete(0, "end")
            self.options.delete(0, "end")
            self.show_detail("")
            self.refresh_project_freshness()
            if self.attention_projects:
                if offset == 0:
                    try:
                        self.attention_as_of = int(time.time())
                    except (OSError, OverflowError, ValueError):
                        self.attention_as_of = None
                if (type(self.attention_as_of) is not int or not 0 <= self.attention_as_of <= (1 << 63) - 1
                        or type(self.stale_after) is not int or not 0 < self.stale_after <= (1 << 63) - 1):
                    self.status.set("Freshness filter unavailable: invalid clock or threshold")
                    self.update_controls()
                    return
            def loaded_projects(result):
                if self.blocked_projects:
                    projects, next_offset = result.get("projects"), result.get("next_offset")
                    valid = ("query" in result and result["query"] == (self.project_query or None)
                             and isinstance(projects, list) and len(projects) <= 100 and "next_offset" in result
                             and all(isinstance(item, dict) and isinstance(item.get("id"), str) and bool(item["id"])
                                     and isinstance(item.get("description"), str) and item.get("status") == "blocked"
                                     and type(item.get("priority")) is int and 0 <= item["priority"] <= 5 for item in projects)
                             and (next_offset is None or (bool(projects) and type(next_offset) is int and next_offset == offset + len(projects))))
                    if not valid:
                        self.status.set("Invalid blocked-project page; refresh before relying on it")
                        return
                if self.attention_projects and (type(result.get("as_of")) is not int or result["as_of"] != self.attention_as_of
                        or type(result.get("stale_after")) is not int or result["stale_after"] != self.stale_after
                        or "query" not in result or result["query"] != (self.project_query or None)):
                    self.status.set("Project freshness response did not match the requested filter")
                    return
                if self.attention_projects:
                    projects = result.get("projects")
                    next_offset = result.get("next_offset")
                    valid = (isinstance(projects, list) and len(projects) <= 100 and "next_offset" in result
                             and all(isinstance(item, dict) and isinstance(item.get("id"), str) and bool(item["id"])
                                     and isinstance(item.get("description"), str) and item.get("status") in ("blocked", "in_progress")
                                     and type(item.get("priority")) is int and 0 <= item["priority"] <= 5
                                     and project_freshness(item.get("reported_at"), self.attention_as_of, self.stale_after) in ("stale", "unknown") for item in projects)
                             and (next_offset is None or (bool(projects) and type(next_offset) is int and next_offset == offset + len(projects))))
                    if not valid:
                        self.status.set("Invalid project freshness page; refresh before relying on it")
                        return
                if not self.attention_projects and not self.blocked_projects and self.project_query and (result.get("query") != self.project_query or result.get("completed") is not self.show_completed_projects):
                    self.status.set("Project search response did not match the requested filter")
                    return
                self.project_page_loaded = True
                self.offset = offset
                self.next_offset = result["next_offset"]
                self.items = result["projects"]
                self.current = None
                self.project_current = None
                self.message_current = None
                self.listbox.delete(0, "end")
                self.options.delete(0, "end")
                self.show_detail("")
                self.list_title.set("Blocked projects" if self.blocked_projects else "Stale or unknown active projects" if self.attention_projects else "Completed projects" if self.show_completed_projects else "Active projects")
                for item in self.items:
                    self.listbox.insert("end", f'{item["priority"]} · {item["id"]}: {item["description"]} ({item["status"]})')
                self.status.set(f'{len(self.items)} projects on this page; pages can change' + (f'; filter uses clock snapshot {self.attention_as_of}, refresh for newly stale projects' if self.attention_projects else ''))
                self.refresh_project_freshness()
            if self.blocked_projects:
                operation = {"op": "blocked_projects_page", "query": self.project_query or None, "offset": offset}
            elif self.attention_projects:
                operation = {"op": "attention_projects_page", "as_of": self.attention_as_of, "stale_after": self.stale_after, "query": self.project_query or None, "offset": offset}
            elif self.project_query:
                operation = {"op": "search_projects", "query": self.project_query, "completed": self.show_completed_projects, "offset": offset}
            else:
                op = "completed_projects_page" if self.show_completed_projects else "active_projects_page"
                operation = {"op": op, "offset": offset}
            self.submit(operation, loaded_projects)
            return
        if self.mode == "messages":
            if not self.message_query:
                self.status.set("Enter a query to search retained messages")
                return
            self.save_reply_draft()
            def loaded_messages(result):
                self.offset = offset
                self.next_offset = result["next_after"]
                self.items = result["messages"]
                self.current = None
                self.message_current = None
                self.inspected_message_id = None
                self.listbox.delete(0, "end")
                self.options.delete(0, "end")
                self.show_detail("")
                for item in self.items:
                    self.listbox.insert("end", f'{item["id"]}: {item["sender"]}: {item["body"]}')
                self.status.set(f'{len(self.items)} messages for {self.message_query!r}; pages can change')
            self.submit({"op": "search_messages", "query": self.message_query, "after": offset}, loaded_messages)
            return
        def loaded(result):
            self.offset = offset
            self.next_offset = result["next_offset"]
            field = {"decisions": "requests", "waiting": "messages", "failures": "notices", "sources": "sources"}[self.mode]
            self.items = result[field]
            self.list_title.set({"decisions": "Pending decisions", "waiting": "Awaiting responses (not delivery failures)", "failures": "Reported delivery failures", "sources": "Source activity", "messages": "Retained messages"}[self.mode])
            self.current = None
            self.source_current = None
            self.listbox.delete(0, "end")
            self.options.delete(0, "end")
            self.custom.delete(0, "end")
            self.show_detail("")
            for item in self.items:
                text = (item["request"]["question"] if self.mode == "decisions" else
                        item["message"]["body"] if self.mode == "waiting" else item["notice"]["work"] if self.mode == "failures" else item["source"])
                recent = item.get("recent_24h")
                self.listbox.insert("end", f'{item["id"]}: {text}' if self.mode != "sources" else f'{text}: {recent if recent is not None else "unavailable"} in 24h')
            self.status.set(f'{len(self.items)} records on this page; pages can change')
        op = {"decisions": "decision_queue", "waiting": "unanswered_messages_page", "failures": "delivery_failures_page", "sources": "source_attention_page"}[self.mode]
        self.submit({"op": op, "offset": offset}, loaded)

    def refresh(self):
        if self.mode not in ("compose", "compose_work", "policy", "project_edit", "project_create", "association", "decision_reply_review"):
            self.load_page(0)

    def next(self):
        if self.mode not in ("compose", "compose_work", "policy", "project_edit", "project_create", "association", "decision_reply_review") and self.next_offset is not None:
            self.load_page(self.next_offset)

    def previous(self):
        # Page sizes vary with payload bytes; restart rather than guess an earlier offset.
        self.refresh()

    def show_detail(self, text):
        self.detail.configure(state="normal")
        self.detail.delete("1.0", "end")
        self.detail.insert("1.0", text)
        self.detail.configure(state="disabled")

    def select(self, _event=None):
        selection = self.listbox.curselection()
        if self.busy or self.unknown_id is not None or self.feedback_retry is not None or self.reply_retry is not None or self.claim_retry is not None or not selection:
            return
        selected_item = self.items[selection[0]]
        if self.mode in ("messages", "waiting"):
            self.inspected_message_id = None
            self.inspected_message_expects_reply = False
            self.inspected_message_detail = ""
        if self.mode != "decisions":
            self.save_answer_draft()
            self.current = None
            self.options.delete(0, "end")
            if self.mode == "claims":
                self.claim_current = selected_item
                self.show_detail(f'Shared work #{self.claims_work_id}\n\nWork: {self.claims_work_description}\n\nParticipant: {selected_item["participant"]!r}\nGeneration: {selected_item["generation"]}\nState: {selected_item["state"]}\n\nResult: {selected_item.get("result") if selected_item.get("result") is not None else "unreported"}')
                self.status.set("Claim state is a snapshot; recovery targets this exact generation")
            elif self.mode == "work":
                self.work_current = selected_item
                self.show_detail(work_detail(selected_item, self.work_independent))
                self.refresh_work_freshness()
                self.status.set("Work status is reported; claims and reports have separate meanings")
            elif self.mode == "agents":
                self.agent_current = selected_item
                status = selected_item.get("status") if selected_item.get("status") is not None else "unknown"
                self.show_detail(f'Agent: {selected_item["agent"]}\n\nReported status:\n{status}\n\nReported time: {report_time(selected_item.get("reported_at"))}\n\nSelf-reported status does not establish connectivity or health.')
                self.status.set("Agent status is self-reported")
            elif self.mode == "drafts":
                self.show_detail(f'Unsent custom answer for decision #{selected_item["id"]}:\n\n{selected_item["draft"]}')
                self.status.set("Session draft; inspect or explicitly discard")
            elif self.mode == "projects":
                self.save_reply_draft()
                self.message_current = None
                self.reply_target.set("Choose an authored project report to reply")
                self.project_current = selected_item
                self.show_detail(project_detail(selected_item))
                self.refresh_project_freshness()
                self.status.set("Project details; timestamps are reports, not live presence")
            elif self.mode == "messages":
                self.save_reply_draft()
                message_id = selected_item["id"]
                self.message_current = None
                self.show_detail("Loading selected message…")
                def loaded_message(result):
                    messages = result.get("messages", [])
                    if not messages or messages[0].get("id") != message_id:
                        self.show_detail("")
                        self.status.set("Selected message was not returned; search again")
                        return
                    item = messages[0]
                    self.inspected_message_id = message_id
                    message = item["message"]
                    target = message["target"]
                    destination = target.get("name", "(unknown participant)") if target.get("kind") == "participant" else "group (channel members)" if target.get("kind") == "group" else "(unknown target)"
                    self.inspected_message_expects_reply = message.get("expects_reply") is True
                    self.inspected_message_detail = f'Message #{message_id}\n\nFrom: {message["sender"]}\nTo: {destination}\nChannel: {message["channel"]}\n\nMessage:\n{message["body"]}\n\nContext:\n{message.get("context") or "(none)"}\n\nActivity:\n{message.get("activity") or "(none)"}\n\nSource link: {item.get("source") or "(none or omitted)"}'
                    self.show_detail(self.inspected_message_detail)
                    if target.get("kind") == "participant" and target.get("name") == "operator" and message.get("expects_reply") is True:
                        self.message_current = {"id": message_id, "sender": message["sender"]}
                        self.reply_target.set(f'Reply to {message["sender"]} · request #{message_id} (does not mark handled)')
                        self.reply_text.configure(state="normal")
                        self.reply_text.delete("1.0", "end")
                        self.reply_text.insert("1.0", self.reply_drafts.get(("message", message_id), ""))
                    else:
                        self.reply_target.set("Selected message is not an operator-addressed reply request")
                    self.status.set("Retained message; reading does not mark it handled")
                self.submit({"op": "history_page", "kind": "message", "id": message_id, "section": "messages", "root_first": True}, loaded_message)
            elif self.mode == "waiting":
                self.inspected_message_id = selected_item["id"]
                message = selected_item["message"]
                target = message["target"]["name"]
                self.inspected_message_expects_reply = True
                self.inspected_message_detail = f'Message #{selected_item["id"]} · awaiting response (delivery status unknown)\n\nFrom: {message["sender"]}\nTo: {target}\nChannel: {message["channel"]}\n\nMessage:\n{message["body"]}\n\nContext:\n{message.get("context") or "(none)"}'
                self.show_detail(self.inspected_message_detail)
                self.status.set("No response is recorded; this does not establish a delivery failure")
            elif self.mode == "receipts":
                self.show_detail(f'Recipient: {selected_item["participant"]!r}\n\nRecorded state: {selected_item["state"]}\n\nUnacknowledged means no state was recorded; it is not evidence of a delivery failure or absence. This page is a snapshot.')
                self.status.set("Recipient state is reported independently for each intended recipient")
            elif self.mode == "sources":
                self.source_current = selected_item["source"]
                self.feedback_note.delete(0, "end")
                feedback = selected_item["feedback"]
                recent = selected_item.get("recent_24h")
                unknown = selected_item.get("unknown_time")
                detail = (f'Source: {self.source_current}\n\nLast 24 hours: {recent if recent is not None else "unavailable"}\nTime unknown or in future: {unknown if unknown is not None else "unavailable"}\n\nLifetime retained records:\nMessages: {selected_item["messages"]}\nDecisions: {selected_item["decisions"]}\nNotices: {selected_item["notices"]}\n\n'
                          + (f'Operator feedback: {"unhelpful" if feedback["unhelpful"] else "cleared"}\nNote: {feedback["note"]}' if feedback else 'Operator feedback: none'))
                self.show_detail(detail)
                self.status.set("Counts are retained records, not automatic quality judgments")
            else:
                notice = selected_item["notice"]
                self.show_detail(f'Failure reported by: {notice["agent"]}\n\nWork:\n{notice["work"]}\n\nResult:\n{notice["result"]}')
                self.status.set("Notice is a participant report; it is not independently verified")
            self.update_controls()
            return
        self.show_decision(selected_item)

    def show_decision(self, selected_item):
        if self.current is None or self.current["id"] != selected_item["id"]:
            self.save_reply_draft()
            self.message_current = None
            self.save_answer_draft()
            self.custom.delete(0, "end")
            self.custom.insert(0, self.answer_drafts.get(selected_item["id"], ""))
        self.current = selected_item
        request = self.current["request"]
        labels = [("Requester", request.get("agent")), ("Question", request.get("question")),
                  ("Context", request.get("context")), ("Explanation", request.get("explanation")),
                  ("Reason", request.get("reason")), ("Action details", request.get("action_detail")),
                  ("Recommendation (option index)", request.get("recommendation")),
                  ("Effective importance", self.current.get("importance"))]
        if "project_id" in self.current:
            labels.append(("Project", self.current["project_id"] if self.current["project_id"] is not None else "(none)"))
        else:
            labels.append(("Project", "unknown; refresh the decision queue"))
        self.show_detail("\n\n".join(f"{label}:\n{value}" for label, value in labels if value is not None and value != ""))
        self.options.delete(0, "end")
        for index, value in enumerate(request["options"]):
            self.options.insert("end", f"{index}: {value}")
        self.status.set(f'Selected decision {self.current["id"]}; review before answering')
        self.update_controls()

    def discard_answer_draft(self):
        selection = self.listbox.curselection()
        if self.busy or self.mode != "drafts" or not selection:
            return
        decision_id = self.items[selection[0]]["id"]
        if messagebox.askyesno("Discard decision draft?", f"Discard the unsent custom answer for decision #{decision_id}?", parent=self.root):
            self.answer_drafts.pop(decision_id, None)
            self.load_page(0)

    def check_message_response(self):
        selection = self.listbox.curselection()
        if (self.busy or self.mode not in ("messages", "waiting") or self.inspected_message_id is None
                or not self.inspected_message_expects_reply or not selection or selection[0] >= len(self.items)
                or self.items[selection[0]].get("id") != self.inspected_message_id):
            self.status.set("Select and inspect a reply-expecting message first")
            return
        message_id = self.inspected_message_id
        original = self.inspected_message_detail
        def loaded(result):
            response = result.get("response")
            if type(result.get("id")) is not int or result["id"] != message_id or "response" not in result:
                self.status.set("Invalid response lookup; refresh before relying on it")
                return
            if response is None:
                self.show_detail(original + "\n\nNo response recorded at this snapshot. This does not establish a delivery failure or absence.")
                self.status.set("No response recorded; delivery status remains unknown")
                return
            if (not isinstance(response, dict) or type(response.get("id")) is not int or response["id"] <= 0
                    or not isinstance(response.get("message"), dict)
                    or not isinstance(response["message"].get("sender"), str)
                    or not isinstance(response["message"].get("body"), str)):
                self.status.set("Invalid response lookup; refresh before relying on it")
                return
            message = response["message"]
            self.show_detail(original + f'\n\nRecorded response #{response["id"]} from {message["sender"]}:\n{message["body"]}\n\nResponse context:\n{message.get("context") or "(none)"}')
            self.status.set("Recorded response shown; refresh to reconcile later changes")
        self.submit({"op": "get_message_response", "id": message_id}, loaded)

    def open_message_receipts(self):
        selection = self.listbox.curselection()
        if (self.busy or self.mode not in ("messages", "waiting") or self.inspected_message_id is None
                or not selection or selection[0] >= len(self.items)
                or self.items[selection[0]].get("id") != self.inspected_message_id):
            self.status.set("Select and inspect a message first")
            return
        self.save_reply_draft()
        self.receipts_message_id = self.inspected_message_id
        self.inspected_message_id = None
        self.mode = "receipts"
        self.message_current = None
        self.current = None
        self.load_page(0)
        self.update_controls()

    def begin_association(self):
        selection = self.listbox.curselection()
        if (self.busy or self.project_update_unknown or self.mode != "decisions" or self.current is None
                or not selection or selection[0] >= len(self.items) or self.items[selection[0]] is not self.current
                or "project_id" not in self.current):
            self.status.set("Select a decision with known project state; refresh if needed")
            return
        decision = self.current
        project = decision["project_id"]
        if (type(decision.get("id")) is not int or decision["id"] <= 0
                or (project is not None and (not isinstance(project, str) or not project.strip()))
                or not isinstance(decision.get("request"), dict) or not isinstance(decision["request"].get("question"), str)):
            self.status.set("Invalid decision or project state; refresh before changing")
            return
        self.save_answer_draft()
        self.association_decision = {"id": decision["id"], "question": decision["request"]["question"]}
        self.association_expected = project
        self.association_valid = True
        self.association_operation = None
        self.association_target.configure(state="normal")
        self.association_target.delete(0, "end")
        if project is not None:
            self.association_target.insert(0, project)
        self.association_header.set(f'Decision #{decision["id"]}; review the full question below')
        self.mode = "association"
        self.update_controls()
        self.status.set("Choose a project ID or leave empty to remove the association")

    def prepare_association(self):
        if self.busy or self.project_update_unknown or self.mode != "association" or not self.association_valid or self.association_operation is not None:
            return
        text = self.association_target.get()
        target = text if text else None
        try:
            invalid = target is not None and (not target.strip() or len(target.encode("utf-8")) > 128)
        except UnicodeError:
            invalid = True
        if invalid:
            self.status.set("Project ID must be nonblank and at most 128 UTF-8 bytes")
            return
        if target == self.association_expected:
            self.status.set("Project association is unchanged")
            return
        operation = {"op": "associate_decision_if", "id": self.association_decision["id"], "expected_project_id": self.association_expected, "project_id": target}
        self.association_operation = operation
        self.association_review.configure(state="normal")
        self.association_review.delete("1.0", "end")
        self.association_review.insert("1.0", json.dumps({"decision": self.association_decision, "before_project_id": self.association_expected, "after_project_id": target}, ensure_ascii=True, indent=2))
        self.association_review.configure(state="disabled")
        self.update_controls()
        self.status.set("Review the decision ID, question and project change, then explicitly confirm")

    def reedit_association(self):
        if self.busy or self.project_update_unknown or self.mode != "association":
            return
        self.association_operation = None
        self.update_controls()
        self.status.set("Change not sent; edit and review again")

    def confirm_association(self):
        if self.busy or self.project_update_unknown or self.mode != "association" or not self.association_valid or self.association_operation is None:
            return
        operation = self.association_operation
        def accepted(_result):
            self.association_valid = False
            self.association_operation = None
            self.status.set("Association acknowledged; refresh the decision queue")
        self.submit(operation, accepted, project_updating=True)

    def release_association_lock(self):
        if self.busy or not self.project_update_unknown or self.mode != "association":
            return
        if messagebox.askyesno("Release uncertain association?", "The earlier change may still complete and race a later action. Release the lock and refresh the decision before another change?", parent=self.root):
            if self.busy or self.mode != "association" or not self.project_update_unknown:
                return
            self.project_update_unknown = False
            self.association_valid = False
            self.association_operation = None
            self.status.set("Lock released; earlier change may still complete. Refresh before another change.")
            self.update_controls()

    def begin_project_create(self):
        if self.busy or self.project_update_unknown or self.mode != "projects":
            return
        self.save_reply_draft()
        self.save_answer_draft()
        self.project_create_valid = True
        self.project_create_operation = None
        self.mode = "project_create"
        self.update_controls()
        self.status.set("Enter project fields, then review before creating")

    def prepare_project_create(self):
        if self.busy or self.project_update_unknown or self.mode != "project_create" or not self.project_create_valid or self.project_create_operation is not None:
            return
        project_id = self.project_create_id.get()
        description = self.project_create_description.get("1.0", "end-1c")
        status, priority = self.project_create_status.get(), self.project_create_priority.get()
        try:
            id_size = len(project_id.encode("utf-8"))
            operation = {"op": "create_project", "id": project_id, "description": description, "status": status, "priority": int(priority)}
            size = len(json.dumps(operation, ensure_ascii=False).encode("utf-8")) + 128
        except (UnicodeError, ValueError):
            self.status.set("Project fields cannot be encoded or have an invalid priority")
            return
        if not project_id.strip() or id_size > 128 or status not in ("in_progress", "blocked", "completed") or priority not in tuple(str(n) for n in range(6)):
            self.status.set("Choose a valid project ID, status and priority")
            return
        if size > MAX_REQUEST:
            self.status.set("Project creation exceeds the request size limit")
            return
        self.project_create_operation = operation
        self.project_create_review.configure(state="normal")
        self.project_create_review.delete("1.0", "end")
        self.project_create_review.insert("1.0", json.dumps(operation, ensure_ascii=True, indent=2))
        self.project_create_review.configure(state="disabled")
        self.update_controls()
        self.status.set("Review the full project fields, then explicitly confirm")

    def reedit_project_create(self):
        if self.busy or self.project_update_unknown or self.mode != "project_create":
            return
        self.project_create_operation = None
        self.update_controls()
        self.status.set("Project not sent; edit and review again")

    def confirm_project_create(self):
        if self.busy or self.project_update_unknown or self.mode != "project_create" or not self.project_create_valid or self.project_create_operation is None:
            return
        operation = self.project_create_operation
        def accepted(_result):
            self.project_create_valid = False
            self.project_create_operation = None
            self.project_create_id.configure(state="normal")
            self.project_create_id.delete(0, "end")
            self.project_create_description.configure(state="normal")
            self.project_create_description.delete("1.0", "end")
            self.status.set("Project creation acknowledged; refresh the project view")
        self.submit(operation, accepted, project_updating=True)

    def release_project_create_lock(self):
        if self.busy or not self.project_update_unknown or self.mode != "project_create":
            return
        if messagebox.askyesno("Release uncertain project creation?", "The earlier creation may still complete. Release the lock, then inspect the project ID before another attempt?", parent=self.root):
            if self.busy or self.mode != "project_create" or not self.project_update_unknown:
                return
            self.project_update_unknown = False
            self.project_create_valid = False
            self.project_create_operation = None
            self.status.set("Lock released; earlier creation may still complete. Inspect the project ID before another attempt.")
            self.update_controls()

    def save_project_edit_draft(self):
        if self.mode == "project_edit" and self.project_edit_valid and self.project_edit_id is not None:
            self.project_edit_drafts[self.project_edit_id] = {
                "description": self.project_edit_description.get("1.0", "end-1c"),
                "status": self.project_edit_status.get(), "priority": self.project_edit_priority.get(),
            }

    def begin_project_edit(self):
        selection = self.listbox.curselection()
        if (self.busy or self.mode != "projects" or self.project_current is None or not selection
                or selection[0] >= len(self.items) or self.items[selection[0]] is not self.project_current):
            self.status.set("Select and review a project before editing")
            return
        item = self.project_current
        if (not isinstance(item.get("id"), str) or not item["id"].strip()
                or not isinstance(item.get("description"), str)
                or item.get("status") not in ("in_progress", "blocked", "completed")
                or type(item.get("priority")) is not int or not 0 <= item["priority"] <= 5):
            self.status.set("Invalid project fields; refresh before editing")
            return
        self.save_reply_draft()
        self.save_answer_draft()
        self.project_edit_id = item["id"]
        self.project_edit_expected = {key: item[key] for key in ("description", "status", "priority")}
        saved = self.project_edit_drafts.get(self.project_edit_id)
        draft = saved if saved is not None else self.project_edit_expected
        self.project_edit_description.configure(state="normal")
        self.project_edit_description.delete("1.0", "end")
        self.project_edit_description.insert("1.0", draft["description"])
        self.project_edit_status.set(draft["status"])
        self.project_edit_priority.set(str(draft["priority"]))
        self.project_edit_review.configure(state="normal")
        self.project_edit_review.delete("1.0", "end")
        self.project_edit_review.configure(state="disabled")
        self.project_edit_header.set(f'Edit project {self.project_edit_id!r}; changes require a fresh comparison')
        self.project_edit_valid = True
        self.project_edit_operation = None
        self.current = None
        self.message_current = None
        self.mode = "project_edit"
        self.update_controls()
        self.status.set("Edit fields, then review the complete before/after values")

    def prepare_project_update(self):
        if self.busy or self.project_update_unknown or self.mode != "project_edit" or not self.project_edit_valid or self.project_edit_operation is not None:
            return
        status, priority = self.project_edit_status.get(), self.project_edit_priority.get()
        if status not in ("in_progress", "blocked", "completed") or priority not in tuple(str(n) for n in range(6)):
            self.status.set("Choose a valid status and priority")
            return
        replacement = {"description": self.project_edit_description.get("1.0", "end-1c"), "status": status, "priority": int(priority)}
        if replacement == self.project_edit_expected:
            self.status.set("No project fields changed")
            return
        operation = {"op": "update_project_if", "id": self.project_edit_id,
                     "expected": self.project_edit_expected.copy(), "replacement": replacement}
        try:
            size = len(json.dumps(operation, ensure_ascii=False).encode("utf-8")) + 128
        except (UnicodeError, ValueError):
            self.status.set("Project fields cannot be encoded")
            return
        if size > MAX_REQUEST:
            self.status.set("Project update exceeds the request size limit")
            return
        self.save_project_edit_draft()
        self.project_edit_operation = operation
        self.project_edit_review.configure(state="normal")
        self.project_edit_review.delete("1.0", "end")
        self.project_edit_review.insert("1.0", json.dumps({"project_id": self.project_edit_id, "before": self.project_edit_expected, "after": replacement}, ensure_ascii=True, indent=2))
        self.project_edit_review.configure(state="disabled")
        self.update_controls()
        self.status.set("Review the full before/after values, then explicitly confirm")

    def reedit_project_update(self):
        if self.busy or self.project_update_unknown or self.mode != "project_edit":
            return
        self.project_edit_operation = None
        self.update_controls()
        self.status.set("Update not sent; edit and review again")

    def confirm_project_update(self):
        if self.busy or self.project_update_unknown or self.mode != "project_edit" or not self.project_edit_valid or self.project_edit_operation is None:
            return
        operation = self.project_edit_operation
        def accepted(_result):
            self.project_edit_drafts.pop(operation["id"], None)
            self.project_edit_valid = False
            self.project_edit_operation = None
            self.status.set("Project update acknowledged; refresh the project view")
        self.submit(operation, accepted, project_updating=True)

    def release_project_update_lock(self):
        if self.busy or not self.project_update_unknown or self.mode != "project_edit":
            return
        if messagebox.askyesno("Release uncertain project update?", "The earlier update may still complete and race a later action. Release the lock and refresh the project before another update?", parent=self.root):
            if self.busy or self.mode != "project_edit" or not self.project_update_unknown:
                return
            self.project_update_unknown = False
            self.project_edit_valid = False
            self.project_edit_operation = None
            self.status.set("Lock released; earlier update may still complete. Refresh the project before another update.")
            self.update_controls()

    def start_decision_reply(self):
        selection = self.listbox.curselection()
        if (self.busy or self.reply_retry is not None or self.mode != "decisions" or self.current is None
                or not selection or selection[0] >= len(self.items) or self.items[selection[0]] is not self.current):
            self.status.set("Select and inspect a decision before replying")
            return
        decision = self.current
        request = decision.get("request")
        if (type(decision.get("id")) is not int or decision["id"] <= 0 or not isinstance(request, dict)
                or not isinstance(request.get("agent"), str) or not request["agent"].strip()
                or not isinstance(request.get("question"), str)):
            self.status.set("Decision requester or source is unavailable")
            return
        self.save_reply_draft()
        self.message_current = {"kind": "decision", "id": decision["id"], "sender": request["agent"], "question": request["question"]}
        self.reply_target.set(f'Reply to {request["agent"]} · decision #{decision["id"]} (does not resolve it)')
        self.reply_text.configure(state="normal")
        self.reply_text.delete("1.0", "end")
        self.reply_text.insert("1.0", self.reply_drafts.get(("decision", decision["id"]), ""))
        self.update_controls()
        self.status.set("Write a linked reply, then review source and destination")

    def review_decision_reply(self, body):
        source = self.message_current
        selection = self.listbox.curselection()
        if (self.mode != "decisions" or self.current is None or not selection or selection[0] >= len(self.items)
                or self.items[selection[0]] is not self.current or self.current.get("id") != source["id"]
                or self.current.get("request", {}).get("agent") != source["sender"]):
            self.status.set("Decision selection changed; inspect the source again")
            return
        operation = {"op": "send_followup", "identity": uuid.uuid4().hex,
                     "kind": "decision", "source_id": source["id"],
                     "recipient": source["sender"], "body": body}
        try:
            size = len(json.dumps(operation, ensure_ascii=False).encode("utf-8")) + 128
        except (UnicodeError, ValueError):
            self.status.set("Reply cannot be encoded")
            return
        if size > MAX_REQUEST:
            self.status.set("Reply exceeds the request size limit")
            return
        self.decision_reply_operation = operation
        self.decision_reply_review.configure(state="normal")
        self.decision_reply_review.delete("1.0", "end")
        self.decision_reply_review.insert("1.0", json.dumps({"decision_id": source["id"], "question": source["question"],
                                       "recipient": source["sender"], "reply": body}, ensure_ascii=True, indent=2))
        self.decision_reply_review.configure(state="disabled")
        self.mode = "decision_reply_review"
        self.update_controls()
        self.status.set("Review the complete source, destination and reply before confirming")

    def confirm_decision_reply(self):
        if self.busy or self.mode != "decision_reply_review" or self.reply_retry is not None or self.decision_reply_operation is None:
            return
        self.reply_retry = self.decision_reply_operation
        self.retry_message_reply()

    def reedit_decision_reply(self):
        if self.busy or self.mode != "decision_reply_review" or self.reply_retry is not None:
            return
        self.decision_reply_operation = None
        self.mode = "decisions"
        self.update_controls()
        self.status.set("Reply not sent; edit and review again")

    def start_project_reply(self, result):
        if self.busy or self.reply_retry is not None or self.mode != "projects" or self.project_current is None:
            return
        report = self.project_current
        report_id = report.get("final_report_id" if result else "latest_report_id")
        author = report.get("result_author" if result else "report_author")
        if type(report_id) is not int or report_id <= 0 or not isinstance(author, str) or not author.strip():
            self.status.set("Report author or source is unavailable")
            return
        self.save_reply_draft()
        self.message_current = {"kind": "project_report", "id": report_id, "sender": author}
        self.reply_target.set(f'Reply to {author} · project report #{report_id} (does not change project state)')
        self.reply_text.configure(state="normal")
        self.reply_text.delete("1.0", "end")
        self.reply_text.insert("1.0", self.reply_drafts.get(("project_report", report_id), ""))
        self.update_controls()

    def recover_selected_claim(self):
        if self.busy or self.claim_retry is not None or self.mode != "claims" or self.claim_current is None:
            return
        claim = self.claim_current
        selection = self.listbox.curselection()
        if (claim.get("state") != "active" or not selection or selection[0] >= len(self.items)
                or self.items[selection[0]] is not claim):
            self.status.set("Review the selected claim before recovery")
            return
        work_id = self.claims_work_id
        participant, generation = claim["participant"], claim["generation"]
        prompt = f'Recover participant {participant!r}, generation {generation}, on shared work #{work_id}? Recovery does not release other active claims. The item may resolve if its completion condition is met.'
        if not messagebox.askyesno("Recover claim?", prompt, parent=self.root):
            return
        selection = self.listbox.curselection()
        if (self.mode != "claims" or self.claims_work_id != work_id or self.claim_current is not claim
                or not selection or selection[0] >= len(self.items) or self.items[selection[0]] is not claim):
            self.status.set("Selection changed; review the claim again")
            return
        self.claim_retry = {"op": "recover_claim", "id": work_id, "participant": participant, "generation": generation, "identity": uuid.uuid4().hex}
        self.retry_claim_recovery()

    def retry_claim_recovery(self):
        if self.claim_retry is None or self.busy:
            return
        def accepted(result):
            self.claim_retry = None
            self.claim_current = None
            self.items = []
            self.offset = 0
            self.next_offset = None
            self.listbox.delete(0, "end")
            self.show_detail("")
            self.status.set("Claim recovery accepted; item resolved" if result.get("resolved") is True else "Claim recovery accepted; refresh to inspect current state")
        self.submit(self.claim_retry, accepted, recovering=True)

    def discard_claim_retry(self):
        if self.busy or self.claim_retry is None:
            return
        if messagebox.askyesno("Discard recovery retry?", "Recovery may already have been accepted. Discard the retry identity and refresh before further action?", parent=self.root):
            self.claim_retry = None
            self.claim_current = None
            self.items = []
            self.offset = 0
            self.next_offset = None
            self.listbox.delete(0, "end")
            self.show_detail("")
            self.status.set("Recovery outcome may be unknown; refresh claims before acting")
            self.update_controls()

    def open_project_decision(self):
        if self.busy or self.mode != "projects" or self.project_current is None:
            return
        self.open_linked_decision(self.project_current.get("pending_decision"))

    def open_work_decision(self):
        if self.busy or self.mode != "work" or self.work_current is None:
            return
        self.open_linked_decision(self.work_current.get("pending_decision"))

    def open_linked_decision(self, decision_id):
        if type(decision_id) is not int or decision_id <= 0:
            return
        self.save_answer_draft()
        self.current = None
        self.show_detail(f"Loading linked decision #{decision_id}…")
        def loaded(result):
            decisions = result.get("decisions", [])
            if not decisions or decisions[0].get("id") != decision_id:
                self.show_detail("")
                self.status.set("Linked decision unavailable; refresh source")
            elif ("answer" not in decisions[0] or not isinstance(decisions[0].get("request"), dict)
                  or not isinstance(decisions[0]["request"].get("question"), str)
                  or not isinstance(decisions[0]["request"].get("options"), list)):
                self.show_detail("")
                self.status.set("Invalid linked decision response; refresh source")
            elif decisions[0]["answer"] is not None:
                self.show_detail(f"Decision #{decision_id} is no longer pending: {decisions[0]['answer']}")
                self.status.set("Linked decision already resolved; refresh source")
            else:
                self.show_decision(decisions[0])
        self.submit({"op": "history_page", "kind": "decision", "id": decision_id, "section": "decisions", "root_first": True}, loaded)

    def answer(self):
        selected = self.options.curselection()
        if self.current is None or not selected:
            self.status.set("Select a decision and an option first")
            return
        self.send_answer({"op": "answer", "id": self.current["id"], "index": selected[0]})

    def answer_custom(self):
        value = self.custom.get()
        if self.current is None or not value.strip():
            self.status.set("Select a decision and enter a custom answer first")
            return
        self.send_answer({"op": "answer_custom", "id": self.current["id"], "value": value})

    def send_instruction(self):
        if self.busy or self.compose_retry is not None or self.mode != "compose":
            return
        channel, recipient = self.compose_channel.get(), self.compose_recipient.get()
        body = self.compose_text.get("1.0", "end-1c")
        if not channel.strip() or not body.strip() or (recipient and not recipient.strip()):
            self.status.set("Enter a channel, message and valid recipient")
            return
        target = {"kind": "participant", "name": recipient} if recipient else {"kind": "group"}
        self.compose_retry = {"op": "send_message", "message": {"identity": uuid.uuid4().hex,
                              "channel": channel, "sender": "operator", "target": target, "body": body}}
        self.retry_instruction()

    def send_shared_work(self):
        if self.busy or self.compose_retry is not None or self.mode != "compose_work":
            return
        body = self.shared_compose_text.get("1.0", "end-1c")
        if not body.strip():
            self.status.set("Enter shared work before submitting")
            return
        self.compose_retry = {"op": "submit_work", "work": {"identity": uuid.uuid4().hex, "body": body}}
        self.retry_instruction()

    def retry_instruction(self):
        if self.compose_retry is None or self.busy:
            return
        def accepted(result):
            shared = self.compose_retry["op"] == "submit_work"
            self.compose_retry = None
            draft = self.shared_compose_text if shared else self.compose_text
            draft.configure(state="normal")
            draft.delete("1.0", "end")
            self.status.set(f'Shared work {result["id"]} accepted; no claim is implied' if shared else f'Instruction {result["id"]} accepted; recipient reading is not confirmed')
        self.submit(self.compose_retry, accepted, sending=True)

    def discard_instruction_retry(self):
        if self.busy or self.compose_retry is None:
            return
        if messagebox.askyesno("Discard submission retry?", "The submission may already have been accepted. Discard the retained retry identity?", parent=self.root):
            self.compose_retry = None
            self.status.set("Submission outcome may still be unknown; inspect the relevant records before sending again")
            self.update_controls()

    def send_message_reply(self):
        if self.busy or self.reply_retry is not None or self.message_current is None:
            return
        body = self.reply_text.get("1.0", "end-1c")
        if not body.strip():
            self.status.set("Enter a reply before sending")
            return
        kind, source_id = self.message_current.get("kind", "message"), self.message_current["id"]
        self.reply_drafts[(kind, source_id)] = body
        if kind == "decision":
            self.review_decision_reply(body)
            return
        if kind == "project_report":
            self.reply_retry = {"op": "reply_project_report", "identity": uuid.uuid4().hex,
                                "report_id": source_id, "recipient": self.message_current["sender"], "body": body}
        else:
            self.reply_retry = {"op": "reply_message", "reply": {"identity": uuid.uuid4().hex,
                                "request_id": source_id, "sender": "operator", "body": body}}
        self.retry_message_reply()

    def retry_message_reply(self):
        if self.reply_retry is None or self.busy:
            return
        def accepted(result):
            if self.reply_retry["op"] == "send_followup":
                key = ("decision", self.reply_retry["source_id"])
                effect = "it does not resolve the decision"
                self.decision_reply_operation = None
            elif self.reply_retry["op"] == "reply_project_report":
                key = ("project_report", self.reply_retry["report_id"])
                effect = "it does not change project state"
            else:
                key = ("message", self.reply_retry["reply"]["request_id"])
                effect = "it does not mark the request handled"
            self.reply_drafts.pop(key, None)
            self.reply_retry = None
            self.message_current = None
            self.reply_target.set("Reply accepted; select another source")
            self.status.set(f'Reply {result["id"]} accepted; {effect}')
        self.submit(self.reply_retry, accepted, replying=True)

    def discard_message_reply(self):
        if self.busy or self.reply_retry is None:
            return
        if messagebox.askyesno("Discard reply retry?", "The reply may already have been accepted. Discard the retained retry identity?", parent=self.root):
            self.reply_retry = None
            self.decision_reply_operation = None
            self.message_current = None
            self.reply_target.set("Retry discarded; inspect the request before sending again")
            self.status.set("Reply outcome may still be unknown")
            self.update_controls()

    def send_feedback(self, unhelpful):
        if self.busy or self.feedback_retry is not None or self.source_current is None:
            return
        note = self.feedback_note.get()
        if len(self.source_current.encode("utf-8")) > 256 or len(note.encode("utf-8")) > 4096:
            self.status.set("Source must fit 256 bytes and note must fit 4096 bytes")
            return
        if unhelpful and not note.strip():
            self.status.set("Enter a reason before marking a source unhelpful")
            return
        self.feedback_retry = {"op": "set_source_feedback", "identity": uuid.uuid4().hex,
                               "source": self.source_current, "unhelpful": unhelpful, "note": note}
        self.retry_feedback()

    def retry_feedback(self):
        if self.feedback_retry is None or self.busy:
            return
        def accepted(_result):
            self.feedback_retry = None
            self.status.set("Feedback recorded; refresh to see current state")
        self.submit(self.feedback_retry, accepted, feedback=True)

    def check_answer(self):
        if self.unknown_id is None:
            return
        decision_id = self.unknown_id
        def checked(result):
            answer = result.get("answer")
            superseded = result.get("superseded_message_id")
            valid_answer = answer is None or (isinstance(answer, dict)
                and answer.get("type") in ("suggested", "custom")
                and isinstance(answer.get("value"), str))
            valid_supersession = superseded is None or (type(superseded) is int and superseded > 0)
            if (type(result.get("id")) is not int or result["id"] != decision_id
                    or "answer" not in result or not valid_answer or not valid_supersession
                    or answer is not None and superseded is not None):
                self.status.set("Invalid status response; answer outcome remains unknown")
                return
            if answer is not None:
                self.unknown_id = None
                self.show_detail(f"Decision {decision_id} was answered:\n{answer}")
                self.status.set("Answer recorded; refresh to update the queue")
                self.current = None
                self.custom.delete(0, "end")
            elif superseded is not None:
                self.unknown_id = None
                self.show_detail(f"Decision {decision_id} was superseded by message {superseded}.")
                self.status.set("Decision superseded; inspect the linked message")
                self.current = None
                self.custom.delete(0, "end")
            else:
                self.status.set("No answer recorded at this check; the earlier submission may still complete. Answer controls remain locked.")
        self.submit({"op": "decision_status", "id": decision_id, "include_supersession": True}, checked)

    def abandon_uncertain_answer(self):
        if self.busy or self.unknown_id is None:
            return
        if messagebox.askyesno("Release uncertain answer lock?", "The earlier answer may still complete. Releasing the lock allows another answer, which could race it. Continue?", parent=self.root):
            self.unknown_id = None
            self.status.set("Lock released; the earlier answer may still complete")
            self.update_controls()

    def send_answer(self, operation):
        if self.busy or self.unknown_id is not None:
            return
        self.save_answer_draft()
        def answered(result):
            if operation["op"] == "answer_custom":
                self.answer_drafts.pop(operation["id"], None)
            self.status.set(f'Answer accepted for decision {result["id"]}; refresh to update the queue')
            self.current = None
            self.custom.delete(0, "end")
        self.submit(operation, answered, answering=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("address", help="trusted service host:port")
    parser.add_argument("--stale-after", type=positive_seconds, default=3600, metavar="SECONDS", help="project report age threshold (default 3600)")
    args = parser.parse_args()
    root = tk.Tk()
    OperatorApp(root, args.address, stale_after=args.stale_after)
    root.mainloop()


if __name__ == "__main__":
    main()
