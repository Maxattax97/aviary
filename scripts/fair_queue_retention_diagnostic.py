#!/usr/bin/env python3
"""Report retained fair-queue entries after offline insert/remove churn.

This diagnostic instruments a temporary source copy. Counts alone are not a
production memory bound or a session-replacement acceptance test.
"""
import os
from pathlib import Path
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parent.parent
SOURCE = ROOT / "vendor/zeromq/src/fair_queue.rs"
MARKER = "    pub fn remove(&mut self, k: &K) {"
INSTRUMENTATION = """    pub fn diagnostic_counts(&self) -> (usize, usize, usize) {
        (self.streams.len(), self.ready_queue.len(), self.queued.len())
    }

"""
MANIFEST = """[package]
name = "aviary-queue-retention-diagnostic"
version = "0.0.0"
edition = "2021"
publish = false

[workspace]

[dependencies]
futures = "=0.3.34"
parking_lot = "=0.12.5"
"""
PROGRAM = r'''mod fair_queue;
use fair_queue::FairQueue;
use futures::{stream, Stream};
use std::{pin::Pin, sync::{Arc, Mutex}, task::{Context, Poll, Waker}};

fn run(repeated_key: bool) {
    let queue = FairQueue::<_, usize>::new(true);
    let inner = queue.inner();
    let mut guard = inner.lock();
    for n in 0..10_000 {
        let key = if repeated_key { 7 } else { n };
        guard.insert(key, stream::pending::<u8>());
        guard.remove(&key);
    }
    let (streams, events, keys) = guard.diagnostic_counts();
    println!("{}: streams={streams}, ready_events={events}, queued_keys={keys}",
             if repeated_key { "repeated key" } else { "distinct keys" });
}

struct CaptureWake(Arc<Mutex<Vec<Waker>>>);

impl Stream for CaptureWake {
    type Item = u8;
    fn poll_next(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<u8>> {
        self.0.lock().expect("capture lock").push(cx.waker().clone());
        Poll::Pending
    }
}

fn stale_wakes() {
    let mut queue = FairQueue::<CaptureWake, usize>::new(true);
    let inner = queue.inner();
    let captured = Arc::new(Mutex::new(Vec::new()));
    let waker = futures::task::noop_waker();
    let mut cx = Context::from_waker(&waker);
    for key in 0..1_000 {
        inner.lock().insert(key, CaptureWake(captured.clone()));
        assert!(Pin::new(&mut queue).poll_next(&mut cx).is_pending());
        inner.lock().remove(&key);
    }
    println!("before stale wakes: {:?}", inner.lock().diagnostic_counts());
    for waker in captured.lock().expect("capture lock").iter() {
        waker.wake_by_ref();
    }
    println!("after stale wakes: {:?}", inner.lock().diagnostic_counts());
}

fn main() {
    run(false);
    run(true);
    stale_wakes();
}
'''


def main():
    source = SOURCE.read_text()
    if source.count(MARKER) != 1:
        raise RuntimeError("Queue structure changed; review the diagnostic instrumentation")
    with tempfile.TemporaryDirectory(prefix="aviary-fair-queue-diagnostic-") as directory:
        root = Path(directory)
        (root / "src").mkdir()
        (root / "Cargo.toml").write_text(MANIFEST)
        (root / "src/main.rs").write_text(PROGRAM)
        (root / "src/fair_queue.rs").write_text(source.replace(MARKER, INSTRUMENTATION + MARKER))
        env = {**os.environ, "CCACHE_DISABLE": "1"}
        subprocess.run(["cargo", "generate-lockfile", "--offline", "--manifest-path", str(root / "Cargo.toml")],
                       check=True, env=env)
        subprocess.run(["cargo", "run", "--locked", "--offline", "--quiet", "--manifest-path", str(root / "Cargo.toml")],
                       check=True, env=env)
    print("Diagnostic only: assess counts and the complete session and memory bounds separately.")


if __name__ == "__main__":
    main()
