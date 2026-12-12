#!/usr/bin/env python3
"""Exercise notice ordering, swaps, retry, paging, races and schema migration."""
import sqlite3
from pathlib import Path

from queue_races import race
from support import Service, remove_post_v24_schema
from terminal_reconnect import restart, stop
from zeromq_interop import Dealer


def submit(service, name, priority, body="done"):
    notice = {"identity": name, "agent": "a", "work": name, "result": body}
    if priority is not None:
        notice["priority"] = priority
    return service.call({"op": "submit_notice", "notice": notice})["id"]


def pages(service, **args):
    result, offset = [], 0
    while True:
        page = service.call({"op": "notices_page", "offset": offset, **args})
        result.extend(page["notices"])
        if page["next_offset"] is None:
            return result
        assert page["next_offset"] > offset
        offset = page["next_offset"]


def main():
    with Service() as service:
        ids = [submit(service, f"priority-{priority}", priority) for priority in range(6)]
        missing = submit(service, "priority-missing", None)
        assert [x["id"] for x in pages(service)] == list(reversed(ids)) + [missing]

    with Service() as service:
        low = submit(service, "low", 0)
        a = submit(service, "a", 3)
        missing = submit(service, "missing", None)
        b = submit(service, "b", 3)
        high = submit(service, "high", 5)
        assert [x["id"] for x in pages(service)] == [high, a, b, low, missing]
        assert "order_version" not in pages(service)[0]
        items = {x["id"]: x for x in pages(service, include_order=True)}
        swap = {"op": "swap_notices", "first": a, "second": b,
                "first_version": items[a]["order_version"], "second_version": items[b]["order_version"],
                "identity": "swap-ab"}
        with sqlite3.connect(Path(service.directory.name) / "state.sqlite") as db:
            db.execute("CREATE TRIGGER reject_notice_swap BEFORE UPDATE ON notice_order BEGIN SELECT RAISE(ABORT, 'injected failure'); END")
        assert service.run(swap).returncode != 0
        assert [x["id"] for x in pages(service)] == [high, a, b, low, missing]
        with sqlite3.connect(Path(service.directory.name) / "state.sqlite") as db:
            assert db.execute("SELECT COUNT(*) FROM submission_keys WHERE identity='swap-ab'").fetchone()[0] == 0
            db.execute("DROP TRIGGER reject_notice_swap")
        dealer = Dealer(service.address)
        try:
            dealer.send("unread-swap-reply", swap, version=2)
            service.wait_for(lambda: [x["id"] for x in pages(service)] == [high, b, a, low, missing], "swap commit")
        finally:
            dealer.close()
        stop(service)
        restart(service)
        assert service.call(swap) == {"first": a, "second": b}
        assert [x["id"] for x in pages(service)] == [high, b, a, low, missing]
        assert "identity conflict" in service.run({**swap, "second": high}).stderr
        assert "queue changed" in service.run({**swap, "identity": "stale"}).stderr
        current = {x["id"]: x["order_version"] for x in pages(service, include_order=True)}
        cross = {**swap, "second": high, "first_version": current[a], "second_version": current[high], "identity": "cross"}
        assert "queue changed" in service.run(cross).stderr
        # Rejected identities do not become reserved.
        correct = {**swap, "first_version": current[a], "second_version": current[b], "identity": "cross"}
        assert service.call(correct) == {"first": a, "second": b}
        current = {x["id"]: x["order_version"] for x in pages(service, include_order=True)}
        choices = [{**swap, "first_version": current[a], "second_version": current[b], "identity": f"race-{i}"} for i in range(2)]
        outcomes = race(service, *choices)
        assert sorted(x.returncode == 0 for x in outcomes) == [False, True]
        winner = choices[next(i for i, outcome in enumerate(outcomes) if outcome.returncode == 0)]
        assert service.call(winner) == {"first": a, "second": b}
        service.call({"op": "dismiss_notice", "id": b})
        current = {x["id"]: x["order_version"] for x in pages(service, include_order=True, include_dismissed=True)}
        rejected = {**swap, "first_version": current[a], "second_version": current[b], "identity": "dismissed"}
        assert "queue changed" in service.run(rejected).stderr
        assert b in [x["id"] for x in pages(service, include_dismissed=True)]
        newest = submit(service, "new", 3)
        assert [x["id"] for x in pages(service)] == [high, a, newest, low, missing]
        assert [x["id"] for x in service.call({"op": "list_notices"})["notices"]] == [high, a, newest, low, missing]

    with Service() as service:
        ids = [submit(service, f"large-{i}", 2, "x" * 100_000) for i in range(10)]
        first_page = service.call({"op": "notices_page", "include_order": True})
        assert first_page["next_offset"] is not None
        assert [x["id"] for x in pages(service, include_order=True)] == ids

    with Service() as service:
        first, second = submit(service, "race-dismiss-a", 1), submit(service, "race-dismiss-b", 1)
        swap = {"op": "swap_notices", "first": first, "second": second,
                "first_version": 0, "second_version": 0, "identity": "swap-dismiss-race"}
        swapped, dismissed = race(service, swap, {"op": "dismiss_notice", "id": second})
        assert dismissed.returncode == 0
        retained = {x["id"]: x for x in pages(service, include_order=True, include_dismissed=True)}
        assert retained[second]["dismissed"] and not retained[first]["dismissed"]
        if swapped.returncode == 0:
            assert retained[first]["order_version"] == retained[second]["order_version"] == 1
            assert service.call(swap) == {"first": first, "second": second}
        else:
            assert "queue changed" in swapped.stderr
            assert retained[first]["order_version"] == retained[second]["order_version"] == 0

    with Service() as service:
        unspecified_a = submit(service, "unspecified-a", None)
        zero = submit(service, "zero", 0)
        unspecified_b = submit(service, "unspecified-b", None)
        swap = {"op": "swap_notices", "first": unspecified_a, "second": unspecified_b,
                "first_version": 0, "second_version": 0, "identity": "unspecified-swap"}
        assert "queue changed" in service.run({**swap, "second": zero, "identity": "zero-boundary"}).stderr
        service.call(swap)
        assert [x["id"] for x in pages(service)] == [zero, unspecified_b, unspecified_a]
        with sqlite3.connect(Path(service.directory.name) / "state.sqlite") as db:
            db.execute("UPDATE notice_order SET version=? WHERE notice_id=?", (2**63 - 1, unspecified_a))
        exhausted = {**swap, "first_version": 2**63 - 1, "second_version": 1, "identity": "exhausted"}
        assert "revision exhausted" in service.run(exhausted).stderr
        with sqlite3.connect(Path(service.directory.name) / "state.sqlite") as db:
            assert db.execute("SELECT COUNT(*) FROM submission_keys WHERE identity='exhausted'").fetchone()[0] == 0

    with Service() as service:
        ids = [submit(service, "legacy-low", 0), submit(service, "legacy-high", 5), submit(service, "legacy-missing", None)]
        service.call({"op": "dismiss_notice", "id": ids[0]})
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
            db.execute("DROP TRIGGER notice_order_insert")
            db.execute("DROP TABLE notice_order")
            remove_post_v24_schema(db)
            db.execute("PRAGMA user_version=16")
        restart(service)
        restored = pages(service, include_dismissed=True, include_order=True)
        assert [x["id"] for x in restored] == [ids[1], ids[0], ids[2]]
        assert [x["order_version"] for x in restored] == [0, 0, 0]
        assert next(x for x in restored if x["id"] == ids[0])["dismissed"]
        assert submit(service, "legacy-low", 0) == ids[0]
    print("Notice priority ordering, versioned swaps, retry, races, paging and migration passed")


if __name__ == "__main__":
    main()
