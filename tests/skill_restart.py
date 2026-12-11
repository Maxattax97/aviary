#!/usr/bin/env python3
"""Execute the portable recovery example in a fresh agent process."""
import json
import os
import re
import subprocess

from support import BINARY, ROOT, Service
from terminal_reconnect import restart, stop


def main():
    skill = (ROOT / "skills" / "aviary" / "SKILL.md").read_text()
    recovery = skill.split("## Recover after an agent restart\n", 1)[1]
    match = re.search(r"```sh\n(.*?)\n```", recovery, re.DOTALL)
    assert match is not None, "recovery example is missing"
    with Service() as service:
        service.call({"op": "create_channel", "channel": {"name": "team", "members": ["agent-a", "agent-b"]}})
        def decision(identity):
            return service.call({"op": "submit", "request": {"identity": identity, "agent": "agent-a",
                "question": identity, "options": [], "importance": 1}})["id"]
        deferred = decision("restart-deferred")
        answered = decision("restart-answered")
        request = service.call({"op": "send_message", "message": {"identity": "restart-request", "channel": "team",
            "sender": "agent-a", "target": {"kind": "participant", "name": "agent-b"},
            "body": "request", "expects_reply": True}})["id"]
        service.call({"op": "defer_decision", "id": deferred, "identity": "restart-deferral"})
        service.call({"op": "answer_custom", "id": answered, "value": "approved"})
        service.call({"op": "reply_message", "reply": {"identity": "restart-reply", "request_id": request,
            "sender": "agent-b", "body": "finished"}})
        service.call({"op": "send_message", "message": {"identity": "restart-message", "channel": "team",
            "sender": "agent-b", "target": {"kind": "participant", "name": "agent-a"}, "body": "new work"}})
        stop(service)
        restart(service)
        env = dict(os.environ, PATH=f"{BINARY.parent}:{os.environ.get('PATH', '')}",
                   AVIARY_ADDR=service.address, AVIARY_AGENT="agent-a", AVIARY_AFTER="0", AVIARY_EVENT_AFTER="0",
                   AVIARY_DECISION_ID=str(answered), AVIARY_REQUEST_ID=str(request))
        result = subprocess.run(["/bin/sh", "-eu", "-c", match.group(1)], env=env, text=True,
                                capture_output=True, timeout=20, check=True)
        inbox, events, answer, reply = map(json.loads, result.stdout.splitlines())
        assert inbox["message"]["message"]["body"] == "finished"
        assert events["events"][0]["request_id"] == deferred
        assert events["events"][0]["kind"] == "deferred"
        assert answer["answer"]["value"] == "approved"
        assert reply["response"]["message"]["body"] == "finished"
        # Follow the documented drain procedure using the processed position:
        # the example is single-pass and must be repeated until the inbox is empty.
        env["AVIARY_AFTER"] = str(inbox["message"]["id"])
        second = subprocess.run(["/bin/sh", "-eu", "-c", match.group(1)], env=env, text=True,
                                capture_output=True, timeout=20, check=True)
        next_message = json.loads(second.stdout.splitlines()[0])
        assert next_message["message"]["message"]["body"] == "new work"
        env["AVIARY_AFTER"] = str(next_message["message"]["id"])
        drained = subprocess.run(["/bin/sh", "-eu", "-c", match.group(1)], env=env, text=True,
                                 capture_output=True, timeout=20, check=True)
        assert json.loads(drained.stdout.splitlines()[0])["message"] is None
    print("Portable fresh-session recovery of inbox, decision event, answer and reply passed")


if __name__ == "__main__":
    main()
