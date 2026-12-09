# P-06 writer session-fence experiment

At 09:48–09:50 UTC on 2026-12-07, tested a temporary modification of the dirty
ROUTER/PULL candidate backend in `/tmp/aviary-writer-fence/zeromq`. Each writer
receives a fresh reference-identity token; a mutex protects a temporary map of
current tokens and serializes writer-failure handling with peer registration.
The experiment is retained as [a review patch](p06-writer-session-experiment.patch)
relative to the uncommitted backend candidate. It is **not a production fix**
and has not been applied to the checkout. The temporary backend SHA-256 was
`08dee8d2ab88022c44321586fc8ad41e193a14afa87f8dc8341e0e1f40fcdbb0`.
The patch includes test-only instrumentation to signal completion of a writer
failure handler.

Against the isolated vendored package with Aviary's transport features, three
controlled tests passed: a delayed old writer fails after replacement without
removing the replacement; a failing current writer removes its own peer; and
100 ordinary connect/disconnect pairs leave no writer-session entries. The
first version retained all 100 entries on ordinary disconnect; cleanup was added
before the final passing test. Seven pre-existing generic backend unit tests
also passed. Command:

```text
CCACHE_DISABLE=1 CARGO_TARGET_DIR=/tmp/aviary-20261207-snapshot-target cargo test --locked --offline --manifest-path /tmp/aviary-writer-fence/zeromq/Cargo.toml --no-default-features --features tokio-runtime,tcp-transport --lib delayed_writer_diagnostic -- --test-threads=1
```

The experiment only fences writer failures. The unfenced receive EOF/error,
cached sends, monitor events, subscriber bookkeeping and fair-queue callbacks
can still retire a replacement. The prototype replaces asynchronous peer-map
upsert with a synchronous one while holding the session mutex. A pending send
can hold a peer-map guard across an await, so blocking or lock-order problems
must be resolved and exercised before using this design. Shutdown cleanup,
concurrent registrations, waiting senders, fairness, production feature
combinations and bounded total memory are also unverified. The tests use
in-memory framed I/O and do not establish live or remote transport behavior.
P-06 remains OPEN; do not ship this patch without the coordinated session and
subscriber design and normal-entry verification.
