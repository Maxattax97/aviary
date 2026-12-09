# P-06 bounded retirement-wait model

At 10:09–10:11 UTC on 2026-12-09, extended the test-only
[shared retirement model](p06-shared-retirement-model-2026-12-09.md). The
[relative patch](p06-bounded-retirement-waiters.patch) limits admitted waiter
handles to eight for this experiment. It marks the gate retired before
admission, rejects excess waiters explicitly, and returns a slot on cancellation
or future completion; dropping a completed future does not return it twice.
Eight is a test value, not an approved system capacity.

Seven offline model tests passed. They include 32 simultaneous admission
attempts with eight retained handles, rejection at capacity, slot reuse after
cancellation, reclamation on completion before handle drop, two active wakeups,
and 300 registration/release races. Disabling the admission bound made the
concurrent test fail with 32 admitted instead of eight; restoring it passed.

```text
CCACHE_DISABLE=1 CARGO_TARGET_DIR=/tmp/aviary-vendored-test/target cargo test --locked --offline --manifest-path /tmp/aviary-success-fence/zeromq/Cargo.toml --no-default-features --features tokio-runtime,tcp-transport --lib retirement_shared_model -- --test-threads=1
```

An admission failure occurs after the model has marked the session retired;
any real caller must handle that explicitly and must not publish a replacement
as though quiescence were established. Waiter count is only one resource bound;
connections, queued frames and other futures remain outside the model. Panic
paths during waiter construction, memory ordering, cancellation races,
reentrant wakes, shutdown arbitration, active writer integration, partial-frame
outcomes and actual transport remain unverified. This is not production code,
a proof, or an accepted P-06 fix. P-06/T-070/T-071 remain OPEN, including live,
remote, crash and operator acceptance.
