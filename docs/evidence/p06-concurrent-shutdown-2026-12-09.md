# P-06 concurrent registration and shutdown probe

At 09:32–09:34 UTC on 2026-12-09, extended the isolated candidate from the
[shutdown registration experiment](p06-shutdown-registration-2026-12-08.md).
The [relative test patch](p06-concurrent-shutdown-probe.patch) starts peer
registration and shutdown together on two Tokio worker threads for 200 fresh
backends. Each iteration requires both operations to finish within two seconds,
then checks that peer, writer-abort and round-robin state is empty. The test
passed (one test, 200 iterations):

```text
CCACHE_DISABLE=1 CARGO_TARGET_DIR=/tmp/aviary-vendored-test/target cargo test --locked --offline --manifest-path /tmp/aviary-success-fence/zeromq/Cargo.toml --no-default-features --features tokio-runtime,tcp-transport --lib concurrent_shutdown_probe_20261209 -- --test-threads=1
```

This is a concurrent stress probe, not exhaustive scheduling or a proof of
lock ordering. It uses in-memory I/O, one socket type, and no blocked send,
read callback, live connection or cancellation. The candidate's earlier
session, error-outcome, partial-write and integration limitations still apply.
Python socket creation was denied with EPERM in this execution, so no live
service verification was possible. The candidate is not a production fix;
P-06 and T-070/T-071 remain OPEN.
