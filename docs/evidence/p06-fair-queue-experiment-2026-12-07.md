# P-06 fair-queue generation experiment

At 09:44–09:45 UTC on 2026-12-07, developed a temporary fair-queue candidate
in `/tmp/aviary-fairqueue-candidate` from the unchanged vendored fair queue at
HEAD `9e0fd85`. It uses a per-insertion reference-identity generation, a
reclaimable FIFO ready deque and generation checks for in-flight poll results
and wakers. Removing or replacing a key also removes its queued ready entry.
The review artifact [p06-fair-queue-experiment.patch](p06-fair-queue-experiment.patch)
contains the experiment and its three new tests; it is **not an accepted patch**
and has not been applied to the product. The candidate file SHA-256 was
`d9274d2536e9f1aa989cddc797d93fc0ef51b2fb99fef63b88a1e9353dc08f44`.

An offline standalone crate with pinned local dependencies passed the seven
existing queue tests plus three controlled tests: discard a ready item from an
old stream replaced during its poll, ignore an old captured waker after removal
and replacement, and reclaim 10,000 inserted/removed ready entries without
polling. The earlier `tests/fair_queue_repro` Pending and EOF replacement
scenarios also returned the replacement's item without a stale disconnect.
Commands, using the temporary crate's generated lockfile:

```text
CCACHE_DISABLE=1 CARGO_TARGET_DIR=/tmp/aviary-fair-queue-repro/target cargo test --locked --offline --manifest-path /tmp/aviary-fairqueue-candidate/Cargo.toml --lib
CCACHE_DISABLE=1 CARGO_TARGET_DIR=/tmp/aviary-fair-queue-repro/target cargo run --locked --offline --manifest-path /tmp/aviary-fairqueue-candidate/Cargo.toml --bin repro
```

The first command reports 10 passing tests; the second reports the expected
replacement result in both cases. These are controlled in-memory schedules,
not complete concurrent, transport or service tests. In particular, the EOF
callback still carries only the key and is invoked outside the queue lock:
a replacement can occur after the old EOF is checked but before the callback,
allowing that callback to disconnect the new backend peer. A ready item can
similarly become stale after its generation check and before downstream
handling. Backend writer/cached-send failures, monitor events and subscriber
state are not fenced by this experiment. It also uses linear scans on removal,
has not been performance tested, and does not bound external retained wakers.
The backend needs a shared session token and atomic publication and retirement
across all these paths before this can be considered safe. Preserve unknown
outcomes and durable reconciliation. P-06 stays OPEN and live, remote, crash and
operator acceptance remain unverified.
