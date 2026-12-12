#!/usr/bin/env python3
"""Exercise source-linked operator follow-ups and missing routes."""
import sqlite3
from pathlib import Path

from support import Service, Terminal, remove_post_v9_schema
from terminal_reconnect import restart, stop
from zeromq_interop import Dealer


def main():
    with Service() as service:
        service.call({"op": "create_channel", "channel": {"name": "all", "members": ["operator", "a", "b"]}})
        decision = service.call({"op": "submit", "request": {"identity": "follow-decision", "agent": "a", "question": "Choose", "options": []}})["id"]
        notice = service.call({"op": "submit_notice", "notice": {"identity": "follow-notice", "agent": "b", "work": "Build", "result": "Done"}})["id"]
        with Terminal(service) as terminal:
            terminal.expect("Choose")
            terminal.expect("f Reply")
            terminal.send("f")
            terminal.expect("Compose follow-up")
            terminal.expect("Destination: all · a")
            terminal.expect(f"Linked to decision #{decision}")
            terminal.send("Decision follow-up")
            assert service.call({"op": "inbox", "participant": "a"})["messages"] == []
            terminal.send("\r")
            terminal.expect("Follow-up sent · audience 1 · listener presence unknown")
            terminal.send("n")
            terminal.expect("Build")
            terminal.expect("f Reply")
            terminal.send("f")
            terminal.expect("Destination: all · b")
            terminal.expect(f"Linked to notice #{notice}")
            terminal.send("Notice follow-up\r")
            terminal.expect("Follow-up sent · audience 1 · listener presence unknown")
            terminal.send("q")
            terminal.expect("Choose")
            terminal.quit()
        a = service.call({"op": "inbox", "participant": "a"})["messages"]
        b = service.call({"op": "inbox", "participant": "b"})["messages"]
        assert [item["message"]["body"] for item in a] == ["Decision follow-up"]
        assert [item["message"]["body"] for item in b] == ["Notice follow-up"]
        retry = {"op": "send_followup", "identity": a[0]["message"]["identity"], "kind": "decision",
                 "source_id": decision, "recipient": "a", "body": "Decision follow-up"}
        assert service.call(retry)["id"] == a[0]["id"]
        assert service.run(dict(retry, body="different")).returncode != 0
        stop(service)
        restart(service)
        for participant, before in [("a", a), ("b", b)]:
            recovered = service.call({"op": "inbox", "participant": participant})["messages"]
            assert recovered == before
            assert recovered[0]["message"]["target"] == {"kind": "participant", "name": participant}
        for message, kind, source in [(a[0]["id"], "decision", decision), (b[0]["id"], "notice", notice)]:
            assert service.call({"op": "get_followup", "id": message})["source"] == {"kind": kind, "id": source}
            history = service.call({"op": "history_page", "kind": kind, "id": source, "section": "messages"})["messages"]
            assert [item["id"] for item in history] == [message]
            assert history[0]["source"] == {"kind": kind, "id": source}
            unpaged = service.call({"op": "history", "kind": kind, "id": source})["messages"]
            assert unpaged[0]["source"] == {"kind": kind, "id": source}
            section = "decisions" if kind == "decision" else "outcomes"
            reverse = service.call({"op": "history_page", "kind": "message", "id": message, "section": section})[section]
            assert [item["id"] for item in reverse] == [source]
        with Terminal(service) as terminal:
            terminal.expect("Choose")
            terminal.send(f"gm{a[0]['id']}\r")
            terminal.expect("History | decisions")
            terminal.send("2")
            terminal.expect(f"Linked source: decision #{decision}")
            terminal.send("q")
            terminal.expect("Choose")
            terminal.send(f"gm{b[0]['id']}\r")
            terminal.expect("History | decisions")
            terminal.send("2")
            terminal.expect(f"Linked source: notice #{notice}")
            terminal.send("q")
            terminal.expect("Choose")
            terminal.quit()
        missing = service.call({"op": "submit_notice", "notice": {"identity": "missing-route", "agent": "missing", "work": "Missing", "result": "Done"}})["id"]
        with Terminal(service) as terminal:
            terminal.expect("Choose")
            terminal.send("n")
            terminal.expect("Build")
            terminal.send("l")
            terminal.expect("Missing")
            terminal.send("f")
            terminal.expect("Destination: all · missing")
            terminal.expect(f"Linked to notice #{missing}")
            terminal.send("No fallback\r")
            terminal.expect("Rejected:")
            assert len(service.call({"op": "inbox", "participant": "a"})["messages"]) == 1
            assert len(service.call({"op": "inbox", "participant": "b"})["messages"]) == 1
            terminal.send("\x1b")
            terminal.expect("Discard this")
            terminal.send("y")
            terminal.expect("Missing")
            terminal.send("q")
            terminal.expect("Choose")
            terminal.quit()
        action = {"op": "send_followup", "identity": "lost-followup", "kind": "decision", "source_id": decision,
                  "recipient": "a", "body": "Retry follow-up"}
        dealer = Dealer(service.address)
        try:
            dealer.send("discard-receipt", action, version=2)
            service.wait_for(lambda: len(service.call({"op": "inbox", "participant": "a"})["messages"]) == 2,
                             "follow-up commit")
        finally:
            dealer.close()
        receipt = service.call(action)
        assert service.call(action) == receipt
        assert len(service.call({"op": "inbox", "participant": "a"})["messages"]) == 2
    with Service() as service:
        source = service.call({"op": "submit", "request": {"identity": "old-decision", "agent": "a", "question": "Existing", "options": []}})["id"]
        stop(service)
        with sqlite3.connect(Path(service.directory.name) / "state.sqlite") as db:
            remove_post_v9_schema(db)
            db.execute("DROP TABLE work_claims")
            db.execute("DROP TABLE work_item_policy")
            db.execute("DROP TABLE work_settings")
            db.execute("DROP TABLE message_followups")
            db.execute("PRAGMA user_version = 7")
        restart(service)
        assert service.call({"op": "get", "id": source})["answer"] is None
        service.call({"op": "create_channel", "channel": {"name": "all", "members": ["operator", "a"]}})
        receipt = service.call({"op": "send_followup", "identity": "after-upgrade", "kind": "decision", "source_id": source,
                                "recipient": "a", "body": "Recovered"})
        assert service.call({"op": "get_followup", "id": receipt["id"]})["source"]["id"] == source
    print("Decision and notice follow-ups, retained links and missing route passed")


if __name__ == "__main__":
    main()
