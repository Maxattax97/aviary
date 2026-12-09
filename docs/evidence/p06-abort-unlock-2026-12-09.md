# P-06 writer cancellation wake experiment

At 09:59–10:01 UTC on 2026-12-09, examined the unintegrated
[retired-reader candidate](p06-reader-retirement-2026-12-09.md). It called
`AbortHandle::abort` while holding lifecycle and, in these paths, writer-handle
locks. A controlled `Abortable` future with a reentrant custom waker observed
that it was called while one or both locks were held for replacement,
disconnect and shutdown. This is an in-memory probe, not an observed live
deadlock.

The [relative patch](p06-abort-unlock-experiment.patch) extracts the old abort
handles while locked and calls `abort` after releasing lifecycle. The same
probe passed all three cases. Twenty-four standalone backend-filtered tests and
12 fair-queue tests passed offline. All 105 binary unit tests also passed in the
overlaid synthetic service candidate at
`/tmp/aviary-abort-unlock-service-20261209`:

```text
CCACHE_DISABLE=1 CARGO_TARGET_DIR=/tmp/aviary-vendored-test/target cargo test --locked --offline --manifest-path /tmp/aviary-success-fence/zeromq/Cargo.toml --no-default-features --features tokio-runtime,tcp-transport --lib backend:: -- --test-threads=1
```

This is not an accepted fix. Deferring abort creates an interval after
replacement publication or shutdown marking in which the retired writer may
still be running. Whether it can write a partial frame or deliver old queued
traffic, and how each caller learns an unknown outcome, must be established
before integration. The probe installs its own abortable future and custom
waker; it does not exercise the complete socket or executor. Monitor and sender
wakes, drop behavior, concurrent lifecycle interactions, bounded resources,
other runtimes, normal listener, remote and operator acceptance remain open.
P-06/T-070/T-071 remain OPEN.
