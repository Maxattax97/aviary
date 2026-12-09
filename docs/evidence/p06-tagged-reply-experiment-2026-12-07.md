# P-06 session-tagged receive and reply experiment

At 10:03–10:05 UTC on 2026-12-07, extended the temporary transport copy under
`/tmp/aviary-shared-backend/zeromq`. The fair queue has an internal tagged
poll while its existing `Stream` interface still returns untagged items. An
experimental ROUTER API returns a request with an opaque session token and
checks that token and enqueues a reply while holding the lifecycle lock. This
is not connected to the Aviary service. The [review patch](p06-tagged-reply-experiment.patch)
is relative to the dirty vendor files, includes temporary tests and
instrumentation, and is **not accepted for production**.

A real in-memory ROUTER test receives an old peer's framed request with its
session token, registers a replacement under the same identity, rejects the
old session's reply, then receives a new request and observes the new reply's
encoded frame at the new writer. With the token equality check temporarily
removed, the same test failed because the stale reply was accepted; restoring
the check passed. The test does not exercise a real handshake, a live socket or
the Aviary service. Four ROUTER tests passed after restoration. The earlier ten
fair-queue tests passed after the tagged-poll refactor. Command:

```text
CCACHE_DISABLE=1 CARGO_TARGET_DIR=/tmp/aviary-20261207-snapshot-target cargo test --locked --offline --manifest-path /tmp/aviary-shared-backend/zeromq/Cargo.toml --no-default-features --features tokio-runtime,tcp-transport --lib router::aviary_backpressure_tests -- --test-threads=1
```

Temporary backend, fair-queue and router SHA-256 values respectively:
`e04864c2716b8ec046446cd641b7ef4af847d6f08eba9af3d5b7c0737582ce11`,
`6ba6470c063563f6f32feae597b1535d6f5eaf33a29fd30fbbe072fb0116075e`,
`35e2c543d704ac12bf78898d873715d3da47e22af04184aea56c6f9add7f6f86`.

The ordinary `SocketRecv::recv` and service still discard session identity;
service work, acknowledgments, subscriber/used-peer tracking and monitor
events remain key-only. Checking a session only at receipt cannot fence a
reply after asynchronous storage work. Queue busy is still not safely handled
by subscriber coalescing. Tagged read errors are fenced only in the experimental
ROUTER API; other sockets and split paths are not fully covered. Successful old
sends, round-robin churn/cancellation, lock ordering, shutdown, notification
recovery, total-memory bounds and supported runtime combinations remain open.
There is no live, remote, OS-crash or representative acceptance. P-06 remains
OPEN and no product session API was changed by this experiment.
