#!/usr/bin/env python3
"""Test retained communication and agent delivery after operator queue cutover."""

import json
import sqlite3
from pathlib import Path

from support import Service, Terminal
from terminal_reconnect import restart, stop


def main():
    with Service() as service:
        service.call({"op": "join_all", "participant": "alpha"})
        legacy = {
            "identity": "legacy-build", "agent": "alpha", "work": "Legacy build",
            "result": "Published artifact", "priority": 2,
        }
        request = service.call({"op": "send_message", "message": {
            "identity": "retained-request", "sender": "alpha", "channel": "all",
            "target": {"kind": "participant", "name": "operator"},
            "expects_reply": True, "body": "Retained launch question",
            "context": "Retained work context",
        }})["id"]
        stop(service)
        with sqlite3.connect(Path(service.directory.name) / "state.sqlite") as db:
            payload = json.dumps(legacy, separators=(",", ":"))
            notice_id = db.execute(
                "INSERT INTO completion_notices(identity,payload,dismissed) VALUES (?,?,1)",
                (legacy["identity"], payload),
            ).lastrowid
            db.execute(
                "INSERT INTO submission_keys(identity,kind,payload,record_id) VALUES (?,'notice',?,?)",
                (legacy["identity"], payload, notice_id),
            )
            db.execute("PRAGMA user_version=27")
        restart(service)

        assert service.call({"op": "submit_notice", "notice": legacy})["id"] == notice_id
        rejected = service.run({"op": "submit_notice", "notice": dict(legacy, identity="new-notice")})
        assert "notice submissions retired" in rejected.stderr
        retained = service.call({"op": "search_records", "query": "Published artifact"})["items"]
        assert len(retained) == 1 and retained[0]["id"] == notice_id
        original = service.call({"op": "history_page", "kind": "notice", "id": notice_id,
                                 "section": "outcomes", "root_first": True})
        assert original["outcomes"][0]["dismissed"]

        failure = service.call({"op": "report_delivery_rejection", "report": {
            "identity": "failure", "sender": "alpha", "recipient": "beta",
            "submission_identity": "failed-send", "context": "Launch",
            "reason": "Channel does not exist",
        }})["id"]
        assert [item["id"] for item in service.call({"op": "delivery_failures_page"})["notices"]] == [failure]
        assert service.call({"op": "unanswered_messages_page"})["messages"][0]["id"] == request

        with Terminal(service) as terminal:
            terminal.expect("Decisions")
            terminal.send("inv")
            overview = terminal.expect("Pending decisions")
            assert b"inbox" not in overview.lower() and b"notices" not in overview.lower()
            terminal.send("qE")
            terminal.expect("Delivery failures")
            terminal.expect("Channel does not exist")
            terminal.send("q/Retained launch question\r")
            terminal.expect("> Message alpha:")
            terminal.send("\r")
            terminal.expect("r Reply")
            terminal.send("r")
            terminal.expect("Compose reply: Retry identity")
            terminal.send("operator-reply\rYes, proceed\r")
            terminal.expect("Yes, proceed")
            terminal.expect("To: alpha")
            terminal.send("\r")
            service.wait_for(
                lambda: bool(service.call({"op": "get_message_response", "id": request})["response"]),
                "correlated operator reply",
            )

        stop(service)
        restart(service)
        reply = service.call({"op": "get_message_response", "id": request})["response"]
        assert reply["message"]["body"] == "Yes, proceed"
        inbox = service.call({"op": "inbox_page", "participant": "alpha"})["messages"]
        assert any(item["id"] == reply["id"] for item in inbox)


if __name__ == "__main__":
    main()
