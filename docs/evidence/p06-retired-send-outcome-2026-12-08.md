# P-06 retired-send outcome experiment

At 09:41–09:43 UTC on 2026-12-08, extended the isolated
[abortable-writer experiment](p06-abort-writer-retirement-2026-12-08.md).
The [relative patch](p06-retired-send-outcome-experiment.patch) returns whether
`disconnect_if_current` removed the session under the lifecycle lock. When a
send queue fails after its session has been replaced or removed, cached and
non-cached targeted and round-robin branches now return a generic error whose
text states that the outcome is unknown. A failure still attributed to the
current session follows the previous error path. This is a conservative
classification experiment, not a typed public error contract.

The in-memory stalled-writer test now starts two blocked targeted sends, one
waiting behind the other, then replaces the peer. Both woke with the unknown
outcome text and the replacement remained registered. Seven existing backend
unit tests passed separately. These tests do not establish bounded waiter
counts or all race orderings, and the old writer may already have transmitted
or partially transmitted data before cancellation.

To check the larger candidate still compiles and its synthetic service tests
run, copied `/tmp/aviary-service-session` to `/tmp/aviary-retire-service` and
overlaid the experimental backend. All 104 binary unit tests passed:

```text
CCACHE_DISABLE=1 CARGO_TARGET_DIR=/tmp/aviary-20261207-snapshot-target cargo test --locked --offline --manifest-path /tmp/aviary-retire-service/Cargo.toml --bin aviary -- --test-threads=1
```

That is a temporary candidate containing test hooks and synthetic framed
peers, not the actual checkout or normal listener and CLI. In the checkout,
`network::request` propagates ZeroMQ errors as `AppError::Zmq`; no end-to-end
caller, stable-identity retry, CLI error presentation or cross-version
compatibility was exercised. The earlier abort, partial-frame, discarded
queue, shutdown/connect serialization, monitor, cleanup and memory limits
remain unresolved. The old delayed-writer vendor test expects a different
callback behavior and was not run. This experiment is not safe to ship and
P-06/T-070/T-071 remain OPEN; live loopback, remote and broader acceptance are
still required.
