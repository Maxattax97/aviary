# P-06 shared sender and session fence in the backend

At 09:56–09:59 UTC on 2026-12-07, modified only a temporary copy of the
vendored ZeroMQ package at `/tmp/aviary-shared-backend/zeromq`, starting from
the existing uncommitted ROUTER/PULL candidate. The experiment shares each
futures mpsc sender behind an async mutex, drops the peer-map guard before
awaiting sends, and uses the sender's reference identity as a session token.
A lifecycle mutex serializes peer registration and session-checked retirement
for writer failures and failed targeted, round-robin and cached sends. A
[review patch](p06-shared-backend-experiment.patch) includes the temporary
tests and instrumentation; it is relative to the dirty checkout and is **not
an accepted production patch**.

With Aviary's `tokio-runtime,tcp-transport` features and the standalone
package's offline lockfile, the following controlled checks passed:

- A queued send blocked on a full old channel while a replacement registered;
  closing the old channel produced an error without removing the replacement,
  for both targeted and round-robin sends. Before adding session checks, both
  tests reproduced removal of the replacement. The first run after adding the
  checks still asserted that defective result and failed; after correcting the
  assertions to require survival, both passed.
- A gated old writer failed after replacement and the replacement remained.
- Repeated sends to an unread capacity-one peer became pending before 100
  sends; draining yielded exactly the number that had succeeded.
- Seven existing generic-backend tests and two ROUTER backpressure/routing tests
  passed. The ROUTER test uses in-memory framed output, not a live socket.

The test commands use `cargo test --locked --offline --manifest-path
/tmp/aviary-shared-backend/zeromq/Cargo.toml --no-default-features --features
tokio-runtime,tcp-transport --lib <test-filter> -- --test-threads=1`, with
`CCACHE_DISABLE=1` and
`CARGO_TARGET_DIR=/tmp/aviary-20261207-snapshot-target`. Filters were
`shared_backend_experiment_tests`, `old_writer_failure_keeps_new_peer`,
`repeated_sends_to_unread_peer_remain_bounded`, `backend::tests`, and
`router::aviary_backpressure_tests`. Candidate backend SHA-256:
`30a5eae881a330d5be7236a0cb69b66099fd2d46c4432e2e903e15e2d9519561`.

**Do not integrate yet.** Receive EOF/error and fair-queue callbacks still
identify only the peer key; a stale callback can remove a replacement. A
successful old send can remain in flight after replacement and a round-robin
success can requeue a stale identity; cancellation and queue churn remain
unfixed. ROUTER `try_send` returns an ordinary error when the sender mutex is
busy, but the service currently treats non-`BufferFull` errors as disconnects;
reporting busy as full would also be unsound for hint coalescing. The lifecycle
mutex and synchronous map operations have not been proven free of blocking,
lock inversions or races, including shutdown and other feature combinations.
The candidate does not bound waiting futures or establish total-memory bounds,
remote behavior, OS-crash recovery, normal service entry, or representative
acceptance. P-06 remains OPEN and the actual product files are unchanged by
this experiment.
