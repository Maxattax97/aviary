# P-06 deferred queue wake experiment

At 09:53–09:56 UTC on 2026-12-09, extended the unintegrated
[waker-lock candidate](p06-waker-lock-order-2026-12-09.md). The
[relative patch](p06-wake-transfer-experiment.patch) makes queue insertion and
clear return the pending waker rather than invoking it while the queue mutex is
held. Generic backend registration and shutdown release both queue and
lifecycle locks before waking. SUB, REP, XPUB and the benchmark helper were
also updated to wake after their queue guard ends; an initial call-site search
missed REP, XPUB and the benchmark helper, which a broader source search found.

A controlled generic-backend test installs a custom reentrant waker and checks
that it can acquire both mutexes during registration and shutdown. It passed.
Moving registration's wake back under lifecycle caused the corresponding
assertion to fail; independently doing the same for shutdown caused its
assertion to fail. The first test build attempted to access a private queue
field and failed; it was corrected to install a waiter by polling a fresh queue.
All 22 backend-filtered standalone tests and the 11 queue-filtered tests passed.
Overlaid the candidate on `/tmp/aviary-wake-service-20261209`; all 105 offline
binary unit tests passed, including synthetic service-loop tests.

```text
CCACHE_DISABLE=1 CARGO_TARGET_DIR=/tmp/aviary-vendored-test/target cargo test --locked --offline --manifest-path /tmp/aviary-success-fence/zeromq/Cargo.toml --no-default-features --features tokio-runtime,tcp-transport --lib backend:: -- --test-threads=1
CCACHE_DISABLE=1 CARGO_TARGET_DIR=/tmp/aviary-20261207-snapshot-target cargo test --locked --offline --manifest-path /tmp/aviary-wake-service-20261209/Cargo.toml --bin aviary -- --test-threads=1
```

This is not an accepted fix. It introduces a return value that every future
queue caller must honor; omitted wakeups can stall consumers. The generic test
covers only two synchronous reentrant wake orderings, not all races or the
SUB/REP/XPUB paths. Queue removal, replacement and clear can still drop streams
or other objects while locks are held; callback reentrancy and lock ordering
remain to be audited. Other runtime features, live socket behavior, cancellation,
in-flight sends, total resources, remote and operator acceptance remain open.
The patch is relative to prior experimental candidates, not current product
source. P-06 and T-070/T-071 remain OPEN.
