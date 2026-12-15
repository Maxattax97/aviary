#!/usr/bin/env python3
"""Exercise explicit standing approval scope, revocation and retry."""
import sqlite3
from pathlib import Path
from concurrent.futures import ThreadPoolExecutor
from support import Service
from terminal_reconnect import restart, stop


def main():
    with Service() as service:
        once = service.call({"op":"submit", "request":{"identity":"one-time-request", "agent":"a", "question":"Proceed once?", "options":["Proceed and report back"]}})["id"]
        service.call({"op":"answer", "id":once, "index":0})
        once_answer = service.call({"op":"get", "id":once})["answer"]
        grant = {"op":"grant_standing_approval", "identity":"approval-a", "participant":"a", "action_class":"push:project-one", "report_back":"Report outcome and revision"}
        receipt = service.call(grant)
        assert receipt["outcome"] == "standing_approval_recorded"
        assert service.call(grant) == receipt
        assert service.run(dict(grant, report_back="changed")).returncode != 0
        check = {"op":"check_standing_approval", "participant":"a", "action_class":"push:project-one"}
        match = service.call(check)
        assert match["outcome"] == "standing_approval" and match["approval_id"] == receipt["id"] and match["report_back"] == grant["report_back"]
        assert once_answer["type"] != match["outcome"]
        for wrong in (dict(check, participant="b"), dict(check, action_class="push:project-two"), dict(check, action_class="PUSH:project-one")):
            assert service.call(wrong)["outcome"] == "no_standing_approval"
        assert service.run(dict(grant, identity="conflicting-active")).returncode != 0
        revoke = {"op":"revoke_standing_approval", "identity":"revoke-a", "id":receipt["id"]}
        stop(service)
        restart(service)
        assert service.call(check)["approval_id"] == receipt["id"]
        assert service.call(revoke)["outcome"] == "standing_approval_revoked"
        assert service.call(revoke)["id"] == receipt["id"]
        assert service.call(grant) == receipt  # Old retry cannot restore the grant.
        assert service.call(check)["outcome"] == "no_standing_approval"
        replacement = service.call(dict(grant, identity="approval-b"))
        assert replacement["id"] != receipt["id"]
        assert service.call(revoke)["id"] == receipt["id"]  # Old retry cannot revoke replacement.
        assert service.call(check)["approval_id"] == replacement["id"]
        entries = service.call({"op":"standing_approvals_page"})["approvals"]
        assert len(entries) == 2 and entries[0]["revoked_at"] is not None and entries[1]["revoked_at"] is None
        assert service.run(dict(grant, identity="blank-report", action_class="other", report_back=" ")).returncode != 0
        competing = [dict(grant, identity=f"compete-{i}", action_class="new-class") for i in range(2)]
        with ThreadPoolExecutor(max_workers=2) as executor:
            outcomes = list(executor.map(service.run, competing))
        assert sorted(result.returncode == 0 for result in outcomes) == [False, True]
    with Service() as service:
        retained = service.call({"op":"submit", "request":{"identity":"before-approval-upgrade", "agent":"a", "question":"Retain me", "options":[]}})["id"]
        stop(service)
        with sqlite3.connect(Path(service.directory.name) / "state.sqlite") as database:
            database.execute("DROP TABLE standing_approvals")
            database.execute("PRAGMA user_version=25")
        restart(service)
        assert service.call({"op":"get", "id":retained})["answer"] is None
        assert service.call({"op":"standing_approvals_page"})["approvals"] == []
        with sqlite3.connect(Path(service.directory.name) / "state.sqlite") as database:
            assert database.execute("PRAGMA user_version").fetchone()[0] == 28
    print("Exact-scope approvals, revocation, safe retries, competing grants and schema upgrade passed")


if __name__ == "__main__":
    main()
