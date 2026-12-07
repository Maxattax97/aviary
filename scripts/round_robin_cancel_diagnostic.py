#!/usr/bin/env python3
"""Reproduce a cancelled round-robin send in a disposable HEAD archive.

This invokes the actual backend send path with in-memory peer queues.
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
pub(crate) async fn diagnostic_cancelled_round_robin_send() {
    use std::future::Future;
    use std::task::{Context, Poll};
    let backend = GenericSocketBackend::with_options(None, SocketType::PUSH, SocketOptions::default());
    let first: PeerIdentity = "first".parse().expect("peer id");
    let second: PeerIdentity = "second".parse().expect("peer id");
    let (mut first_tx, _first_rx) = mpsc::channel(1);
    let (second_tx, mut second_rx) = mpsc::channel(1);
    loop {
        match first_tx.try_send(Message::Message("fill".into())) {
            Ok(()) => {},
            Err(err) if err.is_full() => break,
            Err(err) => panic!("unexpected send error {err:?}"),
        }
    }
    backend.peers.upsert_async(first.clone(), Peer { send_queue: first_tx }).await;
    backend.peers.upsert_async(second.clone(), Peer { send_queue: second_tx }).await;
    backend.refresh_single_peer_cache();
    backend.round_robin.push(first.clone());
    backend.round_robin.push(second.clone());
    let mut send = Box::pin(backend.send_round_robin(Message::Message("cancelled".into())));
    let waker = futures::task::noop_waker();
    let mut cx = Context::from_waker(&waker);
    assert!(matches!(send.as_mut().poll(&mut cx), Poll::Pending));
    drop(send);
    assert_eq!(backend.peers.len(), 2);
    assert_eq!(backend.round_robin.len(), 1);
    for _ in 0..3 {
        backend.send_round_robin(Message::Message("delivered".into())).await.expect("send to remaining peer");
        assert!(second_rx.try_recv().is_ok());
    }
    println!("after cancellation: peers=2, scheduled=1; three sends went to second peer");
}
'''
LIB_HELPER = r'''
#[doc(hidden)]
pub async fn diagnostic_cancelled_round_robin_send() { backend::diagnostic_cancelled_round_robin_send().await }
'''
BINARY = r'''//! In-memory backend cancellation diagnostic.
#[tokio::main]
async fn main() { zeromq::diagnostic_cancelled_round_robin_send().await; }
'''


def main():
    revision = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip()
    print(f"Archived revision: {revision}", flush=True)
    archive = subprocess.check_output(["git", "archive", "--format=tar", revision], cwd=ROOT)
    with tempfile.TemporaryDirectory(prefix="aviary-round-robin-cancel-") as directory:
        snapshot = Path(directory)
        with tarfile.open(fileobj=io.BytesIO(archive)) as source:
            source.extractall(snapshot, filter="data")
        lib = snapshot / "vendor/zeromq/src/lib.rs"
        lib.write_text(lib.read_text() + LIB_HELPER)
        backend = snapshot / "vendor/zeromq/src/backend.rs"
        backend.write_text(backend.read_text() + HELPER)
        binary = snapshot / "src/bin/round_robin_cancel_diagnostic.rs"
        binary.parent.mkdir(exist_ok=True)
        binary.write_text(BINARY)
        env = {**os.environ, "CCACHE_DISABLE": "1"}
        subprocess.run(["cargo", "run", "--locked", "--offline", "--bin", "round_robin_cancel_diagnostic"], cwd=snapshot, env=env, check=True)


if __name__ == "__main__":
    main()
