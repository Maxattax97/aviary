# P-06 retired-reader destruction experiment

At 09:56–09:59 UTC on 2026-12-09, extended the unintegrated
[wake-transfer candidate](p06-wake-transfer-2026-12-09.md). A controlled
stream destructor used `try_lock` to test queue reentry during replacement,
removal and clear. Before the change all three observed the mutex held. The
first version of the probe also panicked during test cleanup and aborted; its
destructor was corrected to tolerate an already-dropped queue, after which the
three intended assertions failed cleanly.

The [relative candidate patch](p06-reader-retirement-experiment.patch) returns
retired streams from queue operations so callers can release the queue guard
before dropping them. The generic backend also releases its lifecycle guard
before destroying a retired reader; the candidate's SUB, REP, XPUB and
benchmark queue call sites were updated for the changed return values. The
queue probe then passed for replacement, removal and clear. A separate generic
backend probe used an actual framed reader whose destructor checks both mutexes:
replacement, disconnect and shutdown all passed. Reordering destruction before
lifecycle unlock as a negative control made all three observations fail;
restoring the order passed.

Twelve fair-queue and 22 backend-filtered standalone tests passed before the
additional targeted backend probe, which passed separately. The candidate was
overlaid on `/tmp/aviary-retired-reader-service-20261209`, where all 105 offline
binary unit tests passed, including synthetic service tests. For the targeted
backend check:

```text
CCACHE_DISABLE=1 CARGO_TARGET_DIR=/tmp/aviary-vendored-test/target cargo test --locked --offline --manifest-path /tmp/aviary-success-fence/zeromq/Cargo.toml --no-default-features --features tokio-runtime,tcp-transport --lib retired_reader_probe_20261209 -- --test-threads=1
```

This is not an accepted product fix. It relies on every caller handling the
returned wake and retired streams outside its locks; old queue tests that ignore
return values do not establish that invariant for future callers. Session tags,
wakers, senders, monitor callbacks, writer aborts and other values can still be
dropped or invoked under locks. The in-flight stream case, concurrent shutdown,
all runtimes and socket types, actual transport and remote/operator acceptance
remain open. No live deadlock is claimed. The patch is relative to previous
experimental candidates; P-06 and T-070/T-071 remain OPEN.
