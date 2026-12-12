#!/usr/bin/env python3
"""Exercise durable capability declarations through independent CLI calls."""
from concurrent.futures import ThreadPoolExecutor
import json
import sqlite3
from pathlib import Path
from support import Service, remove_post_v24_schema
from terminal_reconnect import restart, stop
from zeromq_interop import Dealer


def main():
    with Service() as service:
        service.call({"op": "create_channel", "channel": {"name": "review-team", "members": ["a", "b"]}})
        publish = {"op": "publish_capabilities", "identity": "cap-a-1", "kind": "participant", "name": "a", "capabilities": ["rust", "review"]}
        receipt = service.call(publish)
        assert service.call(publish) == receipt
        assert service.run(dict(publish, capabilities=["other"])).returncode != 0
        group = {"op": "publish_capabilities", "identity": "cap-group", "kind": "group", "name": "review-team", "capabilities": ["review"]}
        service.call(group)
        assert service.run(dict(group, identity="missing-group", name="missing")).returncode != 0
        assert service.call(dict(publish, identity="missing-group", name="new-participant"))["name"] == "new-participant"
        assert service.run(dict(publish, identity="duplicates", capabilities=["x", "x"])).returncode != 0
        for i in range(105):
            service.call({"op": "publish_capabilities", "identity": f"page-{i}", "kind": "participant", "name": f"agent-{i:03}", "capabilities": ["review"]})
        found, offset, pages = [], 0, 0
        while offset is not None:
            page = service.call({"op": "discover_capabilities", "capability": "review", "offset": offset})
            found.extend(page["matches"])
            offset = page["next_offset"]
            pages += 1
        assert pages == 2 and len(found) == 108
        assert (found[0]["kind"], found[0]["name"]) == ("group", "review-team")
        assert all(item["availability"] == "unknown" for item in found)
        assert service.call({"op": "discover_capabilities", "capability": "Review"})["matches"] == []
        withdrawal = dict(publish, identity="cap-a-withdraw", capabilities=[])
        service.call(withdrawal)
        assert service.call(publish) == receipt  # An old retry cannot replace the newer declaration.
        assert all(item["name"] != "a" for item in service.call({"op": "discover_capabilities", "capability": "rust"})["matches"])
        race = dict(publish, identity="cap-race", name="concurrent")
        with ThreadPoolExecutor(max_workers=2) as pool:
            results = [f.result() for f in [pool.submit(service.run, race), pool.submit(service.run, race)]]
        assert all(result.returncode == 0 for result in results)
        assert json.loads(results[0].stdout) == json.loads(results[1].stdout)
        lost = dict(publish, identity="cap-lost", name="lost-ack")
        dealer = Dealer(service.address)
        try:
            dealer.send("discard-capability-receipt", lost, version=2)
            service.wait_for(lambda: any(item["name"] == "lost-ack" for item in service.call({"op": "discover_capabilities", "capability": "rust"})["matches"]), "capability commit")
        finally:
            dealer.close()
        assert service.call(lost) == service.call(lost)
        stop(service)
        restart(service)
        assert service.call(withdrawal)["capabilities"] == []
        assert any(item["name"] == "review-team" for item in service.call({"op": "discover_capabilities", "capability": "review"})["matches"])
    with Service() as service:
        decision = service.call({"op": "submit", "request": {"identity": "cap-legacy", "agent": "a", "question": "Retain", "options": []}})["id"]
        stop(service)
        with sqlite3.connect(Path(service.directory.name) / "state.sqlite") as db:
            db.execute("DROP TRIGGER IF EXISTS timeline_recipient_insert")
            db.execute("DROP TRIGGER IF EXISTS timeline_recipient_update")
            db.execute("DROP TRIGGER timeline_correction")
            db.execute("DROP TRIGGER timeline_correction_ack")
            db.execute("DROP TRIGGER timeline_answer")
            db.execute("DROP TRIGGER timeline_dismiss")
            db.execute("DROP TRIGGER timeline_decision")
            db.execute("DROP TRIGGER timeline_message")
            db.execute("DROP TRIGGER timeline_notice")
            db.execute("DROP TABLE timeline_records")
            db.execute("DROP TABLE source_feedback")
            db.execute("DROP TABLE capability_reports")
            remove_post_v24_schema(db)
            db.execute("PRAGMA user_version=18")
        restart(service)
        assert service.call({"op": "get", "id": decision})["answer"] is None
        assert service.call({"op": "discover_capabilities", "capability": "review"})["matches"] == []
    print("Capability publishing, bounded discovery, retries, withdrawal and restart passed")


if __name__ == "__main__":
    main()
