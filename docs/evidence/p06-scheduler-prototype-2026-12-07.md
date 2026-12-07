# P-06 reclaimable scheduler experiment

At 09:35 UTC on 2026-12-07, evaluated a standalone design in
`tests/prototypes/p06_scheduler.rs`; it is not wired into Aviary or ZeroMQ.
An identity maps to one current reference-identity token and at most one ready
entry. Replacement removes its queued entry and installs a fresh token; a
checked-out send owns a lease whose drop requeues only if its token is still
current. Removal also checks the token. The prototype uses a mutex and scans
the ready deque on replacement/removal; it has not been performance tested.

`rustc --edition=2021 --test tests/prototypes/p06_scheduler.rs -o
/tmp/aviary-scheduler-prototype/scheduler_test &&
/tmp/aviary-scheduler-prototype/scheduler_test` passed five tests on Linux:
100,000 sequential connect/remove pairs; 100,000 replacements while an old
lease is held; stale lease and stale removal after replacement; removal during
a lease; and FIFO rotation when a lease is dropped. These tests exercise a
standalone sequential model; they do not demonstrate thread races, actual
network sends or backend safety. Each outstanding old lease retains its token,
so overall memory also depends on a bound on concurrent in-flight work.

Before integration, decide behavior when all active peers have checked-out
leases: the current backend's `None` result means no peers, which would be
incorrect if it merely means busy. Establish wakeup and cancellation semantics,
lock ordering with peer registration, atomic connection publication, and
session-fenced cached sends, writers, fair queue, monitor events and subscriber
state. Test failure and replacement while a send is waiting and cover PUSH and
DEALER fairness and frame delivery. Live ROUTER/CLI/terminal, remote and broader
acceptance remain necessary. No production code was changed; P-06 remains OPEN.
