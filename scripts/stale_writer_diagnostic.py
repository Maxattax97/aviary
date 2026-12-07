#!/usr/bin/env python3
"""Reproduce stale writer disconnection in a disposable vendored copy.

The test asserts current defective behavior; passing is not P-06 acceptance.
It copies working-tree vendor sources and never opens network sockets.
"""
import hashlib
import os
from pathlib import Path
import shutil
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parent.parent


def main():
    source = ROOT / "vendor/zeromq"
    for name in ("src/backend.rs", "src/fair_queue.rs"):
        digest = hashlib.sha256((source / name).read_bytes()).hexdigest()
        print(f"{name}: {digest}", flush=True)
    with tempfile.TemporaryDirectory(prefix="aviary-stale-writer-") as directory:
        copy = Path(directory) / "zeromq"
        shutil.copytree(source, copy)
        manifest = copy / "Cargo.toml"
        manifest.write_text(manifest.read_text() + "\n[workspace]\n")
        backend = copy / "src/backend.rs"
        test = (ROOT / "tests/prototypes/p06_stale_writer.rs").read_text()
        # Strip the standalone file's inner doc comment before appending.
        backend.write_text(backend.read_text() + "\n" + test.split("\n", 1)[1])
        env = {**os.environ, "CCACHE_DISABLE": "1"}
        subprocess.run(["cargo", "generate-lockfile", "--offline", "--manifest-path", str(manifest)], check=True, env=env)
        subprocess.run([
            "cargo", "test", "--locked", "--offline", "--manifest-path", str(manifest),
            "--no-default-features", "--features", "tokio-runtime,tcp-transport",
            "--lib", "old_writer_failure_removes_new_peer_diagnostic", "--", "--nocapture",
        ], check=True, env=env)


if __name__ == "__main__":
    main()
