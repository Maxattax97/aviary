#!/usr/bin/env python3
"""Execute the portable skill's shell examples against a local service."""

import json
import os
import re
import shutil
import sqlite3
import subprocess
import tempfile
from pathlib import Path

from support import BINARY, Service


def main() -> None:
    with tempfile.TemporaryDirectory(prefix="aviary-installed-skill-") as directory:
        installed = Path(directory) / "aviary"
        shutil.copy2(BINARY, installed)
        skill = subprocess.run([str(installed), "skill"], cwd=directory, text=True, capture_output=True, check=True).stdout
        run_examples(directory, skill)


def extract_examples(skill: str) -> list[str]:
    blocks = re.findall(r"```sh\n(.*?)\n```", skill, re.DOTALL)
    markers = ('"op":"submit"', 'report_project_work', 'inspect-proposal', 'join-all',
               'send_message', 'inbox_next', 'report_project_work')
    if len(blocks) != len(markers):
        raise AssertionError(f"Expected {len(markers)} executable examples, found {len(blocks)}")
    for index, marker in enumerate(markers):
        if marker not in blocks[index]:
            raise AssertionError(f"Example {index} must contain {marker!r}")
    return blocks


def run_examples(directory: str, skill: str) -> None:
    blocks = extract_examples(skill)
    with Service() as service:
        service.call(
            {
                "op": "create_channel",
                "channel": {
                    "name": "team",
                    "members": ["agent-a", "agent-b"],
                },
            }
        )
        env = dict(
            os.environ,
            PATH=f"{directory}:{os.environ.get('PATH', '')}",
            AVIARY_ADDR=service.address,
            AVIARY_AGENT="agent-a",
            AVIARY_CHANNEL="team",
            AVIARY_RECIPIENT="agent-b",
        )

        def run_example(index: int, identity: str) -> list[dict]:
            env["AVIARY_KEY"] = identity
            result = subprocess.run(
                ["/bin/sh", "-eu", "-c", blocks[index]],
                env=env,
                cwd=directory,
                text=True,
                capture_output=True,
                timeout=15,
                check=True,
            )
            return [json.loads(line) for line in result.stdout.splitlines()]

        decision = run_example(0, "skill-decision")
        assert len(decision) == 2
        assert decision[0]["id"] == decision[1]["id"]
        assert decision[1]["answer"] is None
        authored = service.call({"op": "operator_record_snapshot", "kind": "decision", "id": decision[0]["id"]})["record"]["request"]
        assert authored["question"] == "Should agent-a publish the report?"
        assert authored["options"] == [
            "agent-a holds the report unpublished until the operator reviews it",
            "agent-a publishes the report",
        ]
        assert authored["recommendation"] == 1 and authored["reason"] == "The report checks passed"
        custom = "Operator asks agent-a to publish only the summary."
        service.call({"op": "answer_custom", "id": decision[0]["id"], "value": custom})
        recorded = service.call({"op": "operator_record_snapshot", "kind": "decision", "id": decision[0]["id"]})["record"]
        assert recorded["request"] == authored
        assert recorded["answer"] == {"type": "custom", "value": custom}

        service.call({"op": "create_project", "id": "skill-build",
                      "description": "Skill build", "status": "in_progress", "priority": 2})
        env["AVIARY_PROJECT"] = "skill-build"
        [result] = run_example(1, "skill-project-result")
        assert result["project_id"] == "skill-build"
        assert result["author"] == "agent-a"
        assert result["result"] == "Passed; artifact: build.tar"

        setup = run_example(3, "unused")
        assert setup == [{"channel": "all", "participant": "agent-a"}]
        assert run_example(3, "unused") == setup

        proposal_root = service.call({"op": "submit", "request": {"identity": "skill-proposal-root", "agent": "agent-a", "question": "Original question?", "options": ["yes", "no"]}})["id"]
        proposal_id = service.call({"op": "propose_decision_revision", "identity": "skill-proposal", "decision_id": proposal_root, "recipient": "agent-a", "proposal": {"question": "Revised question?", "explanation": None, "context": None, "action_detail": None, "options": ["yes", "no"], "recommendation": None, "reason": None}})["id"]
        env["AVIARY_MESSAGE_ID"] = str(proposal_id)
        [proposal] = run_example(2, "unused")
        assert proposal["message_id"] == proposal_id and proposal["decision_id"] == proposal_root
        assert proposal["proposal"]["question"] == "Revised question?"
        assert proposal["original"]["request"]["question"] == "Original question?"
        assert proposal["original"]["answer"] is None

        env.update(AVIARY_AFTER="0", AVIARY_EVENT_AFTER="0", AVIARY_DECISION_ID=str(proposal_root), AVIARY_REQUEST_ID=str(proposal_id))
        inbox_next, events, decision_status, response = run_example(5, "unused")
        assert inbox_next["message"]["id"] == proposal_id
        assert isinstance(events["events"], list)
        assert decision_status["id"] == proposal_root and decision_status["answer"] is None
        assert response["id"] == proposal_id and response["response"] is None

        message = run_example(4, "skill-message")
        assert message[0]["id"] == message[1]["messages"][0]["id"]
        assert message[1]["messages"][0]["message"]["body"] == "Please review"

        def installed_call(operation: dict) -> dict:
            result = subprocess.run(
                [str(Path(directory) / "aviary"), "call", service.address, json.dumps(operation)],
                cwd=directory, text=True, capture_output=True, timeout=15, check=True,
            )
            return json.loads(result.stdout)

        root = installed_call({"op": "send_message", "message": {
            "identity": "skill-peer-root", "channel": "team", "sender": "agent-a",
            "target": {"kind": "participant", "name": "agent-b"}, "body": "Question",
            "expects_reply": True,
        }})["id"]
        answer = installed_call({"op": "reply_message", "reply": {
            "identity": "skill-peer-answer", "request_id": root, "sender": "agent-b", "body": "Answer",
        }})["id"]
        followup = {"op": "send_peer_followup", "identity": "skill-peer-next", "parent_id": answer,
                    "sender": "agent-b", "body": "Clarify"}
        accepted = installed_call(followup)
        assert installed_call(followup) == accepted
        installed_call({"op": "reply_message", "reply": {
            "identity": "skill-peer-reply", "request_id": accepted["id"], "sender": "agent-a", "body": "Details",
        }})
        exchange = installed_call({"op": "peer_exchange_page", "id": accepted["id"]})
        assert exchange["root_id"] == root
        assert [item["kind"] for item in exchange["messages"]] == ["root", "response", "followup", "response"]
        capability = {"op": "publish_capabilities", "identity": "skill-capability", "kind": "participant", "name": "agent-b", "capabilities": ["review"]}
        assert installed_call(capability) == installed_call(capability)
        found = installed_call({"op": "discover_capabilities", "capability": "review"})["matches"]
        assert len(found) == 1 and found[0]["name"] == "agent-b" and found[0]["availability"] == "unknown"
        installed_call({"op": "create_project", "id": "release", "description": "Release", "status": "blocked", "priority": 3})
        env["AVIARY_PROJECT"] = "release"
        env["AVIARY_NEXT_OWNER"] = "agent-b"
        handoff = run_example(6, "skill-project-handoff")
        assert handoff[0]["projects"][0]["status"] == "blocked"
        assert handoff[1]["owners"] == ["agent-b"]
        assert run_example(6, "skill-project-handoff")[1] == handoff[1]
        current = installed_call({"op": "active_projects_page"})["projects"][0]
        assert current["status"] == "blocked" and current["owners"] == ["agent-b"]
        assert current["latest_update"] == "Review complete; agent-b owns the release handoff"
        assert installed_call({"op": "active_projects_page"})["projects"][0] == current
        with sqlite3.connect(Path(service.directory.name) / "state.sqlite") as db:
            assert db.execute("SELECT COUNT(*) FROM project_work_reports WHERE identity=?", ("skill-project-handoff",)).fetchone()[0] == 1
        failure = service.run({"op": "get", "id": 999999})
        assert failure.returncode != 0 and "request not found" in failure.stderr
    print("Skill examples: decision, project result, proposal inspection, message recovery, peer exchange, capability and project handoff passed")


if __name__ == "__main__":
    main()
