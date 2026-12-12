#!/usr/bin/env python3
"""Retain work and agent reports across an unavailable service."""
import json
from pathlib import Path
from outbox import command
from support import Service
from terminal_reconnect import restart, stop


def main():
    with Service() as service:
        service.call({"op": "create_project", "id": "project", "description": "Release", "status": "in_progress", "priority": 3})
        work = service.call({"op": "submit_work", "work": {"identity": "work", "body": "Review"}})["id"]
        reports = [
            {"op": "report_agent_status", "identity": "report-agent", "agent": "a", "status": "working"},
            {"op": "report_project_work", "identity": "report-project", "project_id": "project", "owners": ["a"], "update": "Started"},
            {"op": "report_shared_work", "identity": "report-shared", "id": work, "owners": ["a", "b"], "status": "blocked", "update": "Waiting"},
            {"op": "report_independent_work", "identity": "report-independent", "work_key": "research", "description": "Research", "owners": ["b"], "status": "in_progress", "update": "Investigating"},
        ]
        directory = Path(service.directory.name)
        invalid = dict(reports[2], owners=["a", "a"])
        assert command("outbox-stage", directory / "invalid", service.address, json.dumps(invalid)).returncode != 0
        assert not (directory / "invalid").exists()
        stop(service)
        paths = []
        for index, report in enumerate(reports):
            path = directory / f"report-{index}.json"
            staged = command("outbox-stage", path, service.address, json.dumps(report))
            assert staged.returncode == 0, staged.stderr
            paths.append((path, path.read_bytes()))
        assert command("outbox-send", paths[0][0]).returncode != 0
        restart(service)
        for path, original in paths:
            result = command("outbox-send", path)
            assert result.returncode == 0, result.stderr
            receipt = json.loads(result.stdout)
            assert receipt["state"] == "accepted" and receipt["receipt"]["id"] > 0
            assert json.loads(command("outbox-send", path).stdout) == receipt
            assert path.read_bytes() == original
        agents = service.call({"op": "agent_status_page"})["agents"]
        assert any(item["agent"] == "a" and item["status"] == "working" for item in agents)
        projects = service.call({"op": "list_projects"})["projects"]
        assert any(item["id"] == "project" and item["latest_update"] == "Started" for item in projects)
        shared = service.call({"op": "shared_work_reports_page"})["items"]
        assert any(item["id"] == work and item["status"] == "blocked" for item in shared)
        independent = service.call({"op": "independent_work_page"})["items"]
        assert any(item["work_key"] == "research" and item["update"] == "Investigating" for item in independent)
        service.call({"op": "report_agent_status", "identity": "newer-status", "agent": "a", "status": "blocked"})
        assert command("outbox-send", paths[0][0]).returncode == 0
        agents = service.call({"op": "agent_status_page"})["agents"]
        assert any(item["agent"] == "a" and item["status"] == "blocked" for item in agents)
    print("Retained status and work reports recovered with identical retries")


if __name__ == "__main__":
    main()
