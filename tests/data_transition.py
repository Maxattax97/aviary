#!/usr/bin/env python3
"""Execute the bundled offline backup guide in isolated directories."""
import json
import os
import re
import shlex
import shutil
import sqlite3
import subprocess
import tempfile
from pathlib import Path

from support import BINARY


def main():
    with tempfile.TemporaryDirectory(prefix="aviary-transition-") as directory:
        root = Path(directory)
        install = root / "bin"
        install.mkdir()
        shutil.copy2(BINARY, install / "aviary")
        old = root / "old database.sqlite"
        with sqlite3.connect(old) as db:
            db.execute("CREATE TABLE requests(identity TEXT PRIMARY KEY, payload TEXT)")
            db.executemany("INSERT INTO requests VALUES (?,?)", [("one", '{"question":"A"}'), ("two", '{"question":"B"}')])
            db.execute("PRAGMA user_version=9")
        original = old.read_bytes()
        env = {**os.environ, "PATH": f"{install}:{os.environ.get('PATH', '')}", "XDG_DATA_HOME": str(root / "data"), "XDG_STATE_HOME": str(root / "state")}
        guide = subprocess.run([str(install / "aviary"), "data-transition"], cwd=root, env=env, text=True, capture_output=True, check=True).stdout
        blocks = re.findall(r"```sh\n(.*?)\n```", guide, re.DOTALL)
        assert len(blocks) == 1
        command = blocks[0].replace("/absolute/path/to/aviary.sqlite", shlex.quote(str(old)))
        first = subprocess.run(["/bin/sh", "-eu", "-c", command], cwd=root, env=env, text=True, capture_output=True)
        assert first.returncode == 0, first.stderr
        destination = Path(json.loads(subprocess.check_output([str(install / "aviary"), "paths"], cwd=root, env=env, text=True))["database"])
        with sqlite3.connect(destination) as db:
            assert db.execute("SELECT identity,payload FROM requests ORDER BY identity").fetchall() == [("one", '{"question":"A"}'), ("two", '{"question":"B"}')]
            assert db.execute("PRAGMA user_version").fetchone() == (9,)
        assert old.read_bytes() == original
        copied = destination.read_bytes()
        second = subprocess.run(["/bin/sh", "-eu", "-c", command], cwd=root, env=env, text=True, capture_output=True)
        assert second.returncode != 0
        assert destination.read_bytes() == copied and old.read_bytes() == original
        live = root / "live.sqlite"
        wal_source = root / "offline-wal.sqlite"
        with sqlite3.connect(live) as writer:
            assert writer.execute("PRAGMA journal_mode=WAL").fetchone() == ("wal",)
            writer.execute("PRAGMA wal_autocheckpoint=0")
            writer.execute("CREATE TABLE retained(identity TEXT, payload TEXT)")
            writer.execute("INSERT INTO retained VALUES ('wal-item', 'uncheckpointed')")
            writer.commit()
            shutil.copy2(live, wal_source)
            shutil.copy2(str(live) + "-wal", str(wal_source) + "-wal")
        wal_before = Path(str(wal_source) + "-wal").read_bytes()
        wal_env = {**env, "XDG_DATA_HOME": str(root / "wal-data")}
        wal_command = blocks[0].replace("/absolute/path/to/aviary.sqlite", shlex.quote(str(wal_source)))
        result = subprocess.run(["/bin/sh", "-eu", "-c", wal_command], cwd=root, env=wal_env, text=True, capture_output=True)
        assert result.returncode == 0, result.stderr
        wal_destination = Path(json.loads(subprocess.check_output([str(install / "aviary"), "paths"], cwd=root, env=wal_env, text=True))["database"])
        with sqlite3.connect(wal_destination) as db:
            assert db.execute("SELECT identity,payload FROM retained").fetchall() == [("wal-item", "uncheckpointed")]
        assert Path(str(wal_source) + "-wal").read_bytes() == wal_before
    print("Documented SQLite backup retained source, records and existing destination")


if __name__ == "__main__":
    main()
