# P-06 session-aware service experiment

At 10:06–10:09 UTC on 2026-12-07, built a temporary archive of `9003941`
at `/tmp/aviary-service-session`, overlaid the experimental tagged transport,
and changed its `src/network.rs`. The candidate receives a session token with
requests, rejects an already-stale session before processing, binds replies
and notifications to their originating session, and stores subscriber and
used-peer records with session tokens. A delayed key-only disconnect event
prunes a matching record only if its recorded session is no longer current.
A new session under the same identity is treated as fresh. The original
working-tree `src/network.rs` was unchanged (SHA-256
`2d2f805d7b29be98c6cb101b862333ef99e81f7c5d7bec925d484caad78c5532`);
the temporary candidate hash was
`9c7e39b8b741bdd2316016df9682a850d49c1bc34103674fd02aa38fece92feb`.
The [review patch](p06-service-session-experiment.patch) is relative to the
dirty vendor files and the working-tree network file; it includes tests and
experimental transport instrumentation and is **not accepted for production**.

`cargo check --locked --offline --bins` passed in the archive. All 96 binary
unit tests passed with `cargo test --locked --offline --bin aviary --
--test-threads=1`; this includes two new tests of the extracted bookkeeping
logic, not a live service test. The tests cover retaining a current replacement
on a delayed disconnect, pruning a stale record, and treating the first request
of a replacement as fresh. A negative control that treated freshness as
identity-only failed the replacement test; restoring the session comparison
passed. The prior tagged ROUTER experiment tested stale and current replies in
memory. These checks do not prove the service loop under concurrent network
traffic or all monitor-event interleavings.

Do not integrate yet. The candidate still maps a merely busy shared-sender
mutex to an ordinary send error; the service would remove a subscriber without
forcing a reconnect, while mapping busy to `BufferFull` would incorrectly assume
an existing queued hint. A bounded retry or explicit safe disconnect policy and
its wakeup, fairness and reconciliation tests are required. Receive read-error
paths and monitor events remain incompletely session-aware outside this service
path. Lifecycle lock ordering, shutdown, old successful sends, round-robin
cancellation/churn, total-memory bounds, protocol compatibility and other
runtime features remain unverified. No live CLI/terminal, remote, OS-crash or
representative acceptance was run. The candidate remains temporary; P-06 is
OPEN and the existing dirty checkout must be preserved.
