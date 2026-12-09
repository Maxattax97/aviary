# P-06 active write poll and cancellation

At 10:04–10:05 UTC on 2026-12-09, tested a distinct interleaving from the
[deferred-abort window](p06-retired-writer-window-2026-12-09.md). A test-only
in-memory `AsyncWrite` pauses inside its write poll on one Tokio worker. While
that poll is active, another worker registers a same-identity replacement and
returns after aborting the old writer. Releasing the paused poll then lets it
emit bytes into its old sink. The [relative probe](p06-active-poll-abort-probe.patch)
passed, demonstrating that abort does not interrupt a write poll already running.
The first build failed because the test receiver was not `Sync`; wrapping it in
a mutex fixed the fixture.

All 26 backend-filtered standalone tests passed, including this diagnostic,
which deliberately asserts the hazard:

```text
CCACHE_DISABLE=1 CARGO_TARGET_DIR=/tmp/aviary-vendored-test/target cargo test --locked --offline --manifest-path /tmp/aviary-success-fence/zeromq/Cargo.toml --no-default-features --features tokio-runtime,tcp-transport --lib backend:: -- --test-threads=1
```

The fixture deliberately blocks inside `poll_write` to force a scheduling
boundary; production `poll_write` implementations must not block this way.
It models an already-running synchronous poll, not its duration or a live
network write. The bytes went to the old in-memory sink; no peer receipt,
complete frame, or accepted application operation was established. Aborting
inside the lifecycle lock cannot by itself prove that an active poll has ended,
and also retains the separate reentrant-waker problem.

A candidate retirement contract must define what happens to an already-started
write, queued frames and client outcomes, then coordinate publication,
cancellation and wakeup without blocking an executor or invoking arbitrary
callbacks under backend locks. This probe is not an implementation or an
acceptance test. P-06 and T-070/T-071 remain OPEN; real listener, remote, crash
and operator evidence are still absent.
