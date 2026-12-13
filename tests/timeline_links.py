#!/usr/bin/env python3
"""Timeline shows existing direct history links without an activity label."""
from support import Service, Terminal
from terminal_reconnect import stop, restart


def main():
    with Service() as service:
        service.call({"op": "create_channel", "channel": {"name": "all", "members": ["operator", "a"]}})
        decision = service.call({"op": "submit", "request": {"identity": "timeline-link-d", "agent": "a", "question": "Review", "options": []}})["id"]
        notice = service.call({"op": "submit_notice", "notice": {"identity": "timeline-link-n", "agent": "a", "work": "Build", "result": "Done"}})["id"]
        decision_message = service.call({"op": "send_followup", "identity": "timeline-link-dm", "kind": "decision", "source_id": decision, "recipient": "a", "body": "Decision reply"})["id"]
        notice_message = service.call({"op": "send_followup", "identity": "timeline-link-nm", "kind": "notice", "source_id": notice, "recipient": "a", "body": "Notice reply"})["id"]
        request = service.call({"op": "send_message", "message": {"identity": "timeline-link-request", "channel": "all", "sender": "a", "target": {"kind": "participant", "name": "operator"}, "body": "Question", "expects_reply": True}})["id"]
        response = service.call({"op": "reply_message", "reply": {"identity": "timeline-link-response", "request_id": request, "sender": "operator", "body": "Answer"}})["id"]
        unrelated = service.call({"op": "send_message", "message": {"identity": "timeline-link-unrelated", "channel": "all", "sender": "a", "target": {"kind": "participant", "name": "operator"}, "body": "Unrelated"}})["id"]
        def timeline(kind, record_id):
            return service.call({"op": "activity_timeline_page", "kind": kind, "id": record_id})["items"]
        def pairs(items):
            return [(item["kind"], item["record"]["id"]) for item in items]
        assert pairs(timeline("decision", decision)) == [("decision", decision), ("message", decision_message)]
        assert pairs(timeline("message", decision_message)) == [("decision", decision), ("message", decision_message)]
        assert pairs(timeline("notice", notice)) == [("notice", notice), ("message", notice_message)]
        assert pairs(timeline("message", notice_message)) == [("notice", notice), ("message", notice_message)]
        assert pairs(timeline("message", request)) == [("message", request), ("message", response)]
        assert pairs(timeline("message", response)) == [("message", request), ("message", response)]
        assert pairs(timeline("message", unrelated)) == [("message", unrelated)]
        peer = service.call({"op": "send_peer_followup", "identity": "timeline-peer", "parent_id": response, "sender": "operator", "body": "Another question"})["id"]
        peer_reply = service.call({"op": "reply_message", "reply": {"identity": "timeline-peer-reply", "request_id": peer, "sender": "a", "body": "Another answer"}})["id"]
        expected_exchange = [("message", request), ("message", response), ("message", peer), ("message", peer_reply)]
        for entry in (request, response, peer, peer_reply):
            assert pairs(timeline("message", entry)) == expected_exchange
        # A linked decision/notice follow-up does not request a response.
        # Atomic handling still creates a reply linked through message_handlings.
        linked = []
        for kind, source, followup in (("decision", decision, decision_message), ("notice", notice, notice_message)):
            handling = {"op": "handle_message", "identity": f"timeline-link-{kind}-handling", "id": followup, "participant": "a", "reply": f"Handled {kind} followup"}
            receipt = service.call(handling)
            assert service.call(handling) == receipt
            reply = receipt["reply_id"]
            expected = [(kind, source), ("message", followup), ("message", reply)]
            for root_kind, root_id in ((kind, source), ("message", followup), ("message", reply)):
                assert pairs(timeline(root_kind, root_id)) == expected
            page = service.call({"op": "history_page", "kind": kind, "id": source, "section": "messages"})
            assert [item["id"] for item in page["messages"]] == [followup, reply]
            section = "decisions" if kind == "decision" else "outcomes"
            source_page = service.call({"op": "history_page", "kind": "message", "id": reply, "section": section})
            assert [item["id"] for item in source_page[section]] == [source]
            linked.append((kind, source, followup, reply))
        with Terminal(service) as terminal:
            terminal.expect("Review")
            terminal.send("H")
            terminal.expect("History | decisions")
            terminal.send("5")
            terminal.expect("History | timeline")
            terminal.expect("Decision reply")
            terminal.send("\x1b[F")  # End reveals later linked timeline entries.
            terminal.expect("Handled decision followup")
            terminal.send("q")
            terminal.expect("Review")
            terminal.quit()
        stop(service)
        restart(service)
        assert pairs(timeline("message", response)) == expected_exchange
        for kind, source, followup, reply in linked:
            expected = [(kind, source), ("message", followup), ("message", reply)]
            assert pairs(timeline(kind, source)) == expected
            assert pairs(timeline("message", reply)) == expected
    print("Timeline retained direct decision, notice and reply links without activity")


if __name__ == "__main__":
    main()
