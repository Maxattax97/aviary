# P-06 shared retirement wait model

At 10:07–10:09 UTC on 2026-12-09, extended the isolated
[single-waiter gate model](p06-retirement-gate-model-2026-12-09.md) with a
shared future. Beginning retirement sets the retired bit before returning the
future; the model distinguishes a busy writer from a retired writer. The shared
future has one underlying atomic waker and fans completion out to its clones;
it keeps only a weak reference back to the gate.

Five offline tests passed: two simultaneous live waiters are woken while a
third cancelled waiter is not; cancelling all waiters and later waiting still
observes quiescence; an idle writer retires immediately; dropping all owners
does not leave a gate reference cycle; and 300 races between waiter polling
and active-permit release either completed immediately or delivered a wake.
The first race test incorrectly polled a completed shared future twice and
panicked; it was corrected to poll again only after `Pending`.

```text
CCACHE_DISABLE=1 CARGO_TARGET_DIR=/tmp/aviary-vendored-test/target cargo test --locked --offline --manifest-path /tmp/aviary-success-fence/zeromq/Cargo.toml --no-default-features --features tokio-runtime,tcp-transport --lib retirement_shared_model -- --test-threads=1
```

The [test-only relative patch](p06-shared-retirement-model.patch) is not wired
to the writer or service. Each concurrent waiter can consume resources; no
admission limit or total-memory bound is established. The tests do not prove
all memory-ordering or wake/drop races, full reentrancy, arbitrary cancellation,
partial-write outcomes or atomic session publication. They use the local
futures implementation, not all supported runtimes or a live socket. The model
is not an accepted fix; P-06/T-070/T-071 and remote, crash and operator gates
remain OPEN.
