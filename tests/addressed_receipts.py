#!/usr/bin/env python3
"""Addressed follow-ups and replies report retained audience, including retries."""
from support import Service
from terminal_reconnect import restart, stop


def main():
    with Service() as service:
        service.call({"op": "create_channel", "channel": {"name": "all", "members": ["operator", "a", "b"]}})
        request = service.call({"op": "send_message", "message": {"identity": "request", "channel": "all", "sender": "a", "target": {"kind": "participant", "name": "operator"}, "body": "Question", "expects_reply": True}})["id"]
        decision = service.call({"op": "submit", "request": {"identity": "decision", "agent": "a", "question": "Choose", "options": []}})["id"]
        notice = service.call({"op": "submit_notice", "notice": {"identity": "notice", "agent": "b", "work": "Work", "result": "Done"}})["id"]
        actions = [
            {"op": "reply_message", "reply": {"identity": "reply", "request_id": request, "sender": "operator", "body": "Answer"}},
            {"op": "send_followup", "identity": "follow", "kind": "notice", "source_id": notice, "recipient": "b", "body": "Follow up"},
            {"op": "supersede_decision", "identity": "supersede", "decision_id": decision, "recipient": "a", "body": "New instruction"},
            {"op": "send_peer_followup", "identity": "peer", "parent_id": request, "sender": "operator", "body": "Another question"},
        ]
        receipts = []
        for action in actions:
            receipt = service.call(action)
            assert receipt["audience_size"] == 1 and receipt["listener_presence"] == "unknown"
            snapshot = service.call({"op": "message_receipts_page", "id": receipt["id"]})
            assert snapshot["audience_size"] == 1 and len(snapshot["recipients"]) == 1
            assert service.call(action) == receipt
            receipts.append(receipt)
        stop(service)
        restart(service)
        for action, receipt in zip(actions, receipts):
            assert service.call(action) == receipt
    print("Reply, follow-up, supersession and peer audience receipts survived retry and restart")


if __name__ == "__main__":
    main()
