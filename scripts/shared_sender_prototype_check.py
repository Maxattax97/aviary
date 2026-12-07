#!/usr/bin/env python3
"""Run the standalone bounded-sender experiment, not the Aviary transport."""
import os
from pathlib import Path
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parent.parent
MANIFEST = '''[package]
name = "aviary-shared-sender-experiment"
version = "0.0.0"
edition = "2021"
[workspace]
[dependencies]
futures = "=0.3.34"
tokio = { version = "=1.54.1", features = ["macros", "rt", "time"] }
'''


def main():
    with tempfile.TemporaryDirectory(prefix="aviary-shared-sender-") as directory:
        root = Path(directory)
        (root / "src").mkdir()
        (root / "Cargo.toml").write_text(MANIFEST)
        (root / "src/lib.rs").write_bytes((ROOT / "tests/prototypes/p06_shared_sender.rs").read_bytes())
        manifest = str(root / "Cargo.toml")
        env = {**os.environ, "CCACHE_DISABLE": "1"}
        subprocess.run(["cargo", "generate-lockfile", "--offline", "--manifest-path", manifest], check=True, env=env)
        subprocess.run(["cargo", "test", "--locked", "--offline", "--manifest-path", manifest], check=True, env=env)


if __name__ == "__main__":
    main()
