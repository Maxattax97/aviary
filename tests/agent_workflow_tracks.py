#!/usr/bin/env python3
"""Exercise native tracking, terminal outcomes and correlated inbox delivery."""
import json
import subprocess

from agent_workflow_inbox import call, cli, expect_rejected, mark_handled, send
from support import Service
from terminal_reconnect import restart, stop


def decision(service, key, requester):
    return service.call({"op": "submit", "request": {
        "identity": key, "agent": requester, "question": f"Proceed with {key}?",
        "options": [],
    }})["id"]


def request_reply(service, identity, sender):
    return service.call({"op": "send_message", "message": {
        "identity": identity, "channel": "all", "sender": sender,
        "target": {"kind": "participant", "name": "worker"},
        "body": identity, "expects_reply": True,
    }})["id"]


def reply(service, original):
    return service.call({"op": "reply_message", "reply": {
        "identity": f"reply-{original}", "request_id": original, "sender": "worker",
        "body": "Result ready",
    }})["id"]


def reserve(service, store):
    return service.call({"op": "agent_workflow", "store": store, "participant": "agent",
                         "action": {"kind": "reserve"}})


def main():
    with Service() as service:
        service.join_all("agent", "delegate", "worker")
        store = call(service, "store")["store"]
        call(service, "init", store=store)

        delegated = decision(service, "delegated", "delegate")
        result = call(service, "track", "decision", str(delegated), store=store)
        assert result["requester"] == "delegate"
        assert call(service, "track", "decision", str(delegated), store=store) == result
        untracked = decision(service, "untracked", "agent")
        service.call({"op": "answer_custom", "id": untracked, "value": "Untracked outcome"})
        assert reserve(service, store)["state"] == "idle"

        event_id = service.call({"op": "defer_decision", "id": delegated, "identity": "defer-one"})["event_id"]
        deferred = call(service, "wait", store=store)
        assert deferred["items"] == [{"kind": "decision_deferred", "decision_id": delegated,
                                     "requester": "delegate", "event_id": event_id}]
        assert deferred["through"] == 0
        call(service, "ack", str(deferred["batch"]), store=store)
        assert reserve(service, store)["state"] == "idle"

        service.call({"op": "defer_decision", "id": delegated, "identity": "defer-two"})
        service.call({"op": "answer_custom", "id": delegated, "value": "Send the report"})
        directed = send(service, "drain-before-outcome", {"kind": "participant", "name": "agent"})
        inbox = call(service, "wait", store=store)
        assert [(item["kind"], item["id"]) for item in inbox["items"]] == [("message", directed)]
        mark_handled(service, directed)
        call(service, "ack", str(inbox["batch"]), store=store)
        answered = call(service, "wait", store=store)
        assert answered["items"] == [{"kind": "decision_answered", "decision_id": delegated,
                                      "requester": "delegate", "answer": {
                                          "type": "custom", "value": "Send the report"}}]
        assert answered["through"] == directed
        stop(service)
        restart(service)
        assert call(service, "pending", store=store) == dict(answered, state="replay")
        call(service, "ack", str(answered["batch"]), store=store)
        assert reserve(service, store)["state"] == "idle"
        [tracked] = call(service, "tracks", store=store)["tracks"]
        assert tracked["deferred_through"] == event_id and tracked["terminal_acknowledged"]

        original = request_reply(service, "delegated-reply", "delegate")
        response = reply(service, original)
        expect_rejected(service, "track", "reply", str(directed), store=store, error="invalid request")
        waiter = subprocess.Popen(cli(service, "wait", "--announce-presence", store=store),
                                  stdout=subprocess.PIPE)
        try:
            service.wait_for(
                lambda: service.call({"op": "listener_presence", "participant": "agent"})["presence"] == "observed",
                "armed waiter before late registration",
            )
            call(service, "track", "reply", str(original), store=store)
            late = json.loads(waiter.communicate(timeout=8)[0])
        finally:
            if waiter.poll() is None:
                waiter.kill()
                waiter.wait()
        [item] = late["items"]
        assert item["kind"] == "reply" and item["requester"] == "delegate"
        assert item["request_id"] == original and item["response_id"] == response
        assert item["message"]["body"] == "Result ready" and "inbox_id" not in item
        call(service, "ack", str(late["batch"]), store=store)

        replace = decision(service, "superseded", "agent")
        call(service, "track", "decision", str(replace), store=store)
        message = service.call({"op": "supersede_decision", "identity": "supersede",
                               "decision_id": replace, "recipient": "agent",
                               "body": "Use the smaller scope"})["id"]
        original = request_reply(service, "owned-reply", "agent")
        call(service, "track", "reply", str(original), store=store)
        response = reply(service, original)
        merged = call(service, "wait", store=store)
        assert [(item["kind"], item["inbox_id"]) for item in merged["items"]] == [
            ("decision_superseded", message), ("reply", response),
        ]
        assert merged["items"][0]["message"]["body"] == "Use the smaller scope"
        assert merged["items"][1]["request_id"] == original
        expect_rejected(service, "ack", str(merged["batch"]), store=store, error="record handling")
        mark_handled(service, message, response)
        call(service, "ack", str(merged["batch"]), store=store)
        call(service, "track", "reply", str(original), store=store)
        assert reserve(service, store)["state"] == "idle"

    print("Native tracked workflow verified delegated decisions and replies, deferral precedence, mixed inbox delivery and replay")


if __name__ == "__main__":
    main()
