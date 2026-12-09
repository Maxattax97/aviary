# P-06 retired writer after replacement publication

At 10:01–10:04 UTC on 2026-12-09, tested the interval introduced by the
[deferred-abort candidate](p06-abort-unlock-2026-12-09.md). The
[relative test patch](p06-retired-writer-window-probe.patch) holds an in-memory
writer pending, enqueues an old-session message, and pauses registration after
the replacement session is published and lifecycle unlocked but before the old
writer is aborted. Releasing the old writer during that interval caused it to
emit bytes into its old in-memory sink. This demonstrates an old writer can
continue after replacement publication under this forced ordering. It does not
show a live network delivery, a complete frame, receipt by any peer, or a
service acceptance.

As a negative control, aborting the old writer before the test pause caused the
probe to time out waiting for the old write; restoring the candidate produced
the observed write again. All 25 backend-filtered tests passed, including this
diagnostic test, which deliberately asserts the hazard and is not a safety
acceptance test:

```text
CCACHE_DISABLE=1 CARGO_TARGET_DIR=/tmp/aviary-vendored-test/target cargo test --locked --offline --manifest-path /tmp/aviary-success-fence/zeromq/Cargo.toml --no-default-features --features tokio-runtime,tcp-transport --lib backend:: -- --test-threads=1
```

The first test-hook design used an `await` after a parking-lot guard and failed
the required Send bound; the controlled test instead pauses one of two Tokio
workers using a test-only channel after unlock. This deliberately widens the
window and is not production code. Moving abort back under the lock avoids this
particular window but reintroduces the reentrant-waker hazard. A safe retirement
contract must define the write/retire linearization point, partial-frame and
unknown-outcome behavior, and verify both without invoking external callbacks
under locks. The full candidate is unintegrated, and P-06/T-070/T-071 remain
OPEN alongside live, remote, crash and operator acceptance.
