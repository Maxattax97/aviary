# P-06 candidate shutdown with a pending hint

At 10:26–10:28 UTC on 2026-12-07, tested shutdown of the temporary service
candidate in `/tmp/aviary-service-session`. An initial command used an
incomplete `--exact` test name and ran zero tests; it is not evidence. With the
correct name, a test that sent SIGTERM to its own isolated test process timed
out waiting for the service loop. A separate minimal Tokio SIGTERM-stream probe
also timed out after `kill(getpid(), SIGTERM)` returned success; it was
accidentally rerun unchanged after an instrumentation edit failed and timed out
again. The cause of signal delivery failure is not established. These failures
do not establish whether the service's real signal shutdown works and must not
be reported as a pass.

To isolate loop behavior from signal delivery, the temporary candidate wraps
the two real signal streams as shutdown futures and exposes an internal loop
accepting injected futures. A test starts that loop with synthetic framed
peers, subscribes, commits a channel mutation, holds the subscriber sender
lock until a hint is pending, then resolves an injected shutdown future. The
loop returns successfully without waiting for the held sender; after releasing
the test-held lock no change hint appears, and the committed channel is
present after reopening SQLite. Removing the shutdown select branch caused the
negative control to time out; restoring it passed. All 104 isolated binary
unit tests passed after the failed real-signal probes were removed from the
temporary candidate:

```text
CCACHE_DISABLE=1 CARGO_TARGET_DIR=/tmp/aviary-20261207-snapshot-target cargo test --locked --offline --manifest-path /tmp/aviary-service-session/Cargo.toml --bin aviary -- --test-threads=1
```

Temporary network source SHA-256:
`e2ee76a78321667aa40ad34a0ad6aa6c7315e42c7fa2351e8ad97561e0921ad3`.
The cumulative [review patch](p06-service-shutdown-experiment.patch) includes
experimental transport APIs, test instrumentation and a temporary feature
selection; it is **not an accepted production patch**.

This is an injected control event with synthetic peers, not verified delivery
of SIGTERM/SIGINT, normal listener startup, a real network disconnect, process
termination, OS-crash recovery or representative acceptance. The wrapper from
actual signal streams to the injected loop is unverified in this environment.
All prior session-fencing, lock-order, cancellation, round-robin, monitoring,
compatibility and total-memory gaps remain. P-06 remains OPEN.
