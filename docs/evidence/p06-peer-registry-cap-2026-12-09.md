# P-06 request-session registry capacity experiment

At 09:38–09:41 UTC on 2026-12-09, inspected the unintegrated session-aware
service candidate. It pruned its `used_peers` map at 1,024 entries, but if all
entries remained current it inserted further identities anyway. This is a
source-level bound failure; no process-memory benchmark or live saturation was
run.

The experimental [service patch](p06-peer-cap-network-experiment.patch) and
[ROUTER patch](p06-peer-cap-router-experiment.patch) cap that registry at 1,024
in non-test builds. At capacity the candidate prunes stale sessions; a new
identity that still cannot fit has its exact session retired before processing
its request. Existing identities, including replacements, can continue. The
connection is retired rather than kept untracked because later accepting a
subscription on a connection that already issued a request would violate the
dedicated-subscription rule. No reply is promised for the rejected request;
client timeout and retry behavior still require live validation. This threshold
and rejection policy are an engineering experiment, not an approved deployment
capacity or claim that total process memory is bounded.

A synthetic service-loop test uses a test-only cap of four. It fills the
registry with real candidate service-info requests, observes the fifth session
retired without a reply, verifies an existing session survives, registers a
same-identity replacement at capacity, verifies a stale retirement cannot
remove the replacement, and verifies a fresh session is admitted after a slot
is freed. Disabling the admission guard made the test time out waiting for
rejection; restoring it passed. The first test compile failed because it used
the signal-specific wrapper instead of the generic shutdown helper; corrected
before running. All 105 candidate binary unit tests passed offline; `cargo
check --locked --offline --bins` also passed with the non-test constant.

```text
CCACHE_DISABLE=1 CARGO_TARGET_DIR=/tmp/aviary-20261207-snapshot-target cargo test --locked --offline --manifest-path /tmp/aviary-retire-service/Cargo.toml --bin aviary -- --test-threads=1
```

These patches are relative to the prior `/tmp/aviary-retire-service` candidate,
which also overlaid the backend from the [writer race experiment](p06-writer-failure-race-2026-12-09.md).
Tested SHA-256: network `62f282adccb4aef3d698876e19c3f13ddb4879bc0f749160e5f89640eda6c5a8`,
backend `632ebb5930855fd2310547d0d9b5e895dae198948da80acb78e5722aab74603d`,
router `82ec9a3f8369a9b0e732617d595ab8effdbf348cb4386d83502a59414ad0b33b`.

The test uses synthetic framed I/O and a smaller capacity, not normal network
entry, concurrent connection floods or a full 1,024-peer workload. It does not
bound backend connections, OS buffers, pending handshakes or all queue memory.
The behavior under client auto-reconnect, disconnected monitor loss, other
socket types and resource exhaustion needs review; service changes may reject
legitimate load and must be documented and exercised before integration.
Earlier session, partial-write and lock-order issues and live, remote, crash
and representative acceptance remain open. P-06 and T-070/T-071 remain OPEN.
