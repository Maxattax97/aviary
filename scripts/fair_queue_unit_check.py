#!/usr/bin/env python3
"""Run vendored fair-queue unit tests in an isolated offline crate.

This covers only the queue's existing unit tests, not the complete transport,
service, live reconnection, memory-bound or operator acceptance criteria.
"""
import os
from pathlib import Path
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parent.parent
MANIFEST = """[package]
name = "aviary-fair-queue-unit-check"
version = "0.0.0"
edition = "2021"
publish = false
[workspace]
[dependencies]
futures = "=0.3.34"
parking_lot = "=0.12.5"
tokio = { version = "=1.54.1", features = ["macros", "rt"] }
"""
LIB = """#[cfg(test)]
mod async_rt {
    pub use tokio::test;
}
mod fair_queue;
"""


def main():
    with tempfile.TemporaryDirectory(prefix="aviary-fair-queue-unit-") as directory:
        root = Path(directory)
        (root / "src").mkdir()
        (root / "Cargo.toml").write_text(MANIFEST)
        (root / "src/lib.rs").write_text(LIB)
        (root / "src/fair_queue.rs").write_bytes((ROOT / "vendor/zeromq/src/fair_queue.rs").read_bytes())
        env = {**os.environ, "CCACHE_DISABLE": "1"}
        manifest = str(root / "Cargo.toml")
        subprocess.run(["cargo", "generate-lockfile", "--offline", "--manifest-path", manifest], check=True, env=env)
        subprocess.run(["cargo", "test", "--locked", "--offline", "--manifest-path", manifest], check=True, env=env)


if __name__ == "__main__":
    main()
