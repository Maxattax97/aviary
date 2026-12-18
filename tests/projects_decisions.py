#!/usr/bin/env python3
"""Exercise project status and completed results from the Decisions split."""
import sqlite3
from pathlib import Path

from support import Service, Terminal
from terminal_reconnect import restart, stop


def main():
    with Service() as service:
        project = {
            "op": "create_project",
            "id": "release",
            "description": "Kernel release",
            "status": "blocked",
            "priority": 3,
        }
        service.call(project)
        for number in range(101):
            service.call(dict(project, id=f"higher-{number:03}", priority=4,
                              description="Unreported work", status="in_progress"))
        service.call({"op": "join_all", "participant": "alpha"})
        service.call(dict(project, id="earlier", description="Earlier project",
                          status="completed", priority=5))
        decision = {
            "op": "submit_project_decision",
            "project_id": "release",
            "request": {
                "identity": "project-decision",
                "agent": "alpha",
                "question": "Approve the release",
                "options": ["Approve", "Hold"],
            },
        }
        rejected = service.run(dict(decision, project_id="missing"))
        assert rejected.returncode != 0
        decision_id = service.call(decision)["id"]
        assert service.call(decision)["id"] == decision_id
        assert "identity conflict" in service.run(dict(decision, project_id="other")).stderr
        report = {
            "op": "report_project_work",
            "identity": "project-result",
            "project_id": "release",
            "owners": ["alpha", "beta"],
            "author": "alpha",
            "update": "Release built",
            "result": "Artifact: release.tar",
        }
        saved = service.call(report)
        assert service.call(report) == saved
        service.call(dict(report, identity="later-update", update="Handed off", result=None))

        with sqlite3.connect(Path(service.directory.name) / "state.sqlite") as db:
            db.execute("UPDATE project_work_reports SET reported_at=1 WHERE project_id='release'")
        with Terminal(service, columns=42, rows=17) as terminal:
            terminal.expect("1 stale")
            terminal.send("P")
            terminal.expect("c completed")
            terminal.send("u")
            terminal.expect("higher-001")
            terminal.send("b")
            terminal.expect("Handed off")
            terminal.send("s")
            terminal.expect("Handed off")
            terminal.send("\r")
            terminal.expect("Approve the release")
            service.call(dict(project, op="update_project", status="completed"))
            terminal.send("P")
            terminal.expect("c completed")
            terminal.send("c")
            terminal.expect("Final result: unreported")
            terminal.send("/Kernel\r")
            terminal.expect("Artifact: release.tar")
            terminal.send("r")
            terminal.expect("Reply to project report")
            terminal.expect("alpha")
            terminal.send("Where is the checksum?\r")
            service.wait_for(
                lambda: bool(service.call({"op": "project_report_replies_page", "report_id": saved["id"]})["messages"]),
                "linked report reply",
            )

        stop(service)
        restart(service)
        completed = next(item for item in service.call({"op": "completed_projects_page"})["projects"]
                         if item["id"] == "release")
        assert completed["final_result"] == "Artifact: release.tar"
        assert completed["result_author"] == "alpha"
        assert completed["pending_decision"] == decision_id
        assert service.call(report)["id"] == saved["id"]
        [reply] = service.call({"op": "project_report_replies_page", "report_id": saved["id"]})["messages"]
        assert reply["message"]["body"] == "Where is the checksum?"
        assert service.call({"op": "get_followup", "id": reply["id"]})["source"] == {
            "kind": "project_report", "id": saved["id"],
        }
        rejected = service.run({"op": "reply_project_report", "identity": "wrong-author",
                                "report_id": saved["id"], "recipient": "beta", "body": "Wrong target"})
        assert rejected.returncode != 0

        standalone = service.call({"op": "report_independent_work", "identity": "standalone",
                                   "work_key": "check", "description": "Standalone check",
                                   "status": "completed", "update": "All checks passed"})
        completed_work = service.call({"op": "completed_work_page", "independent": True})["items"]
        assert completed_work[0]["update"] == standalone["update"]
        shared = service.call({"op": "submit_work", "work": {
            "identity": "shared-result", "body": "Shared release check",
        }})["id"]
        claim = service.call({"op": "claim_work", "id": shared,
                              "participant": "alpha", "identity": "shared-claim"})
        service.call({"op": "resolve_work", "id": shared, "participant": "alpha",
                      "identity": "shared-resolve", "generation": claim["generation"],
                      "result": "Release check passed"})
        completed_shared = service.call({"op": "completed_work_page", "independent": False})
        assert completed_shared["items"][0]["update"] == "Release check passed"


if __name__ == "__main__":
    main()
