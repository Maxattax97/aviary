# Session replacement and notification reconciliation (P-06)

Status: investigation and candidate design; no transport or protocol change is
implemented here. The service remains a trusted-network service, and routing
identities do not authenticate participants.

## Observed boundary

`tests/fair_queue_repro` deterministically shows that inserting a replacement
under a key while the prior stream is being polled can either restore the old
stream over the replacement or emit an old-stream disconnect callback. The
reproducer operates in memory; a live ROUTER failure has not been demonstrated.
The generic backend also keys peer queues, writer failure handling, cached sends,
fair-queue callbacks and disconnect notifications by routing identity alone.
A stale callback can therefore be indistinguishable from a current session's
callback in source. The monitor channel uses best-effort `try_send`, so service
bookkeeping cannot assume it observes every disconnect. Total connection and
memory bounds remain separate open obligations.

## Invariants for a candidate fix

1. Give each accepted transport connection a unique, non-reused session token
   independent of its externally supplied routing identity. Define the duplicate
   live-identity policy explicitly; do not silently deliver one connection's
   response to another.
2. Atomically associate the active peer and receive stream with that token.
   An old in-flight poll, EOF, read error, writer failure or cached-send failure
   must not overwrite, remove or send to the replacement. A stale callback must
   not remove the new stream, send queue, cache entry or reconnect notifier.
3. Carry enough session information to fence service subscriber and used-peer
   bookkeeping. A missed, delayed or reordered monitor event must not make a
   replacement look like the old receive-only subscription, nor remove its new
   subscription. Reconciliation after subscription must read durable state;
   notifications never constitute acceptance.
4. Bound per-peer queues and subscriber bookkeeping, reclaim disconnected
   sessions, and specify what happens at limits. Session tokens and stale-waker
   entries must not create an unbounded retained history. Preserve the existing
   coalescing invariant that a full dedicated subscriber queue contains hints,
   not ordinary replies.
5. Preserve request correlation, stable submission identities, durable-before-
   acknowledgment behavior and existing application protocol compatibility.
   Reject or explicitly report unknown outcomes rather than attributing an old
   response to a new session.

These invariants require coordinating the queue, backend, monitor events and
service bookkeeping. A local change that merely avoids overwriting an in-flight
`Pending` stream would leave stale EOF and writer callbacks unresolved.

## Verification before accepting a fix

- Make the offline reproducer pass for old `Pending` and EOF cases; add old
  `Ready(Some)` and read-error cases, plus remove/reinsert and stale waker cases.
- Force an old writer or cached send to fail after replacement; verify the new
  peer and its queue remain usable and no stale disconnect is attributed to it.
- Exercise both orderings of concurrent connections using the same explicit
  routing identity and the documented duplicate-identity policy. Test delayed,
  dropped and reordered monitor events against the service's subscription state.
- Through the normal CLI and terminal, reconnect with an explicit reusable
  identity, submit while disconnected, reconcile durable state and observe
  later hints. Repeat dedicated-connection enforcement, bounded slow-subscriber
  behavior, capacity reclamation and unaffected peer responsiveness.
- Record local process, real remote-network and OS-crash results separately;
  no in-memory queue test establishes those environments or representative
  agent/operator acceptance.

The vendored package's standalone test command currently lacks the necessary
workspace/dev-dependency setup, and this unattended environment blocks the live
socket workflow. Prepare and run the above checks in an authorized environment
before accepting transport changes or closing P-06.
