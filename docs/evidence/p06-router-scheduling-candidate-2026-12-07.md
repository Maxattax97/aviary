# P-06 scoped ROUTER/PULL scheduler candidate

At 09:38 UTC on 2026-12-07, on dirty worktree based on `9e0fd85`, changed
`vendor/zeromq/src/backend.rs` so only PUSH and DEALER register connections in
the generic backend's round-robin queue. ROUTER uses explicit identity routing;
PULL does not send. Added a vendored backend unit test for connection churn and
the expected registration of PUSH/DEALER. Updated the earlier ROUTER diagnostic
to expect zero retained entries after the fix. These changes are uncommitted.

In a temporary archive based on `06851f0`, overlaid the exact candidate backend
and used an injected helper with actual `GenericSocketBackend` and in-memory
framed I/O. 10,000 ROUTER connection/disconnect pairs left zero peers and zero
round-robin entries. A separate four-type probe ran 100 pairs each: ROUTER and
PULL left zero queue entries; PUSH and DEALER each retained 100, as before. A
single targeted ROUTER send and four PUSH/DEALER round-robin sends returned
success to in-memory queues. The probes did not verify frame delivery, fairness,
concurrent replacement, real handshakes or sockets. Their temporary helpers do
not ship in the candidate. The four-type probe was first invoked with an
incorrect working directory and failed to find its helper; after copying the
candidate backend from the checkout and rebuilding the helper it passed.

A targeted offline Rust test of the archived Aviary binary,
`receipt_migration_rolls_back_if_second_column_fails`, passed with 93 tests
filtered out; it does not test network behavior. `rustfmt --check`, Python
compilation of the diagnostic, and `git diff --check` passed. Attempting
`cargo test --locked --offline -p zeromq connection_churn_only_schedules_round_robin_socket_types`
failed because the vendored dependency is not a workspace member and requires
its own dev-dependencies; the new vendored unit test has not been executed.
The prior loopback capability probe failed with EPERM, so the full required
Rust suite and normal CLI, terminal and live transport workflows were not
rerun here. The changed diagnostic archives HEAD, so it must be run after a
candidate commit; running it before then exercises the old code.

This partial change does not fix PUSH/DEALER churn, cancelled sends, stale
session callbacks, fair-queue reclamation or subscriber fencing. It has not
been accepted or committed. Keep P-06 OPEN; verify the vendored unit test and
full Rust suite, live ROUTER/PULL and PUSH/DEALER operation and the broader
session-fencing requirements in an environment with the required capabilities.

## Standalone vendored unit checks

At 09:41 UTC, copied the working-tree vendored package to
`/tmp/aviary-vendored-test/zeromq`, added only `[workspace]` to its temporary
manifest, and resolved its dev-dependencies offline into a temporary lockfile
(SHA-256 `2b92c5ce3c35610dd4e70fe45739834384d0c0453e863b25c47f508191e866ee`).
The copied backend and working-tree backend both had SHA-256
`434463d80edfbcd61dbc47c73fbe59fa08fab044eaf00d7a62d3333029f823b6`.
The previously unrun `connection_churn_only_schedules_round_robin_socket_types`
test passed. With the temporary lockfile, both the seven backend unit tests
and seven fair-queue unit tests passed; the seven backend tests also passed
with `--no-default-features --features tokio-runtime,tcp-transport`, matching
the feature selection used by Aviary. For example:

```text
CCACHE_DISABLE=1 CARGO_TARGET_DIR=/tmp/aviary-20261207-snapshot-target cargo test --locked --offline --manifest-path /tmp/aviary-vendored-test/zeromq/Cargo.toml --no-default-features --features tokio-runtime,tcp-transport --lib backend::tests -- --test-threads=1
```

Separately, all 94 Aviary binary unit tests passed in the earlier `06851f0`
archive with the candidate backend overlaid and temporary diagnostic helper
present, using `cargo test --locked --offline --bin aviary -- --test-threads=1`.
That archive is not the full current dirty worktree. Neither the standalone
vendored lockfile nor those unit tests establish the project-wide locked test
suite, real network behavior, the outstanding cancellation and replacement
cases, or P-06 acceptance. The candidate remains uncommitted and P-06 OPEN.

## In-memory ROUTER interface delivery

At 09:43 UTC, added the uncommitted vendored test
`router::aviary_backpressure_tests::routed_send_after_peer_registration_reaches_only_target`.
It creates a real `RouterSocket`, registers two peers with in-memory framed I/O,
and calls `SocketSend::send` with the second identity. A recording writer checks
that the second peer receives the complete encoded `payload` frame and the
first receives no bytes. The test does not perform a greeting, handshake or
real socket operation. Its first version incorrectly tried to decode a data
frame with a fresh decoder that was waiting for a greeting and failed; the test
was corrected to assert the exact short data-frame bytes.

In the standalone vendored package described above, with the working-tree
`backend.rs` and `router.rs` copied into it, the corrected test and existing
ROUTER backpressure test passed using Aviary's `tokio-runtime,tcp-transport`
features. The copied and working `router.rs` SHA-256 was
`cc90b6a5d03396c424b84f188dc4ef2ba8ffffacc8ee05c8ec6fbeb520e176c9`.
`rustfmt --check` on both changed Rust files and `git diff --check` passed.
This is actual interface-to-in-memory-writer evidence, not live network,
PUSH/DEALER fairness, session-fencing or P-06 acceptance. The candidate remains
uncommitted.
