# Retaining a working-directory database

The default database is `$XDG_DATA_HOME/aviary/aviary.sqlite`, or `$HOME/.local/share/aviary/aviary.sqlite` when `XDG_DATA_HOME` is unset. The detached-service log uses `$XDG_STATE_HOME/aviary/service.log`, or `$HOME/.local/state/aviary/service.log`. `aviary paths` prints the resolved paths. Set XDG base paths to absolute paths.

Default startup refuses to choose a store when `aviary.sqlite` or its SQLite WAL, SHM or rollback journal is present in the current directory. It checks that directory only: identify any other working-directory stores yourself. An explicit `aviary serve /path/to/aviary.sqlite` still opens the chosen store; use an explicit positional address with `aviary tui ADDRESS` to connect without automatic startup. Never run two services against one database.

To adopt the per-user default, first stop **all** services and other writers using the source database. If the destination already exists, stop and decide which store to retain; this procedure refuses to overwrite or merge it. Back up the original database and its sidecars before proceeding. Run the following against the intended source; it uses SQLite's backup API, reserves the destination exclusively, and leaves the original in place. It does not remove a partial destination if backup fails.

```sh
python3 - /absolute/path/to/aviary.sqlite <<'PY'
import json
import os
import sqlite3
import subprocess
import sys
from pathlib import Path

source = Path(sys.argv[1]).resolve(strict=True)
paths = json.loads(subprocess.check_output(["aviary", "paths"], text=True))
destination = Path(paths["database"])
destination.parent.mkdir(mode=0o700, parents=True, exist_ok=True)
fd = os.open(destination, os.O_CREAT | os.O_EXCL | os.O_WRONLY, 0o600)
os.close(fd)
try:
    with sqlite3.connect(source.as_uri() + "?mode=ro", uri=True) as old:
        with sqlite3.connect(destination) as new:
            old.backup(new)
            if new.execute("PRAGMA integrity_check").fetchone() != ("ok",):
                raise RuntimeError("destination integrity check failed")
except Exception:
    print(f"Backup failed; inspect the newly created destination: {destination}", file=sys.stderr)
    raise
print(f"Backup created at {destination}; source retained at {source}")
PY
```

Verify the copied records and identities against the original before using the destination. Keep the source and sidecars as a backup; move them out of the old working directory only after verification, otherwise the safety check will continue to refuse default startup there. If a backup fails, inspect the destination created by that attempt before removing it or trying again. This process does not search other directories, merge stores, or establish OS-crash durability.
