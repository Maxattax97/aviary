#!/usr/bin/env python3
"""Exercise project freshness at controlled terminal-clock boundaries on Linux."""
import os
from pathlib import Path
import subprocess
import tempfile

from support import ROOT, Service, Terminal


def main():
    with tempfile.TemporaryDirectory(prefix="aviary-freshness-clock-") as directory:
        directory = Path(directory)
        library = directory / "clock.so"
        clock = directory / "clock"
        subprocess.run(["cc", "-shared", "-fPIC", "-o", str(library),
                        str(ROOT / "tests" / "controlled_realtime.c"), "-ldl"], check=True)

        def set_time(value):
            temporary = clock.with_suffix(".next")
            temporary.write_text(str(value))
            temporary.replace(clock)

        with Service() as service:
            service.call({"op": "create_project", "id": "blocked", "description": "Blocked work", "status": "blocked", "priority": 3})
            service.call({"op": "create_project", "id": "unknown", "description": "Unreported work", "status": "in_progress", "priority": 3})
            report = {"op": "report_project_work", "identity": "clock-first", "project_id": "blocked", "owners": ["agent"], "update": "Working"}
            first = service.call(report)["reported_at"]
            set_time(first + 9)
            env = dict(os.environ, LD_PRELOAD=str(library), AVIARY_TEST_REALTIME_FILE=str(clock))
            with Terminal(service, args=["--stale-after", "10"], env=env) as terminal:
                terminal.expect("No decisions")
                terminal.send("v")
                terminal.expect("Pending decisions")
                terminal.send("p")
                terminal.expect("blocked — blocked · fresh")
                terminal.expect("unknown — in_progress · unknown")
                set_time(first + 10)
                terminal.expect("blocked — blocked · stale", timeout=5)
                set_time(first - 1)
                terminal.expect("blocked — blocked · unknown", timeout=5)
                newer = service.call(dict(report, identity="clock-second", update="Progress"))["reported_at"]
                set_time(newer)
                terminal.expect("blocked — blocked · fresh", timeout=5)
                terminal.expect("Latest update: Progress")
                terminal.send("q")
                terminal.expect("No decisions")
                terminal.quit()
    print("Controlled-clock freshness boundary, backward time and new report passed")


if __name__ == "__main__":
    main()
