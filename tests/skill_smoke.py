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
        run_native_workflow(installed, skill)


def run_native_workflow(installed: Path, skill: str) -> None:
    guidance = skill.split("## Supervise an agent inbox", 1)[1].split("## Recover after", 1)[0]
    for command in ("track decision", "wait --announce-presence", "start-effect",
                    "effect-status", "finish-effect", "ack BATCH"):
        assert command in guidance, command
    with Service() as service:
        def workflow(*args, store=None):
            prefix = [str(installed), "agent-workflow", service.address, "skill-agent"]
            if store is not None:
                prefix.extend(["--store", store])
            return json.loads(subprocess.check_output([*prefix, *args], timeout=10))

        subprocess.run([str(installed), "join-all", service.address, "skill-agent"],
                       check=True, capture_output=True, timeout=10)
        store = workflow("store")["store"]
        assert workflow("init", "--after", "0", store=store)["cursor"] == 0
        decision = service.call({"op": "submit", "request": {
            "identity": "native-skill-delegated", "agent": "delegate",
            "question": "Should skill-agent record the result?", "options": [],
        }})["id"]
        registration = workflow("track", "decision", str(decision), store=store)
        assert registration["requester"] == "delegate"
        service.call({"op": "answer_custom", "id": decision, "value": "Record the result"})
        wake = workflow("wait", "--announce-presence", store=store)
        assert wake["state"] == "new"
        [item] = wake["items"]
        assert item["kind"] == "decision_answered" and item["decision_id"] == decision
        assert workflow("wait", store=store)["state"] == "pending"
        assert workflow("pending", store=store)["items"] == wake["items"]
        reviewed = workflow("drain", store=store)
        assert not reviewed["more"] and not reviewed["items"]
        start = ("start-effect", str(wake["batch"]), "decision", str(decision),
                 "--effect", "record-once", "--reviewed-through", str(reviewed["through"]))
        assert workflow(*start, store=store)["state"] == "started"
        assert workflow(*start, store=store)["state"] == "uncertain"
        # An external fixture with a stable destination stands in for actual work.
        fixture = installed.parent / "native-skill-result"
        with fixture.open("x") as output:
            output.write("verified")
        assert fixture.read_text() == "verified"
        workflow("finish-effect", "decision", str(decision), "--effect", "record-once",
                 "--disposition", "completed", "--detail", "Verified fixture", store=store)
        effect = workflow("effect-status", "decision", str(decision), store=store)
        assert effect["state"] == "completed"
        receipt = workflow("ack", str(wake["batch"]), store=store)
        assert receipt["state"] == "acknowledged"
        assert workflow("ack", str(wake["batch"]), store=store) == receipt
        assert workflow("status", store=store)["state"] == "idle"
    print("Installed native skill workflow: delegated decision, replay, effect receipt and acknowledgment passed")


def extract_examples(skill: str) -> list[str]:
    blocks = re.findall(r"```sh\n(.*?)\n```", skill, re.DOTALL)
    assert skill.startswith("---\nname: aviary\ndescription: ")
    assert "python" not in skill.lower()
    markers = ("join-all", "aviary ask", "aviary send", "aviary reply",
               "inspect-proposal", "inbox_next", "skill-project-result", "skill-project-handoff")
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
            PATH=directory,
            AVIARY_ADDR=service.address,
            AVIARY_AGENT="agent-a",
        )

        def run_example(index: int) -> list[dict]:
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

        def resume(record: dict) -> dict:
            output = subprocess.check_output(
                ["aviary", "agent-write-resume", record["outbox"]], env=env, cwd=directory, timeout=10,
            )
            return json.loads(output)

        store = service.call({"op": "agent_workflow_store"})["store"]
        env["AVIARY_STORE"] = store
        service.call({"op": "agent_workflow", "store": store, "participant": "agent-a",
                      "action": {"kind": "init", "after": 0}})
        setup = run_example(0)
        assert setup == [{"channel": "all", "participant": "agent-a"}]
        assert run_example(0) == setup
        [decision] = run_example(1)
        assert decision["tracking"] == "registered" and resume(decision) == decision
        assert service.call({"op": "get", "id": decision["id"]})["answer"] is None
        authored = service.call({"op": "operator_record_snapshot", "kind": "decision", "id": decision["id"]})["record"]["request"]
        assert authored["question"] == "Should agent-a publish the report?"
        assert authored["options"] == [
            "agent-a holds the report unpublished until the operator reviews it",
            "agent-a publishes the report",
        ]
        assert authored["recommendation"] == 1 and authored["reason"] == "The report checks passed"
        custom = "Operator asks agent-a to publish only the summary."
        service.call({"op": "answer_custom", "id": decision["id"], "value": custom})
        recorded = service.call({"op": "operator_record_snapshot", "kind": "decision", "id": decision["id"]})["record"]
        assert recorded["request"] == authored
        assert recorded["answer"] == {"type": "custom", "value": custom}

        service.call({"op": "create_project", "id": "skill-build",
                      "description": "Skill build", "status": "in_progress", "priority": 2})
        [report] = run_example(6)
        result = report["receipt"]
        assert result["project_id"] == "skill-build"
        assert result["author"] == "agent-a"
        assert result["result"] == "Passed; artifact: build.tar"

        proposal_root = service.call({"op": "submit", "request": {"identity": "skill-proposal-root", "agent": "agent-a", "question": "Original question?", "options": ["yes", "no"]}})["id"]
        proposal_id = service.call({"op": "propose_decision_revision", "identity": "skill-proposal", "decision_id": proposal_root, "recipient": "agent-a", "proposal": {"question": "Revised question?", "explanation": None, "context": None, "action_detail": None, "options": ["yes", "no"], "recommendation": None, "reason": None}})["id"]
        env["AVIARY_MESSAGE_ID"] = str(proposal_id)
        [proposal] = run_example(4)
        assert proposal["message_id"] == proposal_id and proposal["decision_id"] == proposal_root
        assert proposal["proposal"]["question"] == "Revised question?"
        assert proposal["original"]["request"]["question"] == "Original question?"
        assert proposal["original"]["answer"] is None

        env.update(AVIARY_AFTER="0", AVIARY_EVENT_AFTER="0", AVIARY_DECISION_ID=str(proposal_root), AVIARY_REQUEST_ID=str(proposal_id))
        inbox_next, events, decision_status, response = run_example(5)
        assert inbox_next["message"]["id"] == proposal_id
        assert isinstance(events["events"], list)
        assert decision_status["id"] == proposal_root and decision_status["answer"] is None
        assert response["id"] == proposal_id and response["response"] is None

        [message] = run_example(2)
        assert message["tracking"] == "registered"
        env["AVIARY_MESSAGE_ID"] = str(message["id"])
        received = subprocess.run(
            ["aviary", "wait-inbox", service.address, "agent-b", "--after", "0"],
            env=env, text=True, capture_output=True, timeout=10, check=True,
        )
        assert json.loads(received.stdout)["id"] == message["id"]
        assert json.loads(received.stdout)["message"]["body"] == "Please review"
        [handled] = run_example(3)
        assert resume(handled) == handled
        reply = subprocess.run(
            ["aviary", "wait-message", service.address, str(message["id"])],
            env=env, text=True, capture_output=True, timeout=10, check=True,
        )
        assert json.loads(reply.stdout)["response"]["id"] == handled["receipt"]["reply_id"]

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
        assert installed_call({"op": "active_projects_page"})["projects"][0]["status"] == "blocked"
        [handoff] = run_example(7)
        assert handoff["receipt"]["owners"] == ["agent-b"]
        assert resume(handoff) == handoff
        current = installed_call({"op": "active_projects_page"})["projects"][0]
        assert current["status"] == "blocked" and current["owners"] == ["agent-b"]
        assert current["latest_update"] == "Review complete; agent-b owns the release handoff"
        assert installed_call({"op": "active_projects_page"})["projects"][0] == current
        with sqlite3.connect(Path(service.directory.name) / "state.sqlite") as db:
            assert db.execute("SELECT COUNT(*) FROM project_work_reports WHERE identity=?", (handoff["identity"],)).fetchone()[0] == 1
        failure = service.run({"op": "get", "id": 999999})
        assert failure.returncode != 0 and "request not found" in failure.stderr
    print("Skill examples: decision, project result, proposal inspection, message recovery, peer exchange, capability and project handoff passed")


if __name__ == "__main__":
    main()
