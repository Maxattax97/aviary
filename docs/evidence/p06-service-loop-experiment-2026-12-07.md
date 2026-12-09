# P-06 in-memory service-loop busy-hint experiment

At 10:20–10:22 UTC on 2026-12-07, refactored the temporary service candidate
under `/tmp/aviary-service-session` so `serve` delegates its event loop after
normal listener and storage setup. A test-only in-memory framed feeder and busy
counter were added to its experimental vendored ROUTER behind `bench-internals`.
The cumulative [review patch](p06-service-loop-experiment.patch) is relative to
the dirty vendor files, unchanged working-tree network file and HEAD's Cargo
manifest. It includes test hooks and a temporary feature selection and is **not
an accepted production patch**.

The test runs the actual candidate service loop with two in-memory framed
peers and a disposable SQLite database. It submits a version-2 subscription,
observes its acknowledgment, holds that subscriber's sender lock, submits a
framed `create_channel` request from the second peer, and uses test-only
instrumentation to confirm that the service attempted a busy hint. After the
lock is released, it observes the retried change hint, confirms the mutation
reply was emitted, aborts the test task and reopens SQLite to verify the
channel row. As a negative control, dropping busy hints instead of scheduling
retry caused the test to time out waiting for the hint; restoring retry passed.
All 102 isolated binary unit tests passed:

```text
CCACHE_DISABLE=1 CARGO_TARGET_DIR=/tmp/aviary-20261207-snapshot-target cargo test --locked --offline --manifest-path /tmp/aviary-service-session/Cargo.toml --bin aviary -- --test-threads=1
```

The candidate network, router and backend source SHA-256 values respectively
were `0918961f3d29043d046587af5e80ae8b869cbd7ce1ba91ef4e9bc3a406669c5b`,
`5ff866b9476c2ee30c2ca9370a227aef742f0bc01d11637ef52d8acc25b04c3c` and
`1a6a4c213e30c7d7b36885442ea2ce7be7d8d4a7bff7b3124ac7e3718096f0e4`.

This exercises the candidate loop, request parsing, storage and hint retry in
one process with synthetic framed I/O. It does not call normal `serve` listener
setup, perform a real handshake or socket operation, run the CLI/terminal,
exercise graceful shutdown, or test actual disconnection, remote behavior or
OS crash. The test aborts its service task. Replacement under this exact loop,
monitor loss/reordering, session propagation on all paths, queue cancellation,
round-robin churn, lock ordering, compatibility, full project integration,
total-memory bounds and representative acceptance remain open. The experimental
feature and instrumentation must not be shipped as-is. P-06 remains OPEN.
