# P-06 combined in-memory busy-hint experiment

At 10:14–10:16 UTC on 2026-12-07, extended the temporary session-aware service
and transport under `/tmp/aviary-service-session`. The candidate factors its
notification enqueue/retry behavior into `attempt_hint`, used by both the
mutation broadcast and readiness retry paths. A temporary `bench-internals`
feature exposes in-memory peer registration and a sender-lock test hook; these
are test scaffolding, not an approved public or production interface. The
[review patch](p06-combined-busy-experiment.patch) is relative to the current
dirty vendor files, unchanged working-tree `src/network.rs`, and committed
HEAD's Cargo manifest. It includes test hooks and is **not an accepted patch**.

A focused in-process test uses a disposable SQLite store, the actual candidate
`Storage::handle` and `attempt_hint`, and an actual candidate ROUTER with an
in-memory framed writer. It commits channel creation, holds the subscriber's
sender lock, confirms the hint becomes one pending retry without marking the
queue full, releases the lock, polls the service readiness helper, retries the
hint and observes its encoded payload at the writer. It then reopens SQLite and
confirms the channel row remains. A negative control that discarded `QueueBusy`
instead of scheduling a retry failed at the expected pending-hint assertion;
restoring the retry passed. The first test compile failed because `assert_eq!`
required `RouterSession: Debug`; the assertion was corrected and rerun.

All 99 candidate Aviary binary unit tests passed in the isolated archive:

```text
CCACHE_DISABLE=1 CARGO_TARGET_DIR=/tmp/aviary-20261207-snapshot-target cargo test --locked --offline --manifest-path /tmp/aviary-service-session/Cargo.toml --bin aviary -- --test-threads=1
```

The temporary network and router SHA-256 values were
`a32f6b76c6a9cfe49b7de67e9cb924d405c2587fd50f962e4822b0e0326c2b0b` and
`5cecd7c7115a402104dd24726d879af36a344268cb278db0ae8775da78e4b772`.
This test calls the shared service helper directly after storage succeeds; it
does not run `serve`, its socket listener, the normal protocol/CLI, a real
handshake or a remote peer. It does not prove delivery across disconnection,
multiple subscribers, contention fairness, task shutdown, delayed monitor
signals or an OS crash. The temporary manifest enables test-only hooks and
must not be shipped as-is. Session fencing outside the tested paths, ordinary
busy replies, round-robin cancellation/churn, lock ordering and total memory
remain open. P-06 is OPEN; live normal-entry and broader acceptance remain
required.
