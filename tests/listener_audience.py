#!/usr/bin/env python3
"""Listener evidence is counted against the committed message audience."""
from support import Service
from zeromq_interop import Dealer


def subscribe(address, name, correlation):
    dealer = Dealer(address)
    dealer.send(correlation, {"op": "subscribe_inbox_changes", "participant": name}, version=2)
    assert dealer.receive(version=2)["result"]["watching"] is True
    return dealer


def main():
    with Service() as service:
        service.call({"op": "create_channel", "channel": {"name": "all", "members": ["operator", "a", "b"]}})
        listeners = [subscribe(service.address, name, str(n)) for n, name in enumerate(("a", "a", "outsider"))]
        try:
            group = {"op": "send_message", "observe_listener": True, "message": {"identity": "audience-group", "channel": "all", "sender": "operator", "target": {"kind": "group"}, "body": "Group"}}
            result = service.call(group)
            assert result["audience_size"] == 2 and result["listener_observation"] == "observed" and result["listener_observed_recipients"] == 1
            decision = service.call({"op": "submit", "request": {"identity": "audience-decision", "agent": "a", "question": "Proceed?", "options": []}})["id"]
            follow = {"op": "send_followup", "observe_listener": True, "identity": "audience-follow", "kind": "decision", "source_id": decision, "recipient": "a", "body": "Follow up"}
            receipt = service.call(follow)
            assert receipt["listener_observation"] == "observed" and receipt["listener_observed_recipients"] == 1
            superseded = service.call({"op": "submit", "request": {"identity": "audience-superseded", "agent": "a", "question": "Replace?", "options": []}})["id"]
            supersession = service.call({"op": "supersede_decision", "observe_listener": True, "identity": "audience-supersession", "decision_id": superseded, "recipient": "a", "body": "Replace"})
            assert supersession["listener_observation"] == "observed" and supersession["listener_observed_recipients"] == 1
            root = service.call({"op": "send_message", "message": {"identity": "audience-root", "channel": "all", "sender": "a", "target": {"kind": "participant", "name": "b"}, "body": "Question", "expects_reply": True}})["id"]
            reply = service.call({"op": "reply_message", "observe_listener": True, "reply": {"identity": "audience-reply", "request_id": root, "sender": "b", "body": "Answer"}})
            assert reply["listener_observation"] == "observed" and reply["listener_observed_recipients"] == 1
            peer = service.call({"op": "send_peer_followup", "observe_listener": True, "identity": "audience-peer", "parent_id": reply["id"], "sender": "b", "body": "Another question"})
            assert peer["listener_observation"] == "observed" and peer["listener_observed_recipients"] == 1
            delegation = service.call({"op": "delegate_work", "observe_listener": True, "delegation": {"identity": "audience-delegate", "channel": "all", "sender": "operator", "recipient": "a", "work_key": "review-1", "capability": "review", "task": "Review"}})
            assert delegation["listener_observation"] == "observed" and delegation["listener_observed_recipients"] == 1
            listeners.append(subscribe(service.address, "operator", "operator-listener"))
            response = service.call({"op": "respond_delegation", "observe_listener": True, "response": {"identity": "audience-delegate-response", "request_id": delegation["id"], "sender": "a", "work_key": "review-1", "status": "completed", "result": "Done"}})
            assert response["listener_observation"] == "observed" and response["listener_observed_recipients"] == 1
            incoming = service.call({"op": "send_message", "message": {"identity": "audience-incoming", "channel": "all", "sender": "a", "target": {"kind": "participant", "name": "operator"}, "body": "Handle"}})["id"]
            handled = service.call({"op": "handle_message", "observe_listener": True, "identity": "audience-handle", "id": incoming, "participant": "operator", "reply": "Handled"})
            assert handled["id"] == incoming and handled["reply_id"] > 0
            assert handled["listener_observation"] == "observed" and handled["listener_observed_recipients"] == 1
            no_reply = service.call({"op": "send_message", "message": {"identity": "audience-no-reply", "channel": "all", "sender": "a", "target": {"kind": "participant", "name": "operator"}, "body": "No reply"}})["id"]
            quiet = service.call({"op": "handle_message", "observe_listener": True, "identity": "audience-handle-quiet", "id": no_reply, "participant": "operator"})
            assert quiet["reply_id"] is None and quiet["listener_observation"] == "unknown" and "listener_observed_recipients" not in quiet
            listeners[0].close()
            listeners[1].close()
            service.wait_for(lambda: service.call({"op": "listener_presence", "participant": "a"})["presence"] == "unknown", "audience listeners disconnect")
            retry = service.call(follow)
            assert retry["id"] == receipt["id"] and retry["listener_observation"] == "unknown" and retry["listener_observed_recipients"] == 0
        finally:
            for listener in listeners: listener.close()
    print("Group and linked-message observations count distinct accepted recipients")


if __name__ == "__main__":
    main()
