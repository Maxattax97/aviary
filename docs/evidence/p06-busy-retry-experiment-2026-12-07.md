# P-06 event-driven busy-hint retry experiment

At 10:10–10:13 UTC on 2026-12-07, extended the temporary
`/tmp/aviary-service-session` candidate. Its experimental transport now
returns a distinct `QueueBusy` when a session's shared sender mutex is held;
`BufferFull` remains reserved for a full queue. A session can expose a future
that completes when that mutex becomes available. The candidate service keeps
at most one pending hint waiter per subscriber identity/session in a map,
polls these waiters in its event loop, retries on readiness, and removes stale
waiters on replacement, disconnect or subscriber removal. Duplicate busy hints
for the same session retain the existing waiter. The
[review patch](p06-busy-retry-experiment.patch) includes the earlier temporary
session changes and is relative to the dirty checkout. It is **not an accepted
production patch**; the temporary vendored package also used its own offline
lockfile and a temporary `[workspace]` manifest entry, not represented in the
patch.

The isolated Aviary binary unit suite passed 98 tests, including four service
bookkeeping tests. New controlled tests check that 100 duplicate schedules
retain one waiter, sender readiness wakes its task, and replacement drops the
old waiter. Five vendored ROUTER tests passed with Aviary's transport features;
the added test holds a sender lock, observes `QueueBusy`, verifies the waiter
is actually woken when the lock is released, then successfully queues a hint.
As a negative control, changing only busy to `BufferFull` made that test fail;
restoring `QueueBusy` passed. Commands used `CCACHE_DISABLE=1` and
`CARGO_TARGET_DIR=/tmp/aviary-20261207-snapshot-target`:

```text
cargo test --locked --offline --manifest-path /tmp/aviary-service-session/Cargo.toml --bin aviary -- --test-threads=1
cargo test --locked --offline --manifest-path /tmp/aviary-service-session/vendor/zeromq/Cargo.toml --no-default-features --features tokio-runtime,tcp-transport --lib router::aviary_backpressure_tests -- --test-threads=1
```

Candidate network SHA-256:
`8ae6e1afc85c8356eadd37f3bd390282060ac424f99ac971da5f18376ba34849`;
backend: `7ce675829b95c05e1aa19807370ac27c2c848f3c1ba9f9e6aff2dcb4ebc7de68`;
router: `9cd027ab6ccaaf08a36472e26a6130050a801d149952bca77a3cae5c68b938ff`.

The tests exercise the transport readiness signal and service bookkeeping
separately, not a live service retry after a durable mutation. Repeated
contention, fairness, lost/delayed monitor events, indefinite old-lock holders,
shutdown, task cancellation and all races remain unproven. An ordinary reply
that encounters `QueueBusy` is still dropped; the caller must treat the outcome
as unknown and retry its stable identity. The tagged service and transport have
other unresolved read-error/session, successful old-send, round-robin,
locking, protocol and total-memory obligations in earlier evidence. No live,
remote, OS-crash or representative acceptance was run. P-06 stays OPEN; do not
integrate or ship this experiment until its full criteria and normal-entry
checks are satisfied.
