# Candidate V3 security boundary

**Review proposal; not implemented or approved.** This is a candidate for
SYS-034, SYS-035 and SYS-037 (L-13–L-15). The existing Aviary service remains
an unauthenticated trusted-network service. Participant labels route traffic;
they are not credentials. Do not expose its listener as a multi-user service.
The [threat model](network-auth-threat-model.md) and its exclusions still apply.

## Deployment and identity boundary

A deployment has one authenticated gateway and a separate Aviary service and
SQLite store for each user workspace. A workspace is the tenant boundary, not a
caller-provided channel or participant label. A person can own more than one
workspace. Each workspace has an operator principal and separately provisioned
agent principals. The gateway maps a verified credential to one immutable
`(workspace_id, principal_id)` assignment in administrator-controlled state;
the client never selects either by sending a routing label. A principal's
allowed participant labels and roles are explicit workspace policy. A principal
may have multiple labels only when the operator has expressly assigned them.

Candidate transport is mutually authenticated TLS 1.3 with independently
validated server identity and client certificates. Use a maintained implementation,
not custom cryptography; require a full authenticated handshake before any
application request or subscription. Disable early data for the application:
TLS 1.3 early data has replay considerations ([RFC 8446](https://www.rfc-editor.org/rfc/rfc8446)).
The same boundary must cover the ordinary request/reply connection and the
separate change-subscription connection. Connections cannot fall back to an
unauthenticated endpoint on failure. TLS certificates authenticate credentials;
the mapping, roles and authorization checks below remain application duties.

The gateway-to-service bridge must bind the gateway-derived principal and
workspace to each backend connection and be inaccessible to other processes.
A possible Linux implementation uses a protected per-workspace Unix socket and
verified gateway peer credentials, with a private framed protocol that binds a
principal at connection establishment. The backend must not trust a principal
field from a public client. The present service and vendored transport do not
provide this bridge: Aviary currently builds the vendored ZeroMQ TCP transport,
and the existing ROUTER identity is a routing handle, not an authenticated
principal. A prototype must demonstrate connection binding, backpressure,
reconnect and error propagation before choosing this bridge over a native
secure transport. No deployment may rely on a private socket until its creation,
permissions, ownership, process identity and replacement behavior are verified.

Single-user legacy operation may continue only as an explicitly separate trusted
local mode. Secure multi-user mode must fail startup if a legacy listener or a
backend endpoint is reachable outside the intended gateway boundary. An
operator must not be silently downgraded to legacy mode. A compromised gateway,
service host, privileged local administrator or stolen server credential is
outside this boundary and requires separate recovery; a compromised participant
credential grants the mapped principal's rights until revocation.

## Authorization contract

All operations are denied until explicitly classified and checked. An
operation's participant, sender, owner, channel, project, work key, recipient,
identity or direct numeric ID is input, never evidence of authority. Policy
must be evaluated on the authenticated principal and the object in the same
workspace. A missing policy, unrecognized operation, malformed target or failed
lookup denies without mutating data. A denial and a nonexistent inaccessible ID
must have the same externally observable result; no result, count, cursor,
error detail or timing guarantee may be advertised as a complete side-channel
defense without specific evidence.

Candidate rules, subject to review:

| Action | Required authority |
| --- | --- |
| Submit or report as a participant | Principal is assigned that exact participant label; group or channel membership is checked separately. |
| Create a decision | Assigned requester label; operator retains workspace-level decision review and explicit answer authority. |
| Read, mark or reply to a message | Assigned sender or an intended recipient, subject to the selected sender-read policy; recipient state transitions require the exact assigned recipient. |
| Send to a group | Assigned sender and permission for that channel. Retain the recipient snapshot at acceptance; subsequent membership changes must not grant access to older messages unless explicitly shared. |
| Search, history, timeline, receipts and linked records | Authorize each returned record and nested reference individually. Filter before counts, pagination and cursors; an authorized root or shared activity label does not authorize every linked record. |
| Shared work and claims | Workspace operator or an explicitly eligible participant. Claim/release/resolve requires the assigned participant and existing generation fence; recovery remains an operator action. |
| Project, status and capability reports | Submission as an assigned label; visibility and workspace operator administration follow workspace policy. Declared capability and listener observations are not authorization. |
| Policy, project management, importance, standing approvals and operator review | Workspace operator role, scoped to that workspace. A standing approval is not a substitute for service authorization. |
| Subscriptions | Authenticated connection with scoped subscription rights. Do not send a hint for a change the subscriber cannot observe; re-check rights at reconciliation and on policy changes. |

The exact allowed audience of operator-authored messages, sender history,
channel administration, shared-work participation and agent access to project
metadata needs an explicit policy decision. In particular, the existing `all`
channel is a routing group, not a grant to read unrelated direct messages.
The design must enumerate every current `Operation` variant, its principal
binding, tenant predicate, read/write authority and response redaction before
secure mode can be enabled. A new variant must fail the policy-coverage check
until classified. Do not wrap only the inbox: direct IDs, global search,
counts, pagination, service metadata, history joins, retries, work reports and
subscriptions can all reveal or alter records.

## Durability, migration and recovery

Per-workspace stores prevent numeric IDs and existing globally unique
`submission_keys.identity` values from colliding across users. Within a
workspace, the secure design must scope new retry identities to the originating
principal or otherwise avoid revealing another principal's identity through a
conflict. Retry lookup and authorization must occur in the same transaction as
the corresponding write. Identical authorized retries return the original
receipt; a timeout, lost connection or uncertain gateway result remains unknown.
A denial must not reserve a submission identity, produce a recipient snapshot,
change a record or emit a notification. Revocation must stop new requests and
subscriptions; choose and test a bounded policy for already established
connections and for writes already committed before revocation.

Legacy data has no authenticated owner per record. Migration therefore requires
an explicit operator-selected workspace assignment, a consistent offline backup
including WAL, and an auditable mapping of legacy participant labels to
principals. Never infer a principal from historical labels or silently share
legacy records. Refuse ambiguous mappings; do not delete or rewrite the source
store until the operator has verified the migrated copy. Preserve historical
IDs, payloads, answers and retry behavior within that workspace, including
idempotent retries from authorized mapped senders. Design rollback and prevent
older binaries from opening a database once its authorization schema requires
newer enforcement.

## Implementation and acceptance gates

1. Prototype an authenticated, channel-bound connection for both request and
   subscription traffic; exercise wrong server identity, absent/invalid client
   credentials, no legacy fallback, connection limits and reconnect. Select the
   transport and gateway only after an independent security review.
2. Define and test the workspace/principal schema, credential enrollment,
   rotation, expiration, revocation and private bridge. Decide how existing
   connections and pending writes behave during revocation.
3. Produce an exhaustive operation-to-policy inventory and enforce it at one
   mandatory boundary, with object-level predicates inside storage transactions.
   Include direct IDs, history and response redaction, cursor and count behavior,
   subscriptions and authorized stable retries. Test denial leaves no durable
   effects and no identity reservation.
4. Implement explicit legacy-store migration and rollback using disposable
   copies. Test preserved records and authorized retries, version rejection and
   incomplete migration recovery.
5. Run adversarial two-workspace and multi-principal scenarios across separate
   hosts for T-034, T-035 and T-037, including unrelated participants, group
   changes, direct IDs, search/history, concurrent writes, revoked subscriptions,
   replay attempts and lost acknowledgments. Record versions and topology; seek
   independent security review and representative operator acceptance.

No item above is evidence that these requirements are met. The principal model,
channel policy, gateway trust boundary, transport library, credential lifecycle,
legacy compatibility and migration procedure require review before deployment.

## Isolated TLS identity experiment

`examples/tls_identity_probe.py` is a socket-free feasibility experiment, not a
service, gateway or security boundary. It uses Python's standard `ssl` memory
BIO interface to run a TLS 1.3 handshake and map the verified client
certificate fingerprint to an in-memory workspace/participant assignment. A
small in-memory policy illustration rejects caller-selected identity fields,
checks sender assignment, and looks up a record by workspace and intended
participant. Nothing in this example is connected to Aviary operations or its
SQLite store. Fingerprint lifecycle, authorization policy, session resumption,
subscriber isolation, trusted bridge binding, process isolation, concurrency,
backpressure and network transport remain design and review work. Python's
[`SSLContext.wrap_bio`](https://docs.python.org/3/library/ssl.html#ssl.SSLContext.wrap_bio)
is used for the experiment; a deployment must choose and review its actual
transport implementation.
