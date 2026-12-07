# P-06 ROUTER round-robin retention: source review

Reviewed 2026-12-07 at HEAD `51479755bb6dc216bfa51bb6e0a1d7848ad5480f`;
`vendor/zeromq/src/backend.rs` SHA-256
`d2e601c8242d3b58c7af2ce7bad53d7a1caca23d072d69cfce2e0d73c980bef8`
and `vendor/zeromq/src/router.rs` SHA-256
`86b4b5e769035e1e1a9dcec9e087565fc2da92fb9a2bfb5b1cbd4f751173ef13`.
These source paths were unchanged in the worktree.

`GenericSocketBackend::peer_connected` pushes the identity into `round_robin`
for every connection, independently of socket type. `peer_disconnected` removes
the peer, fair-queue stream, and notifier, but does not remove a round-robin
entry; `shutdown` also does not clear that queue. The only production consumer
of this queue is `send_round_robin`. ROUTER's `send`, split send half, and
`try_send` route by explicit identity instead; none calls `send_round_robin`.
Consequently, source inspection indicates each completed ROUTER connection adds
an entry that remains for the lifetime of that backend, including after its
peer disconnects. This is distinct from the fair-queue ready-event and stale
waker retention previously reproduced. It also means a fix limited to fair-queue
reclamation does not establish the P-06 total-memory bound.

This is a source-level inference, not a measured live memory profile or a claim
about a particular deployment's connection rate or message loss. A regression
check should use the real backend and ROUTER normal entry point to measure queue
state after repeated connect/disconnect and targeted replies; check shutdown and
reconnect, and separately cover PUSH and DEALER fairness and replacement under
churn. An implementation must preserve round-robin semantics where used and
coordinate session fencing across the backend and fair queue. Existing live
checks require loopback access, which failed with `EPERM` during this run. P-06
remains OPEN; no implementation or acceptance is claimed by this review.

## Offline backend reproduction

At 09:31 UTC, `CARGO_TARGET_DIR=/tmp/aviary-20261207-snapshot-target
python3 scripts/router_queue_retention_diagnostic.py` ran on an archive of
`39a42838c8e946d85e27eec6daf6d3ae3fcdfe33`. It injects a diagnostic helper
into the temporary copy only, then invokes the actual generic backend's
`peer_connected` and `peer_disconnected` methods with 10,000 distinct
identities and in-memory framed I/O. It observed `peers=0` and
`round_robin_entries=10000` and exited successfully after asserting that
observation. Exit zero reproduces the current defect; it is not an acceptance
pass. The procedure does not use a ROUTER handshake or live socket, measure
bytes retained, send messages, verify races, or establish a production workload.
The injected helper and binary are discarded with the temporary archive. The
script intentionally archives committed HEAD and does not test dirty worktree
source; the vendor source was unchanged in this run. P-06 and its live,
remote, memory-bound and session-fencing criteria remain OPEN.
