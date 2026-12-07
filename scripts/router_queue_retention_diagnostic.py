#!/usr/bin/env python3
"""Reproduce ROUTER backend queue retention in a disposable HEAD archive.

This invokes real backend connection/disconnection methods with in-memory I/O.
A zero exit means the observation was reproduced, not that P-06 passed.
"""
import io
import os
from pathlib import Path
import subprocess
import tarfile
import tempfile

ROOT = Path(__file__).resolve().parent.parent
HELPER = r'''
#[doc(hidden)]
pub async fn diagnostic_router_queue_churn(iterations: usize) -> (usize, usize) {
    use crate::backend::GenericSocketBackend;
    use crate::codec::FramedIo;
    use futures::io::Cursor;
    use std::sync::Arc;
    let backend = Arc::new(GenericSocketBackend::with_options(None, SocketType::ROUTER, SocketOptions::default()));
    for i in 0..iterations {
        let peer_id = format!("diagnostic-{i}").parse().expect("valid identity");
        let io = FramedIo::new(Box::new(Cursor::new(Vec::<u8>::new())), Box::new(Cursor::new(Vec::<u8>::new())), Arc::new(SocketOptions::default()));
        backend.clone().peer_connected(&peer_id, io).await;
        backend.peer_disconnected(&peer_id);
    }
    (backend.peers.len(), backend.round_robin.len())
}
'''
BINARY = r'''//! Isolated diagnostic for backend bookkeeping.
#[tokio::main]
async fn main() {
    let (peers, entries) = zeromq::diagnostic_router_queue_churn(10_000).await;
    println!("after 10000 connection/disconnect pairs: peers={peers}, round_robin_entries={entries}");
    assert_eq!(peers, 0);
    assert_eq!(entries, 10_000);
}
'''


def main():
    revision = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip()
    print(f"Archived revision: {revision}", flush=True)
    archive = subprocess.check_output(["git", "archive", "--format=tar", revision], cwd=ROOT)
    with tempfile.TemporaryDirectory(prefix="aviary-router-retention-") as directory:
        snapshot = Path(directory)
        with tarfile.open(fileobj=io.BytesIO(archive)) as source:
            source.extractall(snapshot, filter="data")
        lib = snapshot / "vendor/zeromq/src/lib.rs"
        lib.write_text(lib.read_text() + HELPER)
        binary = snapshot / "src/bin/router_retention_diagnostic.rs"
        binary.parent.mkdir(exist_ok=True)
        binary.write_text(BINARY)
        env = {**os.environ, "CCACHE_DISABLE": "1"}
        subprocess.run(["cargo", "run", "--locked", "--offline", "--bin", "router_retention_diagnostic"], cwd=snapshot, env=env, check=True)


if __name__ == "__main__":
    main()
