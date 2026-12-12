#!/usr/bin/env python3
"""Exercise explicit decision supersession through the service and waiter."""
import json
import subprocess
from concurrent.futures import ThreadPoolExecutor
from support import BINARY, Service, Terminal
from terminal_reconnect import restart, stop
from zeromq_interop import Dealer


def main():
    with Service() as service:
        service.call({"op": "create_channel", "channel": {"name": "all", "members": ["operator", "agent"]}})
        def decision(identity):
            return service.call({"op": "submit", "request": {"identity": identity, "agent": "agent", "question": identity, "options": []}})["id"]
        pending = decision("supersede-pending")
        plain = decision("normal-followup")
        normal = {"op": "send_followup", "identity": "normal-followup-msg", "kind": "decision", "source_id": plain, "recipient": "agent", "body": "Please clarify"}
        service.call(normal)
        assert service.call({"op": "get", "id": plain})["answer"] is None
        operation = {"op": "supersede_decision", "identity": "supersede-message", "decision_id": pending, "recipient": "agent", "body": "Proceed as discussed"}
        waiter = subprocess.Popen([str(BINARY), "wait", service.address, str(pending)], stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
        accepted = service.call(operation)
        out, err = waiter.communicate(timeout=10)
        assert waiter.returncode == 0, err
        assert json.loads(out) == {"id": pending, "superseded_message_id": accepted["id"]}
        assert service.call(operation) == accepted
        assert service.run(dict(operation, body="changed")).returncode != 0
        assert service.run({"op": "get", "id": pending}).returncode != 0
        assert service.run({"op": "decision_status", "id": pending}).returncode != 0
        state = service.call({"op": "decision_status", "id": pending, "include_supersession": True})
        assert state["answer"] is None and state["superseded_message_id"] == accepted["id"]
        assert pending not in [item["id"] for item in service.call({"op": "decision_queue"})["requests"]]
        assert service.call({"op": "get_followup", "id": accepted["id"]})["source"] == {"kind": "decision", "id": pending}
        history = service.call({"op": "history_page", "kind": "decision", "id": pending, "section": "decisions"})["decisions"]
        assert history[0]["answer"] == {"type": "superseded", "message_id": accepted["id"]}
        assert service.run({"op": "submit_correction", "identity": "invalid-correction", "decision_id": pending, "text": "No"}).returncode != 0
        rollback = decision("supersede-rollback")
        rejected = dict(operation, identity="rollback-supersede", decision_id=rollback, recipient="missing")
        assert service.run(rejected).returncode != 0
        assert service.call({"op": "get", "id": rollback})["answer"] is None
        recovered = service.call(dict(rejected, recipient="agent"))
        assert recovered["id"] > 0
        lost = decision("supersede-lost-receipt")
        lost_operation = dict(operation, identity="lost-supersede", decision_id=lost)
        dealer = Dealer(service.address)
        try:
            dealer.send("discard-supersession-receipt", lost_operation, version=2)
            service.wait_for(lambda: service.call({"op": "decision_status", "id": lost, "include_supersession": True}).get("superseded_message_id") is not None, "supersession commit")
        finally:
            dealer.close()
        assert service.call(lost_operation)["id"] == service.call({"op": "decision_status", "id": lost, "include_supersession": True})["superseded_message_id"]
        stale = decision("answered-before-supersede")
        service.call({"op": "answer_custom", "id": stale, "value": "original"})
        assert service.run(dict(operation, identity="stale-supersede", decision_id=stale)).returncode != 0
        assert service.call({"op": "get", "id": stale})["answer"]["value"] == "original"
        race = decision("supersede-race")
        with ThreadPoolExecutor(max_workers=2) as pool:
            a = pool.submit(service.run, dict(operation, identity="race-supersede", decision_id=race))
            b = pool.submit(service.run, {"op": "answer_custom", "id": race, "value": "answer"})
            outcomes = [a.result(), b.result()]
        assert sum(result.returncode == 0 for result in outcomes) == 1
        messages = service.call({"op": "inbox", "participant": "agent"})["messages"]
        assert sum(item["message"]["identity"] == "race-supersede" for item in messages) == (outcomes[0].returncode == 0)
        assert all(item["message"]["identity"] != "stale-supersede" for item in messages)
        stop(service)
        restart(service)
        assert service.call(operation) == accepted
        assert service.call({"op": "decision_status", "id": pending, "include_supersession": True})["superseded_message_id"] == accepted["id"]
    with Service() as service:
        service.call({"op": "create_channel", "channel": {"name": "all", "members": ["operator", "agent"]}})
        target = service.call({"op": "submit", "request": {"identity": "ui-supersede", "agent": "agent", "question": "Resolve by message?", "options": []}})["id"]
        with Terminal(service) as terminal:
            terminal.expect("Resolve by message?")
            terminal.expect("X supersede")
            terminal.send("X")
            terminal.expect("Supersede decision with message")
            terminal.expect(f"Linked to decision #{target}")
            terminal.expect("Enter sends and resolves this decision")
            terminal.send("Resolved in this message")
            assert service.call({"op": "get", "id": target})["answer"] is None
            terminal.send("\r")
            terminal.expect("Superseding message sent")
            terminal.expect("No decisions")
            terminal.quit()
        status = service.call({"op": "decision_status", "id": target, "include_supersession": True})
        assert status["superseded_message_id"] > 0
    print("Explicit supersession, waiter, retry, conflict, race and restart passed")


if __name__ == "__main__":
    main()
