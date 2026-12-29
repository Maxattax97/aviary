# System architecture

**Status:** The stakeholder approved the architecture direction and the allocations below. Interface details and operational parameters still need design and verification. The [requirements](requirements.md) define obligations, [decisions](decisions.md) records choices and open questions, and [verification](verification.md) defines the planned evidence. If this description and a requirement conflict, resolve the discrepancy rather than treating this document as a change to the requirement.

## Purpose and scope

Aviary provides durable messaging and a human attention interface for agents working across processes and, on a trusted local network, machines. Agents manage their own execution; the service manages communications; the operator makes decisions. The system is independent of any model or orchestration framework. A CLI and portable skill are the intended agent integration; MCP and a particular agent hierarchy are not required.

V1 is a single-user deployment centered on one service. It includes operator decisions and instructions, targeted agent messages and request/reply through channels, recoverable history and project status reporting with decision association. Projects are service records independent of agent and workspace lifecycle; agent lifecycle control, public deployment, application authentication and multi-user isolation remain outside V1. The first-slice prototype implements only a narrow decision path; see [prototype status](#first-slice-and-evidence).

## Context and boundaries

```mermaid
flowchart LR
    H[Human operator] --> T[Terminal interface]
    A[Agent or integration] --> C[CLI and portable skill]
    B[Agent on another trusted machine] --> D[CLI and portable skill]
    T -->|ZeroMQ request and reply| S[Central communication service]
    C -->|ZeroMQ request and reply| S
    D -->|ZeroMQ over trusted TCP network| S
    S --> P[(Durable local state)]
```

The diagram shows logical responsibilities, not a commitment to separate executables for every box. The service is the shared point for routing, state and recovery. The terminal interface is an independent client: closing it must not stop the service or agents. The CLI provides a documented machine-readable boundary for agents and scripts. The portable skill describes how to use that boundary; it is not an orchestrator. Local state is owned by the service, and clients use the service interface rather than treating the storage format as their contract.

One central service simplifies shared history, correlation and deduplication but is an availability and trust dependency. Agents cannot submit to it while it is unreachable. No service replication or multi-site availability is promised. The service handles SIGINT and SIGTERM by stopping its receive loop after the current operation; queued replies may be lost and remain unknown outcomes. Supervision, the supported POSIX platforms and distribution method remain open.

## Responsibilities and interfaces

| Element | Intended responsibility | Key interfaces and constraints |
|---|---|---|
| Communication service | Accept communications, route addressed traffic, maintain request and response state, apply retry and single-decision rules, and expose retrieval and history. | A documented client interface; the service owns persistence and acknowledges acceptance only after the durability boundary. |
| Durable state | Retain accepted messages, decisions, relationships and retry identities through the agreed crash/restart boundary. | V1 default is indefinite retention without automatic deletion; retry identities last as long as their associated records. Storage loss and backup recovery are outside the agreed guarantee. |
| Terminal interface | Consolidate actionable requests; show explanations, context, priority and completion notices; support decisions, deferral and outgoing instructions. | Keyboard operated; recommended answers are first and preselected, but confirmation is explicit. Interface closure does not stop the service. |
| Agent CLI and skill | Provide a portable, documented way to submit, retrieve and wait for communications using structured results. | Caller retains the identifiers needed for retry and later retrieval. No mandatory MCP, runtime or model. |
| Agent and operator | Supply request content, context and routing labels; agents act on responses, and the operator controls importance and makes decisions. | Agent suggestions do not make decisions for the operator. Names are routing labels, not authenticated identities. |

The selected communication transport is ZeroMQ over TCP. The precise application schema, versioning, message limits, delivery acknowledgments, client compatibility and service lifecycle require further design. The current prototype protocol is described in the [README](../README.md); it is not a stable V1 contract.

## ZeroMQ communication design

The target architecture uses ZeroMQ between each CLI or terminal client and the central service. Use a service-side ROUTER socket and client-side DEALER sockets for request/reply, allowing multiple clients and multiple outstanding operations without coupling service processing to strict alternating request/reply. This socket arrangement is the initial design to validate during implementation; the current implementation and limits are documented below; full compatibility remains under verification. A client request carries an application correlation identifier; the service replies to the originating connection with that identifier and an explicit success or error. A ZeroMQ routing identity is transient transport metadata, not an authenticated participant or a durable submission identity.

The operator has proposed asynchronous change notifications without periodic polling for both the operator UI and agents. Evaluate whether ZeroMQ can provide bounded subscriptions and reconnection while keeping notification delivery separate from durable acceptance. A client must reconcile missed notifications from durable state after reconnect; notifications are hints, not records. The service now accepts bounded change subscriptions on the request/reply transport. Clients reconcile durable state on connection and after change hints; hints can coalesce, and reconnecting clients reread state. Candidate alternatives, event cursor/retention semantics, coalescing, queue bounds and backpressure belong in transport evaluation, not assumed requirements on ZeroMQ.

Use the operator-selected interface as the ZeroMQ TCP bind endpoint, with IPv4 loopback as the default. Clients connect to that endpoint; they do not need a separate ZeroMQ broker. Continue to expose a documented CLI with machine-readable output so integrations need not speak ZeroMQ directly. Version the application protocol independently of the transport; define framing, size limits, timeouts and compatibility before declaring it stable. Switching transports breaks direct compatibility with the existing raw-TCP prototype; coordinated client and service updates are required. The persisted database and the CLI's documented operations should remain compatible unless a migration is explicitly specified and tested.

ZeroMQ provides asynchronous messaging, routing and reconnection mechanisms, not Aviary's durable acceptance or delivery guarantees. The service must persist before returning an application-level acceptance response. A successful ZeroMQ send or queue insertion is not proof of service acceptance. On a timeout or disconnect, a caller must treat the outcome as unknown and retry submissions using the same stable identity; the service returns the original identity for identical content and rejects conflicts. Queue limits, backpressure, unavailable peers and shutdown behavior require explicit bounded policies and tests; a transport reconnect alone does not establish delivery. Keep database-backed retrieval as the recovery path. If notifications are introduced, use them only as hints and reconcile from durable state: subscribers can miss messages or disconnect. See the [ZeroMQ socket API](https://zeromq.org/socket-api/) and [reliability guide](https://zguide.zeromq.org/docs/chapter4/).

## Communication and state

The planned operator interface presents an overview of decisions, messages and completions, searchable retained communications, selected-item previews and clear view and selection context. It distinguishes action outcomes and preserves drafts and reading position through temporary navigation and polling interruptions. These are target behaviors, not claims about the current prototype. Search scope, overview aggregation and pagination, responsive layout, reconciliation and action-specific confirmation remain to be designed. A preview can use a different layout on narrow panes.

The terminal uses scheme-controlled basic ANSI palette colors with non-color selection and focus cues. Basic-color and monochrome workflows have local PTY and tmux evidence; minimum exercised size and platform limitations are recorded in the [terminal verification matrix](terminal-support.md). Broader terminal, color and accessibility acceptance remains open.

The planned terminal offers keyboard-accessible on-demand help, with concise contextual hints allowed in normal views; exact trigger and presentation remain to be designed.

The operator composer defaults to group `all` and generates a stable submission identity for each draft. The service ensures `all` includes `operator` before serving requests. The CLI and portable skill let agents explicitly enroll their own label at startup before draining or waiting on their inbox. The service persists membership independently of connections. Group sends exclude the sender and store the eligible recipients in the same transaction as acceptance.

The V1 domain distinguishes participants, channels, addressed communications, decision requests, responses and activity references. A channel supports one or more senders and recipients; messages can target an individual or group. An activity reference relates exchanges without establishing a managed project hierarchy. A request has a correlated response; the V1 agent-to-agent scope is a targeted request and one response. Membership administration, recipient selection, group response races and the timing of membership evaluation remain open. Routing a message only to matching labels is functional delivery behavior, not authorization against a process that can access the service.

A decision starts pending. A recommendation is presentation guidance: it becomes an answer only after explicit operator confirmation. A pending request may be deferred and later retrieved; deferral is not a response. On acceptance of an answer, the service records one decision and makes its structured representation retrievable by the requester. A second decision must be rejected, including under concurrent attempts. The exact response retry and concurrency contract needs design and verification; no cancellation or rollback of an action already taken is implied.

The operator queue is a view of actionable work, ordered by importance with operator override. The initial decision queue uses importance 0–5, default 0, operator overrides, submission-order ties and a separate durable deferred view; senders explicitly distinguish decisions, completion notices and ordinary messages; the quality of that classification remains to be validated with operators. The queue is not the authoritative durable store. Completion notices carry the work and result supplied by the agent. History associates related messages, decisions and outcomes; ordering and the detailed relationship model remain open.

The V2 resurfacing prototype provides a separate bounded view of eligible pending decisions without duplicating or reordering them. Exact-content due members share an entry targeting the oldest due member, while acknowledgment and answers remain individual. A service-side disabled-by-default policy and durable anchors determine eligibility. The terminal reads policy and due records together, schedules a refresh at the next reported boundary, and reconciles on change hints and reconnect. Acknowledgment is a retry-identified service action; it moves the anchor but does not answer the request. Pages are independent snapshots and clock changes can affect timing. See the [resurfacing design](resurfacing-design.md) for the policy and its open verification.

The decision-correction prototype stores an additive, retry-identified correction linked to an already answered decision and its requester label. Recipient cursor reads and an optional change-hint waiter recover retained records independently of the original answer waiter. A retry-identified recipient acknowledgment records a client claim; neither it nor the original answer establishes whether any external action happened or was reversed. Existing answer retrieval remains unchanged. The terminal correction workflow and broader acceptance remain open.

An additive grouped-decision read consolidates pending requests with exactly matching decision content into a single attention entry, ordered using its highest-priority member and existing queue position. A separate paged read exposes original requesters and their individual answers. The terminal uses these reads for its decision queue and group inspector; existing individual operations and records remain authoritative, and grouping does not answer other members. The grouped queries scan retained decision content, so their large-store cost is unverified. Upgrade the service before the terminal when adopting this interface.

## Principal flows

1. **Submit and decide.** An agent supplies a stable submission identity, question, work context and any suggested answers or recommendation. The service validates and durably records an accepted request before acknowledging it. The terminal retrieves pending work, presents the recommendation first when present, and sends an answer only upon explicit confirmation. The service records one decision; the requester waits for or retrieves the correlated structured answer. Custom answers and requests with no suggestions are V1 requirements, not first-slice capabilities.
2. **Retry and recover.** If the acknowledgement is lost, the caller may retry with the same deployment-scoped submission identity and content. The service returns the existing request identity for an identical retry and rejects different content under the same identity. Following an acknowledged commit, a service or OS crash and restart with intact storage must preserve the accepted record under the agreed storage assumptions. A requester retaining its request identifier can retrieve a response after its own restart. Recovery from a lost storage device is not included.
3. **Route and reconnect.** A sender addresses a communication through a channel to an agent or group. The service records an accepted communication and makes it retrievable according to the eventual routing and delivery policy. An agent that disconnects can retrieve relevant communications accepted for it during the interruption after reconnecting. This does not mean an unreachable service accepted a submission, and the acknowledgment and membership semantics still need definition.
4. **Operate independently.** The local terminal entry point starts the service when absent or reuses a service reporting the same protocol and canonical database path. The service continues when the interface closes. Concurrent starts compete for the loopback listener before opening the database; an explicit positional endpoint never starts a local service. The service also takes an exclusive advisory lock on the database file to reject another Aviary service using the same inode. The lock does not coordinate non-Aviary writers. The identity check is operational, not authentication; see the startup decision and verification for constraints.

## Deployment, trust and failure boundaries

By default the listener binds to localhost. An operator can explicitly select a network interface for agents on a trusted local cluster. V1 has no application authentication or authorization: **any process able to reach the listener is trusted**, including local processes. It can impersonate routing labels or access work through the available interface. The intended V1 ZeroMQ deployment does not add application authentication or transport encryption; the current first-slice protocol is likewise unencrypted. Do not expose this listener to an untrusted network. Future authentication, per-communication authorization and multi-user isolation require a separate security design and threat model; they are not properties of channel membership.

Accepted means positively acknowledged after the durable commit. The approved failure boundary covers service or OS crash and restart with the storage device intact, subject to a functioning storage stack; loss of the device and backup recovery are excluded. Network interruption can prevent submission or response retrieval until connectivity returns. A client must retain its retry identity or request identifier as appropriate; the system cannot recover an identifier that a caller has lost. Capacity limits, filesystem assumptions, timeouts and operational alerting need further decisions. Verification must distinguish process termination from an OS crash, power loss or device failure.

## First slice and evidence

The current Rust prototype uses ZeroMQ ROUTER/DEALER over TCP through a locally patched zmq.rs, Tokio, and SQLx with SQLite WAL and `synchronous=FULL`. It uses typed protocol operations, typed errors and tracing for service logs. It binds `127.0.0.1:7432` by default and supports an explicit bind address. A single service executable handles submit, list, answer and get; separate CLI and terminal invocations connect to it. The terminal subscribes to change hints and shows one importance-ordered decision queue, including deferred pending requests, with explanation and supporting context. It supports keyboard and basic mouse navigation and requires explicit answer confirmation. A requester can wait for an answer or a retained deferral event using change hints. The prototype accepts any number of suggestions and an optional recommendation and supports initial immutable channels and recipient-snapshot message inboxes. Direct agent request/reply, later response retrieval, operator instruction composition and a non-destructive operator inbox view are implemented locally. Its 1 MiB request and version-2 3 MiB response frame limits are prototype choices, not approved V1 limits or latency guarantees.

The local integration test exercises acknowledged submission, service process kill/restart, identical and conflicting retries, one answer followed by rejection of a second, concurrent identical submissions and competing answers, and retrieval after restart. This is partial evidence, not full acceptance of the corresponding requirements. The initial ZeroMQ transport has local process-kill and concurrency coverage; transport failure tests, an interactive terminal check, two-machine test, full concurrent-answer acceptance, OS-crash evidence and representative operator validation remain outstanding. See [tickets](tickets.md) and [verification](verification.md) for the work and test plan.

## Architecture-to-verification map

The following map identifies principal architectural responsibilities and planned verification; it does not replace the full [traceability matrix](traceability.md) or imply that a test has passed.

| Concern | Principal requirements and planned tests | Backlog |
|---|---|---|
| Attention, explanation, context and priority | SYS-001–005, SYS-017–021, SYS-038; T-001–005, T-017–021, T-038 | V1-01–04, V1-11–13 |
| Decision presentation and structured response | SYS-006–011, SYS-036; T-006–011, T-036 | V1-05–06, V1-16 |
| Channels, targeted messages and correlated responses | SYS-012–016, SYS-040, SYS-045, SYS-084; T-012–016, T-040, T-045, T-093 | V1-07–10, P-09 |
| Agent integration, terminal operation and lifecycle | SYS-022–024, SYS-028–029, SYS-039, SYS-046–057, SYS-072–084; T-022–024, T-028–029, T-039, T-046–057, T-072–074, T-083–093 | V1-12, V1-14, V1-18, V1-22, V1-24–31, P-08, P-09 |
| Terminal mouse-wheel navigation | SYS-019–020, SYS-022, SYS-064–065, SYS-085; T-094 | V1-12, V1-26, V1-32 |
| Durability, history, identity and recovery | SYS-025–027, SYS-033, SYS-041–042; T-025–027, T-033, T-041–042 | V1-15, V1-17, V1-21 |
| Distribution, context and listener boundaries | SYS-030–032, SYS-043–044; T-030–032, T-043–044 | V1-19–20, SL-05 |
| Future authentication, authorization and user isolation | SYS-034–035, SYS-037; T-034–035, T-037 | L-13–15; future security design |

## Decisions needed before completing V1

The authoritative open-question list is in [decisions](decisions.md). In particular, the channel and delivery model, attention and deferral policy, response races and retry semantics, ZeroMQ implementation and integration details, operational limits, protocol compatibility, lifecycle, and platform/terminal support matrix need decisions and verification before the relevant tickets can be completed. Review changes against the requirements, update the decisions and this architecture together, and retain explicit evidence and limitations in the verification records.

## Shared-work proposal and queue-order architecture (2026-11-10)

This section records the original proposal. The current baseline extension below distinguishes implemented behavior from the next design work.

The stakeholder's proposed `all` work queue cannot be modeled as the current group-message recipient snapshot: it must accept work with no listening agent and expose outstanding instructions for later take-up. Design a distinct durable active-work lifecycle, with an explicit transition for resolution, before selecting storage and wire shapes. Preserve acknowledged submission identity and safe retry across unknown responses; distinguish disappearance from the active queue from any future history or metadata deletion policy. Agent claim ownership, arbitration, failure/release, redelivery, completion and separate retention are unresolved and must be specified before implementation. A compatible transition must preserve existing channel records and direct/group message semantics, coordinate service, CLI, terminal and portable skill, and never silently reinterpret or destroy old `all` messages. As today, labels provide routing rather than authentication, and loopback remains the default.

The proposed decision ordering is effective importance followed by FIFO age within each importance, with an explicit same-importance manual swap overriding age order. Persist ordering independently of immutable submitted payload and stable identity. Bounded list responses expose item identity and enough position or version context for a caller to request a swap. The service must validate both items' pending state, effective importance and expected ordering, and apply the swap atomically or reject it. Define whether deferral resets age, how new arrivals interact with manual overrides, precise versioning, priority-override interaction and cross-page consistency; offset pages are not a transaction-spanning snapshot. Existing records and deferred decisions need a nondestructive migration. This paragraph records the earlier proposal; current queue ordering, deferral and swap behavior is described in the later decision record.

A future terminal can render a vertically navigable list and detail regions, fetch bounded chunks invisibly as needed, and scroll text by visible lines. It must surface loading, fetch errors and partial data without treating cached pages as a complete snapshot; remain operable in reviewed narrow panes; preserve focus, selection and draft as specified; and distinguish unconfirmed outcomes from acceptance. Colors should follow the chosen terminal-aware scheme with non-color cues. These are candidates for review and prototyping, not current runtime claims.

## Accumulated terminal and decision feedback (2026-11-18; proposals)

The proposed mouse-wheel interaction (US-092 / SYS-085) is implemented in the terminal presentation layer: crossterm events move focused list selection by three rows or content by three visible lines, while the paginated decision-detail view moves one page per event. Help content, search results and overview views also respond to wheel input within their content regions. Search and overview selection stays on the current page; overview detail and status areas scroll without activating records. Events outside the focused pane's content area and at boundaries have no effect. Terminal mouse reporting remains a configuration-specific capability; see T-094 and the recorded PTY/tmux evidence. This implementation increment does not approve the proposed V1 baseline.

New operator feedback proposes a terminal presentation layer that preserves line breaks, wraps content to pane width, exposes labeled decision properties and a human-readable received age, and uses one visible block cursor at the insertion point with familiar line-editing controls, without a redundant caret. These are interface obligations to evaluate; they do not select a Markdown renderer, a universal line-length limit, a specific color/table layout, or behavior for every terminal emulator. User-supplied text must remain data and must not change terminal styles. The report that a line beginning with `>` appeared green is an unverified defect report with no established cause.

The decision wire model should distinguish general context from an optional recommendation and its rationale. The service and terminal accept and display context when no recommendation exists (SYS-083). Any change must be coordinated across service, CLI, terminal, portable skill, and schema/version compatibility. The portable skill may guide useful priority assignments and answer choices, but priority mapping, Eisenhower categories, external ticket mappings, and dependency/blocking rules remain product decisions. Timestamps should describe received time and age without silently substituting priority for age.

The operator has also proposed representing “please run this command” as a decision with confirmation options, dismissal, or direct command execution. No command-execution component or authority boundary is selected. The architecture continues to treat agent-supplied text as data and operator confirmation as an answer; executing arbitrary agent-supplied commands would require a separate explicit security and execution design. Completion-notice dismissal remains distinct from answering a decision.

Reducing commit-to-awareness time is an open latency objective. Existing change hints and durable reconciliation provide an architectural mechanism, not a measured bound. A monitoring shell is only one suggested approach and is not selected; measure a target first, then choose monitoring or event behavior that satisfies it. Firstmate's read-only wake-drain issue is outside the Aviary service boundary: handoff 19 is an observed integration symptom with diagnostic hypotheses, and handoff 20 requires coordinated Firstmate outbox validation in addition to any Aviary protocol change.

## Architecture allocation for the consolidated stories

These allocations describe target responsibilities. Wire operation names, data layout and compatibility details remain design decisions. The [CLI reference](cli.md) describes the implemented interface.

| Area | Component responsibilities and interface boundary | Requirements |
|---|---|---|
| Named delivery and resume | The TUI selects and shows the destination. The service records the accepted recipient set with the message. The CLI waits on applicable arrivals and reconciles from durable recipient state on start and reconnect. Use existing change hints to trigger reads. A process-local notification revision cannot serve as a durable resume position. | SYS-086–089 |
| Recipient state and follow-ups | The service owns per-recipient handled state and original-item links. The TUI shows the effective recipient and reports an unavailable route. Delivery, reading and handling remain distinct states. | SYS-090–092 |
| Shared-work policy | The service owns item state, durable claims and recovery transitions. Fence mutations using the applicable claim, including after explicit recovery. The single-claim implementation is the compatibility case. Keep ordinary `all` messages and their recipient snapshots independent of work claims. | SYS-061–063, SYS-093–096, SYS-135 |
| In-flight awareness | Agents and orchestrators submit status reports through a portable interface. The service retains the relevant work and report references. The TUI presents ownership, state, age and freshness without inferring state from connectivity. | SYS-097–103 |
| Installation and skill | Local startup resolves the default store and logs independently of the caller's directory. Preserve explicit database paths and provide a safe transition for existing stores. Package matching skill content with the CLI. | SYS-104–106 |

For each slice, update the service contract, CLI reference and portable skill alongside any wire or storage change. Record version compatibility, errors, data migration, restart behavior and limits before freezing the interface. Loopback stays the default, and V1 participant labels remain routing labels.

## Operator feedback allocation

The terminal owns property alignment, accessible emphasis, human-readable time and duration presentation, recommendation distinction and list wrapping; stored timestamps and submitted text retain their existing meaning. The service owns durable notice ordering and stale-safe changes; the CLI and portable skill expose the agent workflow, with compatible paging and existing records preserved. Build identity must describe each running binary through a coordinated client/service interface. Local daemon replacement remains a feasibility investigation: process ownership, compatibility and recovery boundaries are not yet designed, and remote services are not candidates for automatic replacement.

The notice queue stores durable positions and per-notice ordering revisions.
The service orders numeric priorities descending, then unspecified, and orders
ties by position; a version-checked, idempotent swap changes only two open
notices in the same priority group. A schema migration initializes positions
from existing IDs. Separate page reads can observe different snapshots; history
retains its existing record-ID order. A change hint prompts terminals to reread
the durable notice page rather than treating the hint as state.

### Operator workflow allocations

The service owns project fields, report timestamps, decision associations and
retained history. Project reads used by the terminal need enough ordering
information to preserve descending priority across bounded pages. The terminal
owns the project, agent and history presentation, queue focus and shortcut
behavior. A linked decision displays the current project brief from service
state, with an explicit fallback when that context cannot be read. Background
reconciliation owns refreshing healthy views and recovering failed reads.
Replies reuse the existing source-linked follow-up operation and retry
identity. The build and packaging paths supply provenance for each binary,
and the client displays its own identity and the identity reported by the
running service. The portable skill documents how agents use existing project
and report operations. See SYS-145–155.

### Alternative operator client reference

`examples/operator_client.py` independently speaks the documented version-2 DEALER envelope using Python and system libzmq. It reads a bounded decision queue page, locates a pending decision with its context, and explicitly submits a suggested or custom answer. It exercises the operator boundary without depending on the Rust CLI, while retaining the same trusted-network and provisional compatibility constraints. Queue traversal is not an atomic snapshot; an uncertain answer must be checked rather than blindly retried. A small Tk graphical reference uses the same independent client to page through decisions, inspect context and explicitly answer. It refreshes manually and does not implement all terminal workflows or establish a long-term versioning policy.

### Cross-session activity timeline

New decisions, messages and notices acquire a service receipt time and durable sequence in their insertion transaction. The activity timeline groups records sharing a supplied activity string and includes directly linked follow-ups, replies and the root peer exchange. It orders known receipt times with sequence as a stable tie-breaker; it does not recursively traverse every link from each related record. Existing records migrated from earlier schemas have unknown timeline order; the service does not reconstruct a chronology from unrelated record IDs. Answer, explicit supersession and notice dismissal transitions after schema 22 also receive a timestamp and sequence in their transaction. Correction creation and acknowledgment after schema 23 also receive transactionally recorded events. Schema 24 records later recipient read and handled transitions in the same transactions. Earlier outcomes, corrections and recipient states retain their existing records without fabricated event times. The compatibility view omits transition events unless requested, and expanded clients verify service support. Pages are bounded but independent, and clock changes can affect timestamp order.

An explicit tmux origin reference may be carried as the whole message or decision context or as a single `aviary-workspace=` context line alongside other context. The operator terminal resolves it only against the current server and session and a unique client viewing Aviary, checking server start and pane process before an explicit switch. Participant-supplied references are not authenticated; tmux remains a local integration.

The optional local transcription adapter owns recording and external service communication. The terminal invokes the configured executable directly, inserts successful UTF-8 output into the active draft for review, and preserves the draft on failure; it does not send the draft automatically.

Participant-labeled inbox subscriptions may provide transient listener-connection evidence. The service tracks that evidence with the existing bounded subscription connections and clears it on detected disconnect; message acceptance and recipient state remain separate durable records. Labels are unauthenticated and a connection can appear live during a partition.

Opt-in listener observations are matched against each accepted message’s retained recipient snapshot, including group messages and linked replies. The count is distinct recipient labels with observed connections; no observation is not proof of absence. Observation lookup failure does not reverse or obscure an accepted submission.

Structured delegation requests and responses and atomic message-handling replies also support opt-in listener evidence. For handling, evidence is matched to the new reply’s retained audience, not the original message’s audience; handling without a reply has no listener observation.

Source activity can open a bounded, exact-label record list across retained decisions, messages and notices. It uses kind-and-ID cursor paging, not chronological ordering; selecting a result opens the existing history view. The service echoes the requested source so the terminal can reject an incompatible or mismatched response.

The primary objective is an explicit project selection. Related decisions are those explicitly associated with that project; their inherited importance receives one point, capped at five, while per-decision overrides remain authoritative. The selection and its revision are durable, and priority-based queue operations use the same weighted importance.

The per-user function-key configuration also covers filtering, retained-record search and resurfacing in the applicable queue views. Text editors and contextual inbox reply keep their own keys.

The explicit local outbox can retain linked operator and peer follow-ups, superseding messages and decision corrections across service unavailability. It validates their receipts to the extent their operations expose correlation and leaves unknown outcomes for unchanged retry.

Standing approvals are explicit, durable records for an exact participant label and action-class label, with mandatory report-back text and revocation. The service records and looks up policy; it does not execute actions or authenticate labels. A caller must classify the action, check the current record, enforce applicable permissions and perform the report-back. A lookup is a point-in-time result and revocation does not cancel already-started work.

The terminal overview exposes paged standing-approval inspection and explicit revocation confirmation. It retains an uncertain revocation identity for unchanged retry within the running terminal session; a restarted terminal must reconcile against stored state. A separate grant form collects an exact scope and report-back, requires a full escaped review before confirmation, and locks an uncertain submission for unchanged retry or explicit discard.

A clarification request is a reply-expecting operator message linked to a pending decision; it does not edit the submitted decision. The service serializes it with answers: an answer that commits first prevents a new request, while an accepted request and any later reply remain in history even if the decision is subsequently answered.

Decision deferrals committed after the schema-27 upgrade are recorded in the durable activity timeline alongside the requester-visible deferral event. This additional transition is opt-in for API clients; earlier clients continue to receive their existing event set.

An independent Python/system-libzmq participant demonstrates capability discovery and structured delegation with Rust clients over the version-2 interface. It does not establish participant identity, live presence, remote connectivity or a stable compatibility policy.

## Project status and Notices retirement

The service owns project state, retained work reports, report authorship and
result references, and the existing project-to-decision association. Final
results remain reachable after a project leaves active listings. Existing notice
records, links, dismissal state and accepted submission identities survive the
transition. The service recovers an exact committed retry and explicitly
rejects new submissions through the retired operation after cutover.

The terminal renders a dedicated Projects pane in Decisions. Project reads and
freshness reconciliation are independent of the decision list; time passing
can change freshness without changing a report or moving decision focus.
Completed-project lookup and historical notice search are separate from active
triage. The terminal, reference clients and portable skill use work reports for
informational updates and linked decisions for action requests. Communication
failures retain their explicit reporting path. See [SYS-145 and
SYS-156–159](requirements.md#project-reporting-and-notice-retirement).

### Operator Inbox retirement

Remove the dedicated Inbox from supported operator client navigation and
attention summaries. Keep message records, recipient state, request/reply
correlation, routing, inbox reads and replay available through agent interfaces.
The operator searches retained messages and inspects or replies from history,
with existing sender and work context. Project status and linked decisions
carry new work updates and operator action requests. Preserve the independent
communication-failure surface.

### Bounded project lookup

`search_projects` filters active or completed project IDs and descriptions in
storage before applying the existing bounded priority-ordered project pages.
The response echoes the query and completed scope so clients can reject a
mismatched response. Pages are independent snapshots; the operation is additive
and older services reject it. Matching is literal with SQLite's ASCII-only
case folding.

### Conditional project updates

`update_project_if` compares the supplied description, status and priority
against the current row and updates those fields and linked queue versions in
one transaction. A mismatch is explicit; a no-op is rejected. This compares
values rather than a revision, so an intervening change restored to identical
values is not detected. Existing `update_project` remains unconditional and
older services reject the new operation. It has no retry identity: an unknown
outcome requires reconciliation, and a delayed request can still complete.

## Native agent coordination

One participant stream in each Aviary store has an acknowledged inbox
position, pending batch, and durable track registrations. The service
allocates batches in one write transaction and publishes JSON only after
commit. The CLI uses a stable store ID and holds one change subscription
per supervised wait. Change hints trigger durable reconciliation. A
deployment can optionally announce listener presence or connect the
JSON result to a chat or terminal supervisor. The supervisor owns prompt
delivery and task execution. A stable batch ID distinguishes a new wake,
explicit replay, and uncertain delivery after a process failure.

The agent drains addressed inbox work before dispatch. Typed cancellations
are durable. A free-text directive remains a message for the agent to
interpret. Before effects, the CLI exposes retained decision/reply status
and outstanding inbox work so the harness can hold conflicts. An effect
whose outcome is unknown requires reconciliation with its external target.

### Correction-aware supervisor

The service owns the reservation generation, opt-in mode, original recipient
receipts and transactional dispatch guard. The CLI checks the store capability
and blocks on changes. One external supervisor owns registration, wake delivery,
lost-wake reconciliation and rearming. It must retain previous dispositions
when migrating from a separate bridge. See [the CLI migration contract](cli.md#supervisor-migration-and-rollback).

### Agent writes

The native commands construct existing operations and share validation,
private file publication and receipt checks with the JSON outbox. The CLI
owns the local checkpoint. The service owns deduplication and durable track
registration. A pinned store preflight does not lock an endpoint between
requests. Keep a single authoritative database at the address throughout
submission and recovery. See [native agent submissions](cli.md#native-agent-submissions).
