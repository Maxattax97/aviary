# P-06 delayed writer-failure cleanup experiment

At 09:36–09:38 UTC on 2026-12-09, revisited the old-writer failure test in
the unintegrated candidate. The previous version waited for a failure after
replacement, but replacement aborts the stalled writer, so that test's
expected callback need not occur.

The [relative test patch](p06-writer-failure-race-experiment.patch) adds
candidate-only test hooks and changes the test to release an injected writer
failure, pause its cleanup after the error has occurred, register a replacement
with the same identity, and then release cleanup. The replacement survived.
Changing the cleanup to the key-only `peer_disconnected` call as a negative
control made the test fail at the replacement-survival assertion; restoring the
session-aware cleanup passed. This exercises a possible failure/registration
ordering in memory; it does not prove all writer, cancellation or network
orderings.

With the restored candidate, all 21 backend-filtered standalone unit tests
passed offline, including the updated writer test, cached publication fence,
retirement, and shutdown probes:

```text
CCACHE_DISABLE=1 CARGO_TARGET_DIR=/tmp/aviary-vendored-test/target cargo test --locked --offline --manifest-path /tmp/aviary-success-fence/zeromq/Cargo.toml --no-default-features --features tokio-runtime,tcp-transport --lib backend:: -- --test-threads=1
```

A preliminary source inspection found that candidate registration, shutdown,
session-checked disconnect and the new cached lookup acquire lifecycle before
their nested backend locks; the fair-queue EOF callback drops its queue lock
before invoking disconnect. This is not a complete lock-order or reentrancy
audit, and does not cover every socket type or asynchronous cancellation.
The earlier warnings about partial frames, bounded waiters, response identity,
service bookkeeping, live sockets and remote acceptance still apply. Neither
this patch nor its prerequisite candidates are integrated; P-06 and
T-070/T-071 remain OPEN.
