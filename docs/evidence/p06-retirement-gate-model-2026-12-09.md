# P-06 writer retirement gate model

At 10:05–10:07 UTC on 2026-12-09, built an isolated, test-only
[atomic gate model](p06-retirement-gate-model.patch) in the temporary vendored
crate. It models one writer poll at a time: entering claims an active bit,
beginning retirement sets a permanent retired bit, new entries are refused,
and a retirement waiter sees quiescence only after the active permit is
dropped. A wake callback reenters the model without a mutex held. Tests passed
for retirement with and without an active permit and 300 enter/retire thread
races. Disabling the retired-bit transition caused all three invariant tests
to fail; restoring it passed.

A fourth diagnostic registered two different concurrent retirement waiters.
The model's single `AtomicWaker` notified only the later waiter. That passing
diagnostic asserts a limitation: the earlier waiter could remain asleep. The
model also does not enforce that `poll_quiescent` follows `begin_retire`, or
distinguish an active-writer contention result from a retired result. It is not
safe to integrate as written. A real design needs either enforced single-owner
retirement with cancellation and replacement/shutdown arbitration, or a
bounded multi-waiter mechanism, plus a precise publication and partial-frame
contract.

```text
CCACHE_DISABLE=1 CARGO_TARGET_DIR=/tmp/aviary-vendored-test/target cargo test --locked --offline --manifest-path /tmp/aviary-success-fence/zeromq/Cargo.toml --no-default-features --features tokio-runtime,tcp-transport --lib retirement_gate_model -- --test-threads=1
```

This is not connected to the writer, backend or service and is not a model
checker or proof of memory ordering. It says nothing about actual ZeroMQ
transport, remote delivery, OS crash or operator acceptance. P-06 and
T-070/T-071 remain OPEN.
