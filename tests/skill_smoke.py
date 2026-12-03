#!/usr/bin/env python3
"""Execute the portable skill's shell examples against a local service."""

import json
import os
import re
import shutil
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
    if len(blocks) != 5:
        raise AssertionError(f"Expected five executable examples, found {len(blocks)}")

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

        notice = run_example(1, "skill-notice")
        assert len(notice) == 1 and isinstance(notice[0]["id"], int)

        setup = run_example(2, "unused")
        assert setup[0]["channel"]["members"] == ["agent-a", "agent-b", "operator"]
        assert run_example(2, "unused") == setup

        message = run_example(3, "skill-message")
        assert message[0]["id"] == message[1]["messages"][0]["id"]
        assert message[1]["messages"][0]["message"]["body"] == "Please review"
        failure = service.run({"op": "get", "id": 999999})
        assert failure.returncode != 0 and "request not found" in failure.stderr
    print("Skill examples: decision, notice, message, retrieval and error status passed")


if __name__ == "__main__":
    main()
