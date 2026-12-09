# P-06 fenced writer-future model

At 10:11–10:14 UTC on 2026-12-09, extended the isolated
[bounded retirement model](p06-bounded-retirement-waiters-2026-12-09.md). The
[relative test-only patch](p06-fenced-writer-model.patch) wraps a future so it
holds an atomic gate permit during each `poll`. Retirement rejects new polls
and waits for the active permit to be released. Permit release atomically
observes whether retirement already began; if it did, the wrapper reports an
unknown outcome even if the inner poll returned success. No mutex is held by
the gate while polling the inner future.

A forced two-thread test wrapped the candidate's actual `write_message_queue`
future around an in-memory framed writer. It paused the writer inside a poll,
began retirement and verified that the quiescence wait remained pending. After
release, the old sink received bytes, the fenced future reported unknown, and
the retirement wait became ready. A separate test verified a retired gate does
not poll its inner future. Removing the unknown-outcome check made the queued
writer test fail; restoring it passed. All 10 model tests passed offline:

```text
CCACHE_DISABLE=1 CARGO_TARGET_DIR=/tmp/aviary-vendored-test/target cargo test --locked --offline --manifest-path /tmp/aviary-success-fence/zeromq/Cargo.toml --no-default-features --features tokio-runtime,tcp-transport --lib retirement_shared_model -- --test-threads=1
```

This is still a test model: it is not installed around the running backend
writer and does not coordinate connection publication, shutdown, sender
outcomes or overflow admission. Its paused poll deliberately blocks a test
thread. A single poll of the real writer future may process multiple batches
without yielding, so no quiescence or resource-time bound follows from this
test. Bytes already emitted cannot be retracted, and full-frame delivery,
partial writes, cancellation and arbitrary callback reentrancy remain open.
No live network, remote, crash or operator evidence was obtained. P-06 and
T-070/T-071 remain OPEN.
