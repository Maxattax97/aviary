# P-06 receive-session callback experiment

At 10:00–10:02 UTC on 2026-12-07, extended the temporary shared-backend
experiment under `/tmp/aviary-shared-backend/zeromq`. It combines the prior
fair-queue generation experiment with the backend's sender reference identity:
ROUTER, DEALER and PULL pass that identity into the queue and receive it back
on an EOF disconnect callback. The backend checks the identity under its
experimental lifecycle lock before removing a peer. Other fair-queue users
retain a compatibility callback that ignores the identity. The uncommitted
[review patch](p06-receive-session-experiment.patch) is relative to the current
dirty vendor files and includes temporary tests; it is **not an accepted fix**.

A deterministic multithreaded test registers a real in-memory ROUTER peer,
waits until its EOF callback is paused, registers a replacement under the same
identity, then releases the old callback. The replacement remained registered.
As a negative control, changing only that callback to use the old key-only
`peer_disconnected` path caused the same test to fail because the replacement
was removed; restoring the session check passed. The test uses channels to
coordinate the interval and does not use a live socket or handshake.

In the isolated package, using Aviary's transport features and offline locked
standalone dependencies, ten fair-queue tests, three ROUTER tests, seven backend
tests, two stale send-error tests and the old-writer failure test passed. For
example:

```text
CCACHE_DISABLE=1 CARGO_TARGET_DIR=/tmp/aviary-20261207-snapshot-target cargo test --locked --offline --manifest-path /tmp/aviary-shared-backend/zeromq/Cargo.toml --no-default-features --features tokio-runtime,tcp-transport --lib delayed_old_eof_callback_keeps_replacement -- --nocapture
```

The temporary fair queue, backend and router hashes were respectively
`ec3e5484e719eb9d5e6b4c5413aa6607d7a73c736097ad2fe7dc785b5c961427`,
`9620901eb5474c35eb0e1ac2b9890485fb8bbde6455556f86393c49d07a1394d`, and
`1088097f3383f3a56cb47c2a285a7e9a3c26c76a0980951dab6d2d823f2e1a2c`.

Do not integrate this experiment yet. The stream still yields items and read
errors without the session identity, so replacement can race after the queue's
check and the receiver can act on an old item or disconnect the new session.
Monitor events and service subscriber bookkeeping also remain key-only;
non-generic backends still use compatibility callbacks. Successful old sends,
round-robin requeue and cancellation, session retirement and busy-vs-full
subscriber behavior remain unresolved. Lifecycle lock ordering, shutdown,
waiting-future bounds, all supported runtime features, live reconnect,
remote/OS-crash and representative acceptance are unverified. P-06 remains
OPEN; no production fair-queue or session changes were made by this experiment.
