# P-06 delayed old-writer failure reproduction

At 09:47 UTC on 2026-12-07,
`CARGO_TARGET_DIR=/tmp/aviary-20261207-snapshot-target python3
scripts/stale_writer_diagnostic.py` passed in an isolated archive of
`9e0fd85` and separately against the dirty working-tree vendor sources. This
is a diagnostic that asserts the defective result, not an acceptance pass.
It copies the vendored package to a temporary workspace, resolves its own
dev-dependency lockfile offline, and injects the test in
`tests/prototypes/p06_stale_writer.rs` into that copy. The committed backend
hash was `d2e601c8242d3b58c7af2ce7bad53d7a1caca23d072d69cfce2e0d73c980bef8`;
the dirty candidate backend hash was
`434463d80edfbcd61dbc47c73fbe59fa08fab044eaf00d7a62d3333029f823b6`.

The actual generic ROUTER backend registers an old in-memory peer, queues a
message, and waits until the old writer is blocked in `poll_write`. It then
registers a new connection under the same identity, confirms that a peer is
present, releases the old writer to return a broken-pipe error, and observes
that the backend removes the replacement. Synchronization uses a notification
and a saved waker, not a timing assumption. This establishes a controlled
in-memory old-writer interleaving in the real backend; it does not prove a live
network occurrence, accepted message loss, or subscriber behavior.

A safe fix must fence writer failures by a shared session identity and
atomically associate the identity with the peer, receive queue and cache.
Queue callbacks, delayed monitor events and service bookkeeping need equivalent
fencing; the standalone fair-queue generation experiment alone cannot provide
it. P-06 remains OPEN, and the existing ROUTER/PULL registration candidate does
not fix this issue. Live reconnect, remote, failure and acceptance checks remain
outstanding.
