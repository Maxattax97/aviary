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


def run_examples(directory: str, skill: str) -> None:
    blocks = re.findall(r"```sh\n(.*?)\n```", skill, re.DOTALL)
    if len(blocks) != 6:
        raise AssertionError(f"Expected six executable examples, found {len(blocks)}")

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
        assert authored["options"] == ["agent-a waits for operator review", "agent-a publishes the report"]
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

        setup = run_example(2, "unused")
        assert setup == [{"channel": "all", "participant": "agent-a"}]
        assert run_example(2, "unused") == setup

        message = run_example(3, "skill-message")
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
        handoff = run_example(5, "skill-project-handoff")
        assert handoff[0]["projects"][0]["status"] == "blocked"
        assert handoff[1]["owners"] == ["agent-b"]
        assert run_example(5, "skill-project-handoff")[1] == handoff[1]
        current = installed_call({"op": "active_projects_page"})["projects"][0]
        assert current["status"] == "blocked" and current["owners"] == ["agent-b"]
        assert current["latest_update"] == "Review complete; agent-b owns the release handoff"
        assert installed_call({"op": "active_projects_page"})["projects"][0] == current
        with sqlite3.connect(Path(service.directory.name) / "state.sqlite") as db:
            assert db.execute("SELECT COUNT(*) FROM project_work_reports WHERE identity=?", ("skill-project-handoff",)).fetchone()[0] == 1
        failure = service.run({"op": "get", "id": 999999})
        assert failure.returncode != 0 and "request not found" in failure.stderr
    print("Skill examples: decision, project result, message, peer exchange, capability and project handoff passed")


if __name__ == "__main__":
    main()
