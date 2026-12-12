#!/usr/bin/env python3
"""Check that synthetic legacy fixture preparation retains existing rows."""
import sqlite3

from support import remove_post_v9_schema


def main():
    with sqlite3.connect(":memory:") as db:
        db.execute("CREATE TABLE requests(id INTEGER PRIMARY KEY, payload TEXT, received_at INTEGER)")
        db.execute("CREATE TABLE completion_notices(id INTEGER PRIMARY KEY, payload TEXT, received_at INTEGER)")
        db.execute("CREATE TABLE shared_work_reports(id INTEGER PRIMARY KEY)")
        db.execute("CREATE TABLE independent_work_reports(id INTEGER PRIMARY KEY)")
        db.execute("CREATE TABLE resurfacing_anchors(request_id INTEGER PRIMARY KEY, anchor INTEGER)")
        db.execute("CREATE TABLE resurfacing_policy(singleton INTEGER PRIMARY KEY)")
        db.execute("CREATE TABLE decision_corrections(id INTEGER PRIMARY KEY)")
        db.execute("CREATE TABLE peer_followups(id INTEGER PRIMARY KEY)")
        db.execute("CREATE TABLE operator_record_revisions(id INTEGER PRIMARY KEY)")
        db.execute("CREATE TABLE notice_order(id INTEGER PRIMARY KEY)")
        db.execute("CREATE TABLE capability_reports(id INTEGER PRIMARY KEY)")
        db.execute("CREATE TRIGGER notice_order_insert AFTER INSERT ON completion_notices BEGIN SELECT 1; END")
        db.execute("INSERT INTO requests VALUES(1, 'decision', 123)")
        db.execute("INSERT INTO completion_notices VALUES(2, 'notice', 456)")
        remove_post_v9_schema(db)
        assert db.execute("SELECT id,payload FROM requests").fetchall() == [(1, "decision")]
        assert db.execute("SELECT id,payload FROM completion_notices").fetchall() == [(2, "notice")]
        assert "received_at" not in {row[1] for row in db.execute("PRAGMA table_info(requests)")}
        assert "received_at" not in {row[1] for row in db.execute("PRAGMA table_info(completion_notices)")}
        assert not db.execute("SELECT 1 FROM sqlite_master WHERE name='shared_work_reports'").fetchall()
        assert not db.execute("SELECT 1 FROM sqlite_master WHERE name='independent_work_reports'").fetchall()
        assert not db.execute("SELECT 1 FROM sqlite_master WHERE name='peer_followups'").fetchall()
        assert not db.execute("SELECT 1 FROM sqlite_master WHERE name='operator_record_revisions'").fetchall()
        assert not db.execute("SELECT 1 FROM sqlite_master WHERE name='notice_order'").fetchall()
    print("Legacy fixture preparation retained records and removed newer schema")


if __name__ == "__main__":
    main()
