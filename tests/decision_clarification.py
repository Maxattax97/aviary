#!/usr/bin/env python3
"""Clarify pending decisions without mutating their original content."""
import json
from pathlib import Path
from concurrent.futures import ThreadPoolExecutor
from outbox import command
from support import Service, Terminal
from terminal_reconnect import restart, stop


def main():
    with Service() as service:
        service.call({"op":"create_channel", "channel":{"name":"all", "members":["operator", "agent"]}})
        decision = service.call({"op":"submit", "request":{"identity":"clarify-root", "agent":"agent", "question":"Which release?", "context":"Original context", "options":["Proceed"]}})["id"]
        with Terminal(service) as terminal:
            terminal.expect("Which release?")
            terminal.expect("C clarify")
            terminal.send("C")
            terminal.expect("Request clarification")
            terminal.expect(f"Linked to decision #{decision}")
            terminal.expect("without answering the decision")
            terminal.send("Which version?\r")
            terminal.expect("Clarification request sent", timeout=10)
            terminal.quit()
        inbox = service.call({"op":"inbox", "participant":"agent"})["messages"]
        request = inbox[0]
        assert request["message"]["expects_reply"] and request["message"]["body"] == "Which version?"
        operation = {"op":"request_clarification", "identity":request["message"]["identity"], "decision_id":decision, "recipient":"agent", "body":"Which version?"}
        assert service.call(operation)["id"] == request["id"]
        assert service.run(dict(operation, body="different")).returncode != 0
        assert service.call({"op":"get", "id":decision})["answer"] is None
        reply = service.call({"op":"reply_message", "reply":{"identity":"clarify-response", "request_id":request["id"], "sender":"agent", "body":"Version 42"}})["id"]
        history = service.call({"op":"history", "kind":"decision", "id":decision})
        assert {item["id"] for item in history["messages"]} >= {request["id"], reply}
        paged = service.call({"op":"history_page", "kind":"decision", "id":decision, "section":"messages"})["messages"]
        assert {item["id"] for item in paged} >= {request["id"], reply}
        reverse = service.call({"op":"history_page", "kind":"message", "id":reply, "section":"decisions"})["decisions"]
        assert any(item["id"] == decision for item in reverse)
        reverse_timeline = service.call({"op":"activity_timeline_page", "kind":"message", "id":reply})["items"]
        assert any(item["kind"] == "decision" and item["record"]["id"] == decision for item in reverse_timeline)
        timeline = service.call({"op":"activity_timeline_page", "kind":"decision", "id":decision})["items"]
        assert {item["record"]["id"] for item in timeline if item["kind"] == "message"} >= {request["id"], reply}
        service.call({"op":"answer", "id":decision, "index":0})
        assert service.call(operation)["id"] == request["id"]  # Original retry survives answer.
        assert service.run(dict(operation, identity="too-late")).returncode != 0
        stop(service)
        restart(service)
        assert service.call(operation)["id"] == request["id"]
        assert service.call({"op":"get_message_response", "id":request["id"]})["response"]["id"] == reply
        root = service.call({"op":"history", "kind":"decision", "id":decision})["decisions"][0]
        assert root["request"]["context"] == "Original context"
        for number in range(4):
            item = service.call({"op":"submit", "request":{"identity":f"clarify-race-{number}", "agent":"agent", "question":"Race", "options":["yes"]}})["id"]
            question = {"op":"request_clarification", "identity":f"clarify-race-action-{number}", "decision_id":item, "recipient":"agent", "body":"More?"}
            answer = {"op":"answer", "id":item, "index":0}
            with ThreadPoolExecutor(max_workers=2) as pool:
                results = list(pool.map(service.run, [question, answer]))
            assert results[1].returncode == 0
            matches = [m for m in service.call({"op":"inbox", "participant":"agent"})["messages"] if m["message"]["identity"] == question["identity"]]
            assert len(matches) == (1 if results[0].returncode == 0 else 0)
        after_root = service.call({"op":"submit", "request":{"identity":"clarify-after-answer", "agent":"agent", "question":"Respond later?", "options":["yes"]}})["id"]
        after_action = {"op":"request_clarification", "identity":"clarify-before-answer", "decision_id":after_root, "recipient":"agent", "body":"Explain"}
        after_id = service.call(after_action)["id"]
        service.call({"op":"answer", "id":after_root, "index":0})
        late_reply = service.call({"op":"reply_message", "reply":{"identity":"clarify-after-answer-reply", "request_id":after_id, "sender":"agent", "body":"Details"}})["id"]
        after_history = service.call({"op":"history_page", "kind":"decision", "id":after_root, "section":"messages"})["messages"]
        assert {entry["id"] for entry in after_history} >= {after_id, late_reply}
        offline_root = service.call({"op":"submit", "request":{"identity":"clarify-offline-root", "agent":"agent", "question":"Offline?", "options":[]}})["id"]
        offline = {"op":"request_clarification", "identity":"clarify-offline", "decision_id":offline_root, "recipient":"agent", "body":"Need details"}
        path = Path(service.directory.name) / "clarification-outbox.json"
        stop(service)
        assert command("outbox-stage", path, service.address, json.dumps(offline)).returncode == 0
        original = path.read_bytes()
        assert command("outbox-send", path).returncode != 0 and path.read_bytes() == original
        restart(service)
        result = command("outbox-send", path)
        assert result.returncode == 0, result.stderr
        receipt = json.loads(result.stdout)
        assert json.loads(command("outbox-send", path).stdout) == receipt and path.read_bytes() == original
        assert service.call({"op":"get_followup", "id":receipt["receipt"]["id"]})["source"]["id"] == offline_root
    print("Clarification reply, context, answer race, retry, outbox and restart passed")


if __name__ == "__main__":
    main()
