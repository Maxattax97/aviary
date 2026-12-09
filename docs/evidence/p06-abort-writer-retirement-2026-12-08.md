# P-06 abortable writer retirement experiment

At 09:39–09:41 UTC on 2026-12-08, extended the isolated backend from the
[send-path experiment](p06-send-paths-retirement-2026-12-08.md). The
[review patch](p06-abort-writer-retirement-experiment.patch) is relative to
that experiment's patched `backend.rs`, not the production checkout. It stores
one `AbortHandle` per identity, wraps each peer writer in `Abortable`, and
aborts the previous writer on replacement and on disconnect or shutdown.

One Tokio in-memory test registers a peer with a writer that never completes a
write, waits until it enters `poll_write`, fills its actual bounded queue,
polls another targeted send pending, and registers a replacement. With the
experimental abort, that pending send wakes with an error within two seconds,
and its failure does not remove the replacement. Removing only the abort on
replacement caused the same test to time out; restoring it passed. Command:

```text
CCACHE_DISABLE=1 CARGO_TARGET_DIR=/tmp/aviary-vendored-test/target cargo test --locked --offline --manifest-path /tmp/aviary-success-fence/zeromq/Cargo.toml --no-default-features --features tokio-runtime,tcp-transport --lib abort_retirement_probe -- --nocapture
```

This mechanism is **not ready to integrate**. Aborting a writer can discard
queued messages or interrupt a partially written frame; already-sent or queued
message outcomes may be unknown, while the current send error does not encode
that distinction. Shutdown and connect are not yet serialized in the candidate;
abort registration cleanup, writer-failure races, multiple waiters,
receiver-side stream retirement, behavior under cancellation and task wakeup,
and alternate runtimes need design and tests. The old delayed-writer test from
the previous candidate expects a post-replacement writer-failure callback,
which aborting the writer changes; that test was not included in this focused
run. Nor does the probe use live sockets, normal service/CLI, remote networks,
OS crashes or representative operators. No P-06 or T-070/T-071 acceptance is
claimed. Do not apply this experiment without resolving those obligations.
