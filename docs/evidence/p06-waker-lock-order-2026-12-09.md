# P-06 queue wake callbacks and lock ordering

At 09:51–09:53 UTC on 2026-12-09, inspected the unintegrated session-aware
fair-queue candidate. Its `StreamWaker::wake_by_ref` invokes the outer task
waker while holding the queue mutex. A controlled `ArcWake` callback used
`try_lock` to check whether it could reenter the queue; the test failed because
the mutex was held. This checks an in-memory reentrant callback, not an observed
live Tokio deadlock. The current checkout's fair queue has the same source
pattern; its full runtime behavior was not exercised here.

The [relative candidate patch](p06-stream-waker-lock-experiment.patch) takes the
outer waker while locked, then releases the queue mutex before waking it. The
probe passed, as did all 11 standalone fair-queue-filtered tests (including the
replacement regressions):

```text
CCACHE_DISABLE=1 CARGO_TARGET_DIR=/tmp/aviary-vendored-test/target cargo test --locked --offline --manifest-path /tmp/aviary-success-fence/zeromq/Cargo.toml --no-default-features --features tokio-runtime,tcp-transport --lib fair_queue:: -- --test-threads=1
```

Two further [diagnostic probes](p06-insert-clear-waker-probe.patch) checked
`QueueInner::insert` and `clear`; both failed the same unlocked-callback
assertion, while the modified stream-waker test passed. They were removed again
from the temporary candidate after recording the failures. Insert and clear are
called while their caller owns the queue lock, so fixing them requires changing
that ownership/wakeup interface and reviewing every caller. In the generic
backend the lifecycle lock can also be held around these operations; simply
releasing the queue mutex may not be enough to prevent all reentrancy or lock
inversion. Dropping streams and other callback/waker paths also need audit.

Neither the small stream-waker change nor its prerequisites are integrated.
No claim is made about live deadlocks, total memory, service behavior, other
socket types or runtime compatibility. P-06/T-070/T-071 remain OPEN, and the
existing in-flight outcome and loopback, remote, crash and operator gaps remain.
