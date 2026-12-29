# Open product and engineering decisions

L-17 has an initial schema-16 service substrate for record revisions and
monotonic operator seen markers. It tracks record payload and answer/dismissal,
decision attention, association and unmasked inherited project priority; it
does not treat clock-driven age, queue movement or unrelated project metadata
as record changes. Existing records begin unseen. The service exposes a
snapshot-coupled record read and a revision-specific mark, alongside a
standalone state read. The grouped decision queue can opt into state metadata
from its record snapshot and the terminal shows its state. Opening a decision's
full details sends a mark for that displayed revision after rendering; `S`
explicitly marks the selected operator message or notice at its displayed
revision. A failed or uncertain mark is not assumed successful. Resurfacing
uses the displayed representative's own revision; group inspection shows each
original's state and `S` marks only the selected one. History's `V` opens a
snapshot of its root record, where `S` marks that displayed revision; a message
root must be addressed to the operator. Live terminal verification and T-129
remain open. Schema 16 requires an upgraded service.

For L-04, peer follow-ups use a fresh retry identity and inherit the original
two-party request's channel, context and activity. Either original label can
send a new request linked to an existing request or response; each new request
retains the existing one-response rule. Branches are permitted. Schema 15
retains root and parent links; older services cannot open the upgraded database.
Labels are not authentication. A two-agent service workflow has been tested
locally; broader failure, remote and agent acceptance remain open. See
[the design](peer-followup-design.md).

For L-03, the initial correction scope is an answered decision. A fresh, globally scoped retry identity and exact correction text create a separate durable record linked to that decision and routed to its captured requester label; the original answer is never replaced. Multiple corrections remain in ID order. Recipients discover them by an exclusive cursor or a change-hint waiter and explicitly acknowledge each with a retry-identified action. The stored acknowledgment is a client claim, not proof of identity, comprehension, timely delivery, action, cancellation or rollback. Unacknowledged means no receipt has been recorded, not confirmed delivery failure. Schema 14 is required; older services cannot open it, and older clients do not automatically discover corrections. The terminal offers correction creation and history/status inspection, with an unchanged retry after an uncertain submission. Live terminal verification, remote and representative acceptance remain open.

The V2 duplicate-attention prototype groups decisions only when their question, options, explanation, context, action details, activity, recommendation and rationale match exactly. Caller identity, requester label and importance are excluded from matching. Each original request, retry key and answer remains independent; grouping alone never answers another requester. The main queue's representative is its highest-effective-priority pending member, breaking ties by existing queue position and ID. The resurfacing view instead targets the oldest due member, reports due and overall pending counts, and acknowledges only that original. Additive grouped reads and bounded member inspection retain the original individual reads for compatibility. `G` inspects original requesters and answer states. Grouping scans and sorts retained decision content and has not been benchmarked for large stores. Representative operator evaluation remains open.

The provisional SYS-115 service read selects a group's representative from
pending members at or below the requested effective-priority threshold; counts
still describe the whole group. It is a distinct read operation so older
services cannot silently treat the filter as an unfiltered request. The normal
queue remains unchanged. The [filter plan](priority-filter-design.md) records
the remaining terminal, compatibility and verification work.
The terminal uses `F` followed by a maximum 0–5 or `a` for all. Filter
changes reset the page and advance the refresh generation; a held answer must
be resumed or discarded before changing the filter. An unsupported or failed
filtered read stays unavailable rather than displaying the prior unfiltered
page. The active threshold is shown in the heading.

For V2 periodic decision resurfacing, the [implementation plan](resurfacing-design.md) specifies an opt-in, reviewable policy and an explicit acknowledgment lifecycle. The service provides the policy, due-item reads and retry-safe acknowledgment, disabled by default; schema 13 adds policy and anchor tables. Deferral resets the anchor transactionally. The terminal provides a due view, an acknowledgment retry and a boundary-driven refresh, with policy changes configured via CLI. Representative operator review and full acceptance remain open. Older services cannot open the migrated schema.

## Mouse-wheel terminal interaction (2026-11-19; proposed)

The proposed US-092 / SYS-085 increment is implemented in the terminal presentation layer using crossterm mouse events. One wheel event moves focused list selection by three rows or content by three visible lines; the paginated decision-detail view moves one page per event. A wheel event is accepted only inside the content area of the already focused pane. Tab or existing mouse focus establishes the pane; non-focused panes, borders, headings, footers, and boundaries have no effect. Existing keyboard controls remain available when no mouse reports arrive. The current pane border indicates focus. Help content and search results also support three-line or three-result wheel movement within the current view. Overview wheels select projects or work in list regions and scroll detail, agent status, waiting-message and source content in their regions. Search and overview selection do not cross a backend page or activate a result. T-094 exercised synthetic SGR reports in a direct PTY and through tmux 3.8; the added help, search and overview views have direct PTY evidence only, and physical emulator support and operator validation remain open. This implementation record does not approve the proposed V1 baseline.

## CI scope (2026-11-12)

Add GitHub Actions CI for pull requests and pushes to `main`, using Ubuntu, stable Rust, locked dependencies, and Python 3.12. Run `cargo test --locked`, build the binaries, then execute the documented terminal pseudo-terminal and portable-skill smoke checks. This is a Linux CI baseline, not a supported-platform claim. The repository has no approved deployment target or release process; this workflow does not publish artifacts or deploy Aviary. Revisit additional platform jobs and deployment only after those targets are decided.

See [architecture](architecture.md) for the system context, flows and component responsibilities.

**Status:** Initial requirements and architecture direction approved 2026-11-09. The remaining decisions below are open; the first-slice choices are recorded separately below.

1. **Attention policy:** The operator controls importance; agent suggestions and operator overrides suffice in V1. The initial importance, deferral and explicit attention classification choices are recorded below; their quality in real operator use remains to be validated. How are oversized summaries and context handled? US-008 resurfacing is V2.
2. **Request/reply scope:** V1 includes a targeted agent-to-agent request and one correlated response through channels. Channels support one or many senders and recipients; clarify membership, addressed subsets, timeouts, concurrent responders and group reply semantics. US-026 remains V2 and US-044 remains Future; richer autonomous coordination is not a V1 commitment.
3. **Recovery and history:** Acknowledge after durable commit; identical retries return the existing request and retries with conflicting content fail. V1 defaults: retain pending and completed items indefinitely with no automatic deletion; retain retry identities while their associated records exist, scoped to the single deployment; reject conflicting retry content. Configurable retention is V2. Deletion and related-history behavior can be designed with V2 retention controls. A durable commit covers service or OS crash and restart when the storage device remains intact; device loss and backup recovery are outside that guarantee. Define delivery/acknowledgment semantics and history ordering. US-023 covers requester restart; US-053 covers reconnect after accepted messages; Future US-047 has broader offline delivery intent. US-038/051 provide linked request history and activity references; US-052’s cross-session timeline is V2.
4. **Trust and deployment:** Use one single-user service, bound to localhost by default, with an explicit network-interface override for trusted clusters and no V1 application authentication. Use ZeroMQ for client/service communication; choose the Rust implementation, integration details, storage design beyond the prototype and service lifecycle. Future US-045, US-054 and US-055 require a separate security and isolation design.
5. **Interaction and compatibility:** Target POSIX systems; define the concrete supported platforms, terminals and minimum dimensions; key bindings, accessibility, no-recommendation behavior, payload limits, machine-readable schema/versioning, update latency and setup prerequisites. Confirm the measurable one-confirmation workflow and operational limits.
6. **Future behaviors:** US-017 pending request revision needs a design for edit authority and visibility. US-018 remains V2: the agreed direction is a linked correction message preserving the original and reporting delivery, contingent on feasibility and cost and only where correction can still influence the recipient; delivery does not prove the recipient has not acted, and neither rollback nor cancellation is guaranteed. US-041 concerns identifying noisy sources, not automatic suppression. US-050 environment navigation and optional tmux/Herder integration require availability and safety decisions.

## Initial architecture hypothesis and tradeoffs

A durable communication service, documented machine-readable CLI, and independent terminal client are a plausible minimal boundary. A central service is selected: it simplifies isolation, consistent history and deduplication, but introduces an availability and trust dependency. Future distributed deployment would only be justified by a demonstrated need such as multi-site availability or data locality; it is not a V1 goal. Local storage can simplify deployment but requires explicit durability and backup assumptions. Transport and credentials affect deployability and security. ZeroMQ is selected for the target transport; its implementation details, storage design beyond the prototype and lifecycle remain open. Avoid general-purpose chat, project management, agent lifecycle control, mandatory MCP or a mandatory agent hierarchy.

## Story analysis for review

- **Ambiguity:** “Actionable,” “importance,” “meaningful,” “minimal setup,” “reasonable number,” and “temporarily” lack measurable thresholds. The proposed requirements preserve the observable core; the decisions above must resolve operational limits.
- **Potential conflicts:** Default preselection (US-013) could be mistaken for automatic approval; explicit confirmation preserves the human decision. US-054 network authorization is Future; V1 explicitly permits unauthenticated access on an operator-selected trusted network. The baseline contains no proven logical contradiction, but the precise boundary between V1 request/reply and later coordination still needs definition.
- **Missing behavior:** Identity provisioning, membership changes, response races, failed submission reporting, retry conflicts, retention, and network or storage failure boundaries need decisions before a complete implementable contract. The proposed single-decision rule resolves ambiguity for the vertical slice and needs review; it does not confer rollback or correction.
- **Overlap without deletion:** US-022/026/044 concern related request/reply at different scopes or priorities; US-023/047/053 cover restart, broader offline delivery, and reconnection respectively. US-038/051/052 cover request history, activity association, and a later cross-session timeline. US-041 is source visibility, not a mandate to suppress messages.
- **Unstated constraints:** The baseline does not establish an availability target, supported platforms, payload size, or recovery from loss of the storage device. Do not claim these have been met until the human approves measurable bounds.

## V1 local deployment and future isolation

Run a single-user service bound to localhost by default, without application-level authentication. The operator may explicitly bind a network interface for a trusted local cluster. Treat every process that can reach the endpoint as trusted: agent names and channel memberships route messages but cannot prevent an accessible process from impersonating a participant. Do not expose the unauthenticated listener to an untrusted network. Network authentication and authorization are Future.

All participants within the single user’s context may create channels. Future multi-user support must isolate users and their channels; account creation, registration, authentication and sharing mechanisms remain undecided, with no assumption of a username/password system or trusted administrator. Do not claim V1 supplies that isolation. A future public service requires its own threat model and security design.

Use Vim-style navigation (`j`/`k`), Enter to confirm, and numbered options beginning at 1; the recommendation remains preselected. Use a separate selection mechanism for more than nine options so the number of choices is not capped. Reserve `q` for leaving a view rather than overloading it as an answer.

## First-slice engineering choices

The initial first-slice prototype used newline-delimited JSON over raw TCP; the current transport is described below. It uses a separate terminal client and SQLite in WAL mode with FULL synchronous commits. Bind IPv4 loopback by default and accept an explicit bind address. A submission identity is unique across the deployment and retained with its record. Compare the complete normalized request for retry conflicts. The initial slice required options and a recommendation. It now accepts zero or more nonempty suggestions; a nonempty reason may appear without a recommendation as agent context. A recommendation requires a nonempty reason and an in-range option index. It displays an importance-ordered decision queue with a separate deferred view. The historical no-selection fallback is superseded by SYS-078: the first suggestion or custom choice is preselected when no recommendation exists. The operator may navigate suggestions or the last custom choice and must confirm explicitly. Poll for updates and responses every 500 ms without a promised latency bound. Retain all records indefinitely. A second answer is rejected; no answer retry identity is defined yet. The original raw-TCP prototype limited a protocol message to 1 MiB including its newline. The process-crash durability test does not establish storage-device or power-loss guarantees. The full channel model, interaction policy, and supported platform matrix remain open.

## ZeroMQ transport decision

The user selected ZeroMQ for the target client/service communication on 2026-11-09. The initial architecture uses DEALER clients and a ROUTER service over TCP; initial implementation choices are recorded below; backpressure and interoperability require further verification. A ZeroMQ send is not a durable acknowledgment: persistence, retry deduplication, response correlation, recovery and the single-decision rule remain service responsibilities. Live notifications, if used, require reconciliation with durable state. V1 still has no application authentication or authorization and must be limited to trusted networks; the transport selection does not imply encryption. The initial migration is implemented; verification is incomplete.


## ZeroMQ first implementation choices

The first migration increment uses the `zmq` Rust binding to libzmq on a Tokio blocking worker; the service processes requests serially. Initially a DEALER sent one JSON frame with version 1, a nonempty correlation string of at most 128 bytes, and an operation; the ROUTER returns one frame with the version, correlation, and result. The routing identity is transport metadata. Each current CLI call uses a separate socket and one outstanding correlation. Reject unsupported versions and over-limit application frames; malformed multipart/envelope input may be dropped without a reply. The initial frame limit was 1 MiB; see the later version-2 response decision. High-water marks are 64 messages per peer, with 10-second send/receive timeouts and zero linger. A timeout is an unknown outcome and submissions require the same retry identity. These are initial operational choices, not complete resource isolation: libzmq's frame limit does not bound aggregate multipart input or the number of peers. Backpressure, lost replies, shutdown, interoperability and cross-machine behavior remain to be verified.

A custom answer is a nonempty string submitted through `answer_custom`; its exact text is persisted as a structured `custom` value. Suggested and custom answers compete for the same single-decision conditional write. The terminal provides single-line custom composition. Wider terminal and representative-operator verification remain outstanding.


## Initial channel and delivery choices

A channel has an immutable name and nonempty set of participant labels; identical creation is idempotent, while a different membership under the name conflicts. Any member can send to another named member or to the group, which snapshots every member except the sender as recipients at acceptance. A group with no recipient is invalid. An individual may address itself. Inbox retrieval is non-destructive, ordered by message ID, and retains the accepted message and its recipient snapshot indefinitely. No read receipt or destructive acknowledgment is implied. Message and decision retry keys share the deployment-wide submission namespace; the transaction commits the message, retry key and recipient snapshot together. Context and activity are optional caller-supplied strings. This routing is not authentication or authorization: any reachable process can impersonate a label or retrieve another label's inbox. Changes to membership, pagination, request/reply and operator composition remain open.


## Initial agent request/reply choice

A directly addressed message can set `expects_reply`; group requests are rejected to avoid undefined group response races. The target label supplies one response with its own deployment-scoped retry identity. One transaction persists the response message, the request-to-response link, the recipient snapshot and retry key. Identical retries return the original response ID; a different later response is rejected. The response is delivered to the original sender's inbox and carries the original context and activity. `get_message_response` and `wait-message` use the retained request message ID. A waiter polls indefinitely until an answer or service error; restarting it with the ID retrieves an existing answer. Sender labels are not authenticated.


## Decision queue priority and deferral

A decision submission may specify an integer importance from 0 through 5, default 0; higher values sort first and equal values sort by request ID (submission order). The operator may persist an override without changing the submitted content or its retry identity. Deferral moves a pending decision to a separate durable queue until the operator restores or answers it; it is not a response and does not resurface automatically. The interface exposes h/l request navigation, d for deferral or restoration, Tab to switch queues and p then 0–5 for an override. Classification of notices, large-content display, and broader accessibility remain open.


## Decision explanation and context

Decision requests may carry optional explanation and supporting-context strings. The queue abbreviates question, agent, explanation and answer previews to fit an estimated single line, with an ellipsis when truncated; c opens the full agent, question, explanation and context, and o opens the selected answer and its recommendation reason. Details use pages of at most 200 characters sized conservatively for the current terminal dimensions. Control characters are rendered as spaces to prevent terminal injection; stored text is unchanged. The transport frame limit applies, and terminal-size-aware layout and queue pagination remain open.


## Completion notice lifecycle

An explicit `submit_notice` represents a meaningful completion and requires agent, work and result text; routine messages do not become notices. It uses the deployment-scoped retry identity. Open notices are indicated by count in the decision interface and viewed separately with n. An operator dismisses a notice with d; it remains stored and can be listed with dismissed entries. There is no automatic deletion or resurfacing. Work, result and optional activity are displayed in pages of at most 200 characters sized conservatively for the current terminal dimensions with control characters rendered as spaces. Full queue pagination and broader operator validation remain open.


## Operator instruction composition

The following records the current implementation; the planned default below supersedes its manual-field workflow for future implementation.

The terminal uses the routing label `operator`, which must be a member of the selected immutable channel. The operator supplies the deployment-unique retry identity, channel, recipient label or group, and single-line instruction text, then explicitly confirms the review. Long edit fields show a trailing preview, and the complete review is available in pages navigated with j/k. A failed or unknown send retains the unchanged draft for retry with the same identity while the interface remains open; drafts are not durable, so the operator must retain the identity and content before closing or cancelling. This label is not authenticated.


## Request history

A decision or channel message can be the history root. Related decisions, messages and completion outcomes share an explicit nonempty activity reference; direct agent request/response links are also included even when no activity is supplied. A single database read transaction supplies a consistent current snapshot. Decisions, messages and outcomes are returned as separate arrays ordered by their own record IDs; this is not a cross-kind chronological timeline. Answer values and dismissed notices remain visible. Records without a shared activity are not inferred as related. Activity references are caller-supplied labels, not access controls. History can also be read section by section using `history_page`; a cross-session timeline remains open.


## Agent skill distribution and compatibility

The portable on-demand skill is maintained in `skills/aviary/` and can be copied or supplied directly to an agent without MCP. Its examples use the installed Aviary CLI and Python 3 JSON serialization. The transport envelopes and CLI operation schemas are provisional; deploy service, CLI and skill as a matched version until a stable compatibility policy is established. A caller must preserve submission identity and content for unknown outcomes.


## Initial queue wire paging

The terminal retrieves decision and notice queues in offset pages targeted at 900 KiB, with a larger single item allowed within a reserved frame budget. Legacy list operations remain unchanged. Each page is evaluated against current state, not a snapshot, so concurrent queue changes can shift offsets; later refreshes reconcile the view. At that stage a single near-frame-limit stored item could exceed the page budget; see the later version-2 response limit. Inbox and each history section also offer offset pages; history pages include the root ID and section, while the unpaged history response includes root and activity metadata. Pages are independently evaluated against current state and do not share a snapshot. Decision, notice and inbox page operations read rows incrementally and stop after a page plus one lookahead item. History pages also read the selected section incrementally. SQLite may need temporary storage for ordering, and at that stage terminal aggregation was not memory-bounded; see the later terminal paging decisions. These limitations remain open for V1 readiness.


## Service signal shutdown

On POSIX, SIGINT and SIGTERM request service shutdown. Once the signal is observed, the service stops accepting further operations and waits for a currently executing operation and its reply attempt before closing the zero-linger socket. Queued requests or replies can be lost; clients treat missing replies as unknown outcomes and retry identical submissions with the same identity. Idle receive polls at 100 ms; there is no guaranteed overall shutdown deadline because storage and reply handling may take longer. This does not replace a supervisor, backup, or crash recovery.


## Answer choice viewport

The decision view estimates the available choice rows from terminal height, keeps the selected choice in that window, and redraws on resize. The custom answer is included as the last choice. This is an initial row-count approximation: wrapped question, explanation, option and help text can still consume extra rows, and very small panes are not supported by an established minimum. Full terminal-size-aware layout remains open.

The earlier P-09.3 presentation used a separate recommendation property. SYS-137 supersedes it: the terminal prefixes the actual recommended choice with `[recommended]`, retains the rationale separately, and does not label a fallback selection as a recommendation. `o` opens the complete selected answer and reason. The earlier narrow-pane exercise did not establish support for every size or Unicode string.


## Detail page sizing

Decision context and notice detail pages use the terminal dimensions to estimate available space, reserving rows for headings and navigation and allowing two columns per character, capped at 200 characters per page. On resize, the interface maps the start of the prior page into the new page boundaries. This can repeat earlier text, and the rest of the old page may move to a later page. The same mapping applies to custom-answer review, instruction and reply review, inbox and history text. This approximation does not establish a supported minimum size or handle every possible Unicode width and wrapped header.


## Decision previews

Decision queue previews use a conservative two-column-per-character estimate; a truncated recommendation places its label before the answer text. `c` opens the full request detail and `o` opens the full selected suggested answer and recommendation reason. Confirming still requires Enter; opening a detail does not submit. Header, footer and edit-field wrapping, very small panes, and exact display widths for all Unicode remain open.


## Instruction review paging

The instruction composer retains complete input while showing the end of long fields. Its confirmation view pages all fields using the same terminal-size estimate as other detail views; j/k navigates pages and Enter explicitly sends the unchanged draft from any page. A failure retains the draft and identity while the interface stays open. Resize can change page boundaries; full layout and usability across supported terminals remain to be verified.


## Custom answer review

A long custom answer shows its tail while being edited. Ctrl-R opens a paged review of the full draft; j/k navigates, and q or Esc returns to editing. Enter in the editor still submits the exact draft, preserving the established confirmation flow. The draft is not durable across interface exit. Page sizing and terminal limitations are the same as other detail views.


## Terminal recovery from unavailable service

The terminal retains its current view and unsent custom draft when polling fails, displays the error and retries reads; a later successful poll reconciles the view. A failed action is shown as not confirmed, retains the current state, and is never automatically resubmitted. A missing reply can conceal a committed action; check current state before a manual retry. Polling calls use one-second send and receive timeouts per call; queue refreshes run outside the input loop, with one refresh at a time and stale results discarded after queue switches and actions. Submissions run in a separate task; while pending, the interface ignores additional actions and allows Ctrl-C to request exit. Closing the interface still discards unsent drafts.

Decision, notice and open-inbox refreshes are independent: a failed page is identified in the refresh warning while successful pages update normally. Failed views retain their prior contents until a successful read; those contents may be stale. Each read is a separate request and snapshot, so this does not provide a cross-view consistent snapshot or a latency guarantee.

In panes narrower than 60 columns the warning names the affected views without the full error text; wider panes show the detailed errors. The compact decision heading and help reserve space for that warning. This is an initial layout for narrow panes, not a guarantee for all dimensions or content.

While a custom answer is being edited, a refresh whose current page no longer contains its request retains the displayed request and draft and warns the operator. The request may have been answered or deferred elsewhere; submission remains subject to current service state. Leaving the editor permits the next refresh to reconcile the queue and discard the draft if the request is absent. Drafts are not persisted across interface exit.


## Background terminal refresh

At most one queue-and-notice refresh runs at a time outside the input event loop. A generation check discards a refresh started before a queue switch or state-changing action; a refresh completing while an instruction is being composed is also discarded. An interrupted refresh is reconciled by a later poll. Only one submission may be outstanding; completion reconciles the view. Ctrl-C requests exit, but process shutdown may wait for an outstanding blocking transport call to time out.


## Pending terminal actions

A decision, attention change, notice dismissal or instruction send runs outside the input loop. While awaiting the response, the terminal indicates that the outcome is unknown and ignores additional actions; resize and Ctrl-C remain available. A prior error is cleared when an explicit retry starts. Once an action completes, the existing success or unconfirmed-outcome behavior applies, and reads reconcile the view. Exiting does not cancel a potentially committed operation, and runtime shutdown may wait for the transport timeout.

The terminal also handles external SIGINT and SIGTERM by returning through its terminal cleanup guard. A pending operation can still have committed, and unsent drafts are discarded. SIGKILL, a crash and loss of the terminal cannot run that guard and are not covered by this behavior.


## Incremental queue and inbox pages

Decision, notice and inbox page operations read ordered database rows incrementally from the requested offset and stop after a page plus one lookahead. Decision ordering is the effective importance descending and ID ascending, matching the unpaged operation; missing stored importance defaults to zero. Offset pages are independently evaluated and can shift during mutations. This bounds the application-level page collection, not all SQLx, SQLite, process or terminal memory: SQLite may sort or scan many rows, unpaged operations still materialize results, and at that stage the terminal collected every fetched page; see the later terminal paging decisions.


## Incremental history pages

A history page resolves its root and reads only the requested section in a single SQLite read transaction, stopping after a page plus one lookahead item. Related activity and direct request/reply linkage retain the same per-section ID order as unpaged history. Each page is a separate snapshot, so changes between requests can shift offset traversal. SQL scan and temporary-storage costs, total process memory, unpaged history and cross-kind chronological ordering remain outside this change.


## Operator inbox

The terminal can read the non-destructive inbox for the `operator` routing label. It loads and refreshes inbox pages while that view is open, retains selection by message ID, and pages sender, work context, body and activity for inspection. `i` opens or closes the inbox, h/l moves between messages, and j/k moves through content. There is no unread state or removal; use the CLI for history. A direct message that requests a reply offers r to compose a correlated response. Routing labels remain unauthenticated. The inbox retains one response page and an offset history for backward navigation; representative operator and remote-machine validation remain open.


## Operator inbox replies

For a direct message addressed to `operator` with `expects_reply`, r opens a reply draft tied to that message ID. The operator provides a deployment-unique retry identity and body, reviews the intended recipient and request ID, and explicitly confirms. Identical retries return the same reply ID; a different second reply is rejected by the service. A failed or uncertain send retains the draft and identity until the interface is closed or the operator cancels. The inbox does not indicate whether a request was already answered. Labels remain unauthenticated.


## Malformed multipart handling

The service expects exactly a ROUTER identity and one payload frame. It discards extra frames individually before accepting another message instead of collecting the multipart payload in an application vector; shutdown can interrupt draining. The CLI rejects a response with extra frames. This limits application-side copying for malformed envelopes, not aggregate libzmq buffering, peer count, total process memory, CPU consumed draining a multipart message, or fairness under saturation. Trusted-network deployment and the existing unknown-outcome rules still apply.


## Slow peer reply backpressure

The ROUTER uses mandatory routing and nonblocking reply sends. If a recipient is disconnected or its per-peer reply queue is full, the service does not wait for that peer; it logs the failure at debug level and continues. The operation may already have committed, and a missing response remains an unknown outcome requiring the appropriate retry or retrieval procedure. This does not guarantee delivery, bound aggregate libzmq buffering, or ensure fairness under arbitrary request load: operations and malformed-message draining remain serial.


## Terminal history inspection

`H` opens history for the selected pending decision or operator inbox message; `g` looks up a decision or message by numeric ID, including completed records. The interface displays JSON records in the existing decisions, messages and outcomes sections, with record and text navigation plus explicit previous/next response pages. `R` reloads the current page; each page remains a separate snapshot and offsets can shift during concurrent changes. The interface holds the current history response page rather than aggregating every history page. It is not a global chronological timeline and does not authenticate participant labels.


## Explicit attention classification

A sender explicitly classifies work by operation: `submit` creates a decision requiring operator action, `submit_notice` reports a completion for the separate notice view, and `send_message` routes a message to its addressed inboxes without putting it in the decision queue. Accepted pending decisions from all agents share the active queue, ordered by importance and ID; deferred or answered decisions are excluded. The service does not infer whether content is genuinely urgent or useful, and sender labels are unauthenticated. This policy preserves operator control but still requires representative validation of attention quality and appropriate agent behavior.


## Operator inbox page navigation

The terminal requests and retains one operator inbox response page at a time. At the first or last record, h/l loads the adjacent page; previous page offsets are retained for backward navigation. Selection is retained by ID on refresh within the current page. Until the final page is reached, the total is shown as unknown. Inbox messages are retained and ID-ordered in V1, but page reads are separate snapshots; changes to retention semantics would need a new traversal design. This limits retained message payloads to a page, not total process memory: offset history grows with navigation and SQLite/libzmq have their own buffers.


## Terminal completion-notice paging

The terminal loads one page of open completion notices at a time, using h/l across page boundaries and retaining prior offsets for backward navigation. The main view shows a lower bound with `+` when further notices exist; it does not claim an exact count until all notices fit on the first page. Dismissal reloads from the first page and does not change the selected decision. If earlier notices disappear and a later offset becomes empty, the interface falls back to a prior page. Separate snapshots and concurrent dismissals can still shift offsets or selection. This limits retained notice payloads, not total memory; offset history grows with navigation.

The notice's agent label is part of its paged text alongside work, result and activity. It is not printed unbounded in the heading, so long labels can be read by paging without pushing the heading and controls off screen in the tested pane. Layout for other sizes and Unicode remains to be evaluated.

## Terminal decision queue paging

The terminal retains one decision response page and loads adjacent pages with h/l. It shows an offset-based position and a plus sign when more records follow. Page actions are unavailable while the next page loads. After a successful decision, deferral or priority change, the view returns to the first page. An empty offset after concurrent removals falls back through prior offsets. Refresh preserves the selected request by ID when it remains on the page; a custom draft stays attached to its request if the page shifts, with a warning that it is no longer on that page. Separate snapshots can shift offsets, duplicate or skip entries during traversal, or move a selection; priority reordering and concurrent changes do not provide snapshot traversal. A response page bounds retained decision payloads, not total process memory: offset history, SQLite, libzmq and individual records have their own resource costs.

The terminal requests optional `newest_id` metadata with each decision page: the highest submitted decision ID, including answered and deferred records, in the same read snapshot. After the initial observation, an increase sets a local `NEW (R)` indicator even if the new decision is on another page or has since been answered. It does not change the selection or draft; `R` in the decision queue clears it. The indicator is not durable or a per-request unread count, does not identify the new decision, and can be delayed while polling is paused or fails. It assumes the same deployment and its retained IDs while the interface is open. Calls omitting `include_newest` retain the previous response shape; an older service that ignores the option will not supply the indicator.

## Version-2 response envelope

Version 2 retains the 1 MiB request frame limit and permits a 3 MiB response frame. The service also accepts version 1 and limits its responses to 1 MiB. The CLI and terminal use version 2, so upgrade the service before those clients; a version-2 client cannot use an older version-1-only service. This permits a history decision to include both a near-limit request and a near-limit answer, and leaves room for response metadata. Page collection still targets 900 KiB except for a larger individual record. Legacy records imported from outside these request limits can still exceed a response frame. Frame limits and high-water marks do not bound total process memory.

When an oversized record is encountered as lookahead after valid page entries, return those entries and their next offset first. Fetching the oversized record itself still returns an error; the earlier records remain accessible, but the offset API cannot skip the offending record automatically.

## CLI standard-input operations

`aviary call ADDRESS -` reads one UTF-8 JSON operation from standard input until EOF, bounded to 1 MiB of raw input including whitespace. The serialized version-2 request envelope must still fit the existing 1 MiB wire limit. Malformed or oversized stdin fails before any operation is sent. Argument-based calls remain supported. Input is not automatically saved; callers must retain stable identity and content for retries.

## Platform and terminal direction (2026-11-10)

Target mainstream Linux distributions, macOS and BSD, including glibc and musl Linux environments. Start verification on Fedora, then expand the matrix with actual installations and tests; this direction is not a claim that those targets are supported today. The terminal should work directly and inside tmux and Herdr panes, with color by default and usable non-color cues. Ratatui with Crossterm is the chosen rendering stack; Clap supplies CLI argument parsing. Exact supported versions, terminal dimensions, accessibility and the platform test matrix remain to be established. Two-machine and broader crash/transport investigations are deferred, and representative operator validation is delayed until the interface has been developed further.

The terminal enters and clears an alternate screen before its first Ratatui draw, then restores the previous screen and cursor on ordinary exit or a handled termination signal. Abrupt termination may still prevent cleanup.

## Default operator instruction (2026-11-10)

The normal composer will require only instruction text. It will generate a new deployment-scoped submission identity for each new message, use channel `all`, and address the group (no individual recipient); the operator confirms before dispatch. A First Mate may monitor this channel through its own participant inbox. Group addressing delivers to all other members captured at acceptance, not solely to a First Mate. The channel is not authentication or authorization. Its provisioning, membership and behavior when unavailable or incompatible with existing immutable membership require design; do not silently replace an existing channel or add members. A failed or unknown send must retain the same identity and exact message for retry while the draft is open; recovery after exit remains open. Later per-message identity, channel and recipient overrides are tracked as US-057/L-16. The terminal now uses this default; direct and group routing remain available through the CLI, and no existing channel is renamed or migrated.

## On-demand keybinding help and local service startup (2026-11-10)

Normal views should not carry the complete keybinding list. Show complete keyboard help on demand, with concise contextual hints in the interface where useful. The help trigger and presentation are design choices; `?` or a key combination are candidates, not selected bindings. Help must be keyboard accessible, and opening and closing it must preserve the active view and any draft. The terminal now provides this on-demand help.

The intended local operator workflow starts its service automatically if needed and reuses the intended running service; it continues independently after the interface exits. Exact process model, instance and database identification, concurrent startup, endpoint selection, stop/status controls, logging, compatibility checks and failure reporting remain open. Do not silently connect to an unrelated process, overwrite a database, or change the loopback default; an explicitly remote endpoint must not cause a local service to be launched as its replacement. The current workflow still requires the service to be started separately.

## Terminal color direction (2026-11-10)

Use color by default on capable terminals and derive the interface's default colors from a standardized system that respects the user's terminal scheme, rather than imposing a fixed custom palette. Basic ANSI terminal colors are a candidate because terminal themes commonly control them; the exact standard and capability detection remain to be selected and verified. Do not require 256-color or truecolor support. Provide legible text, selection and status cues in basic-color and monochrome supported environments; color can reinforce those cues. The minimum required terminal controls, behavior for unsupported or misreported capabilities, and contrast across schemes remain open. Current color rendering has not yet been verified against this target.

## Operator overview, navigation and action clarity (2026-11-10)

The V1 targets are a concise overview of decisions, messages and completions; search by text, agent and work context; a selected-item preview; visible view and selection context; and clear pending, accepted, explicitly rejected and unconfirmed action states. Incomplete data must not be presented as an exact count, and an unknown result is not acceptance. Exact layout, search scope and semantics, how data from separate snapshots is aggregated, and how explicit rejection differs from an unknown transport or decoding failure remain open. These targets do not imply automatic retries, agent orchestration or authorization.

Long content should wrap and scroll by visible lines, retaining a useful reading position across resize. Temporary navigation and polling failures should retain the selected item and exact unsent draft; how to handle concurrent removal, closing the interface or restart needs design. Identify the target and effect of consequential actions before confirmation. An explicit confirmation remains required for sending instructions and answering decisions; action-specific interaction is to be designed without inventing extra confirmation steps for every navigation or deferral. The current implementation provides only partial evidence for these targets.

A durable seen/unread model is V2. Preferred external-editor integration is V3. Their semantics, privacy, temporary files, editor failure and draft recovery require design; the existing local arrival indicator is not a durable unread count. Existing V2 filtering and overview/detail stories remain distinct from V1 search and selected-item preview.

## Keyboard help increment (2026-11-10)

`?` opens keyboard help outside text entry; Ctrl-G also opens it while composing or editing, so a literal question mark remains available in drafts. Esc closes help without changing the underlying view or draft. Normal queue, inbox, notice and history views use shorter hints, and inbox and notice headings identify the selected record. Small-pane help scrolling and broader workflow validation remain open.

The instruction composer generates 128 random bits from `/dev/urandom` for a new `tui-` identity and fails visibly if randomness cannot be read. It sends only after review and confirmation. The existing transactional message operation validates membership and rejects missing channels, senders outside the channel and empty recipient groups; it does not create or amend channels. A draft retains its identity and body on a failed send. Only known domain errors are labelled rejected; other errors remain unconfirmed. Random identity collisions are improbable, not impossible, and cross-platform availability of the random source remains to be checked.

## Terminal action outcomes and targets (2026-11-10)

The terminal checks the returned ID and operation-specific fields before reporting acceptance. Known domain errors are explicit rejections; transport, decoding, unexpected response and other server errors remain unconfirmed, because a write may have committed. The interface does not resubmit automatically. Decision, notice and inbox headings show the current record; queue hints identify the effect on that record. The service still arbitrates concurrent changes, and a stale answer is rejected rather than replacing the existing answer. Help pages pause queue refresh while open to preserve the selection; they resume after closing.

## Proposed queue and terminal direction (2026-11-10; pending review)

Stakeholder feedback calls for vertical item browsing and vertically organized content, visually distinct areas and color that respects terminal schemes, continuous UI navigation with data fetched in the background, transient human-readable success feedback, and an instruction composer without a separate review page. The send action remains explicit, and an uncertain outcome must not be represented as acceptance or automatically resubmitted. Failure and uncertainty need recoverable presentation even after a success notification would have disappeared. Exact layout, supported dimensions, focus transitions, colors and notification timing require design and validation.

Agents should be able to list the decision queue in bounded pages and swap items at the same effective importance. Candidate implementation must identify both items and their expected current positions or an equivalent version, atomically validate the preconditions, and reject a stale swap. Clarify how agent ordering interacts with operator ordering; the operator retains the existing ultimate control over importance. Priority changes, answers, insertion, deletion and concurrent swaps must be considered. Do not imply offset pages form a consistent snapshot or change submission retry payloads when persisting order.

The intended `all` destination is a shared work queue: an instruction can be accepted with no agent listening, remains active until resolved and then disappears from the active queue. **Open:** one claimant or multiple participants; take-up and resolution authority; multiple agents racing; agent crash or disconnect; timeout, release and redelivery; completion versus failure; idempotent acceptance and resolution; active listing and privacy; and whether a resolved instruction's content, result and retry identity persist outside the active queue. Removing an item from the active queue does not by itself authorize deleting existing messages, history or retry keys. The existing `all` group channel is not this queue; define coexistence, compatibility and a nondestructive migration before changing it. Direct and group messages continue to have their existing distinct semantics. Participant labels remain unauthenticated and the default listener remains loopback.

## Proposed queue ordering, deferral and asynchronous update direction (2026-11-10; review required)

The proposed queue keeps pending decisions ordered first by effective importance and then FIFO age within each importance. An agent may deliberately swap two positions at the same importance; this manual ordering is an override of the default age order and must not alter importance or the immutable submission payload. Define how swaps persist, how new arrivals fit around overrides, stale-swap rejection, and whether a deferral resets the item's age.

Deferral remains available and does not answer or resolve a request. The proposed behavior keeps it pending, moves it to the bottom of its same-importance queue, and sends a durable notification to the requesting agent. The agent must be able to retrieve that event after disconnect/restart. Define repeated deferral, event identity and retention, notification delivery, answer races, and restoration. The current implementation still stores deferred requests in a separate durable queue and does not notify the requester; this proposal is not implemented.

The operator requests asynchronous queue and inbox updates without periodic polling, including for agents observing queue changes. Candidate behavior is notification-driven while connected, with bounded background reads still allowed for payload retrieval, pagination and reconnect reconciliation. Notifications are hints; durable state remains authoritative and must recover missed changes. Evaluate the current ZeroMQ design and alternatives for subscriptions, bounded queues, coalescing, reconnect, event cursors, and missed-event reconciliation. Do not remove polling or claim transport suitability until an evaluation and verification plan are complete. This direction is proposed, not implemented.


## Reviewed P-04/P-05 interaction direction (2026-11-10)

The operator reviewed and accepted the [terminal mockup](mockups/p04-p05-terminal.md) as sufficient to proceed. It proposes focused list and detail regions, a stacked 40 × 12 target, direct Ctrl-S instruction sending, and four-second success feedback. Review establishes design direction, not implementation or validation. Preserve the existing `all` group semantics and the unresolved P-03 and deferral decisions. Actual supported dimensions, color behavior, loading, safe retry and operator usability require verification.


The first P-05 increment sends instructions directly with Ctrl-S from a single-line editor showing the existing `all` group target. Enter does not submit. Left/Right and Home/End inspect the draft; a failed or unconfirmed result locks its content and identity for an explicit identical retry, and discarding it requires confirmation. Drafts remain in memory only. Accepted actions show a human-readable status for four seconds. The remaining reviewed layout, suspended-draft navigation, accessibility and full P-04/P-05 verification are not complete.

An instruction draft can be suspended with Ctrl-O and resumed with m on the
decision screen. Its content, identity and failure state remain in memory, and
a reply composer cannot replace it. The interface displays the identity when
confirming discard after an unsuccessful send. Exiting still loses the draft;
suspension is not durable recovery.

The first P-04 layout increment renders decision, inbox and notice pages in
separate framed list and detail regions, side by side or stacked in a 40 × 12
pane. Tab switches focus; list Up/Down moves records and detail Up/Down selects
answers or scrolls message and notice text. Page Up/Down scrolls details; D
switches active/deferred decision queues. Existing h/l record navigation is
retained. Background page loads show loading rather than an actionable stale
record, and a continuation marker does not claim a complete snapshot. ANSI
basic cyan follows the terminal theme; NO_COLOR or TERM=dumb suppresses that
accent, with focus labels and selection markers retained. This is an increment:
exact reading-position preservation on resize and broader terminal/color
validation remain open, as do the rest of P-04/P-05 acceptance.


Queue detail scrolling records a character-position anchor and maps it into the
new wrapping on resize, retaining the anchor even when a wider pane shows the
whole item. The mapping can reveal earlier text; complex grapheme and terminal
width behavior remains to be validated. The current Crossterm backend encodes
the cyan accent using an indexed-color SGR sequence (`38;5;6`), so basic ANSI
color compatibility is not established. NO_COLOR suppresses the accent and
retains the non-color cues.

The output adapter now converts the interface's two Crossterm indexed accents
to eight-color ANSI cyan and yellow SGR sequences, buffering through each flush
to handle split writes. It leaves other output untouched. This avoids requiring
indexed-color support for these accents; terminal scheme contrast and wider
terminal compatibility remain to be verified. Ordinary quit with a suspended
unconfirmed instruction reopens its discard confirmation, including identity.
Ctrl-C, termination signals and abnormal exits still discard in-memory drafts.


Queue detail wrapping uses Unicode grapheme clusters and terminal-cell widths,
while resize anchors remain scalar offsets into the underlying text. The
instruction discard confirmation is a dedicated compact screen so that an
uncertain identity and the keep/discard choice are visible at 40 × 12.
Terminal-specific grapheme widths and behavior outside the exercised cases
remain subject to validation.

When an instruction draft is suspended, an accepted or failed action's status
remains visible alongside a short draft-held cue. Once a transient success
expires, the longer resume cue returns. This prevents the draft indicator from
masking an action outcome; the draft and identity remain unchanged.

## Terminal interaction follow-up (2026-11-10)

The operator requested Enter to send instructions and inline custom-answer entry. The terminal now uses Enter for both explicit actions, preserves the unchanged identity and content for a user-initiated retry, and retains the decision view while editing. Help scrolls instead of using pages; focused pane titles are bracketed, selected rows use the terminal accent with a non-color marker, and decision identifiers are omitted from the main list and detail title. Context and answer detail labels are separated by newlines. Older mockups and entries above describe prior designs. Mouse navigation, continuous history, and the new deferral and event-driven transport semantics remain open implementation work.

## Rust ZeroMQ transport and retained SQLite (2026-11-10)

The user selected zmq.rs and chose to retain SQLite after an isolated Turso 0.8.3 probe found that its dependency graph still builds C code. The service and clients use a local zeromq 0.7.0 source copy with receive limits, multipart draining and bounded per-peer send queues; see `vendor/zeromq/AVIARY-PATCHES.md`. The ROUTER/DEALER wire envelope and durable-acknowledgment boundary remain unchanged. A bounded reply enqueue can drop a response after commit; clients must treat it as unknown. The service now waits asynchronously for transport input and shutdown, while terminal refresh and CLI waiters still poll. SQLx continues to bundle SQLite; the native libzmq test dependency is retained for independent integration checks. A compiler-free build is therefore not claimed.

## Continuous history and mouse (2026-11-10)

History displays records together and scrolls by rendered lines; it loads the next or previous bounded response when scrolling beyond the current page. Pages are separate snapshots, can shift with concurrent changes, and the offset trail can grow; this is not a global chronological timeline or a total process-memory bound. The terminal supports mouse focus and row selection and clickable inbox and notice labels; clicks do not confirm actions. Drafts and overlays retain keyboard control.

## Pane text selection and clipboard (2026-11-17)

Left-button dragging in a queue view selects only the originating detail pane's content area, excluding its border and the decision list. The selection is clamped to that area when the pointer crosses its edge, trims pane-padding spaces per line, highlights while dragging, and copies on release. Clipboard helper execution runs off the terminal event loop because X11 owners such as `xclip` can remain alive for the lifetime of the selection; this keeps keyboard, mouse and Ctrl-C handling responsive. Copying uses `wl-copy` on Wayland, then `xclip` or `xsel` on X11; if no system helper succeeds, Aviary sends an OSC 52 request through the UI thread. That fallback depends on terminal and mux support and cannot confirm clipboard contents.

## Unified decision queue and durable deferral events (2026-11-10)

The new `decision_queue` operation and terminal show all unanswered decisions in one queue, sorted by effective importance and an independent persistent order. Initial order is FIFO; `defer_decision` moves a decision to the tail of its importance group and atomically records a retained event for its requester's routing label. The legacy deferred flag is preserved and legacy operations remain available for existing clients; they do not provide the new notification semantics. Existing records are indexed on first startup without rewriting request payloads or retry keys. Identical defer or swap action retries reuse a deployment-scoped identity. A same-importance swap checks both listed versions and rejects stale or answered requests. Priority edits and legacy deferred-flag changes advance the version. The requesting `wait` command returns a deferral event ID and can resume with `--after-event`; answers take precedence. Labels do not authenticate.

The `NEW (R)` indicator has been replaced by an automatically expiring arrival notification, which preserves the current draft. The former separate deferred-queue keybinding is removed. Queue pages remain separate snapshots, and arrival metadata is read separately from the page. At this increment notification delivery still used polling; the event-driven change below supersedes it.

## Event-driven change hints (2026-11-10)

Connected clients may subscribe to generic changes over a dedicated DEALER socket. A direct client must use a fresh connection exclusively for subscription: the service accepts subscription only as its first request and silently discards later inbound messages on that subscriber connection. A rejected subscription must be retried on a new connection. This keeps the per-peer outbound queue limited to the initial acknowledgment and change hints, as required by coalescing. The service emits a hint only after a successful operation, keeps at most 256 subscriptions, uses a bounded per-peer send queue, and coalesces hints when that queue is full. Hints are not durable acceptance or a durable cursor. Every new subscription triggers a durable-state read, and the terminal rereads after hints and on reconnect. Failed reads remain visible and can be retried with `R`; a failed connection is retried after a delay without periodic state reads. The CLI decision and message waiters use the same hint path and retain their existing behavior of exiting on a connection or service error. `aviary watch` exposes connection and change hints to agents; its revision is local to that process. Direct external SQLite writes do not generate hints and are not the normal service interface. A silent network partition can delay disconnection detection; no latency bound or total process-memory bound is claimed.

The terminal input uses Crossterm's asynchronous event stream. The previous 100 ms input loop, 500 ms queue and waiter reads, and status-expiry checks have been removed; the notification expiry and reconnect delays use timers for those specific events.

## Retained-message search API (2026-11-11)

The first V1-25 increment searches retained messages, including replies, by literal substring in body, sender, context or activity. SQLite lowercasing supplies ASCII-only case folding; other characters match literally. A query is nonblank and limited to 256 Unicode scalar values. Results are ordered by message ID and use an exclusive ID cursor, with at most 25 results and 160-character sender, body and context previews. A result can be opened through existing message history. Pages are separate snapshots: new later messages can appear while browsing. The search scans retained records and has no latency bound; it inherits the trusted-network, no-authentication boundary. Terminal search and operator navigation remain unimplemented.

## Terminal message search (2026-11-11)

`/` opens retained-message search without leaving the terminal. The operator enters a query, selects a bounded result, pages with `n`/`p`, and opens its message history with Enter. `e` edits the query; errors remain visible and `R` retries. The selected message is ordered first in the messages section of history using an optional `root_first` operation field; without that field history retains its existing ID order. Returning from history retains the search results and selection. Matching, cursor, privacy and snapshot limits are as stated in the API decision above. Search covers messages and replies, not decisions or completion notices.

## Operator overview (2026-11-11)

The `v` overview displays counts of unanswered decisions, all retained messages addressed to the `operator` routing label, and undismissed completion notices. Messages have no read state, so the UI explicitly describes them as retained and includes previously read items. A single SQLite statement reads all three counts in one snapshot, independent of list pagination. Change hints request a new snapshot, coalescing while a read is in flight; reconnect also triggers a read. The view shows loading while a newer read is pending and unavailable on failed reads or a disconnected subscription. The snapshot can become outdated between commits and the next change hint, and silent partitions have no bounded detection time. No unread or authorization semantics are implied.

## Local automatic startup (2026-11-11)

The current-directory paths in this historical decision are superseded by the P-15.1 per-user path decision below; the service identity and lifecycle constraints remain applicable.

`aviary tui` uses `aviary.sqlite` in the current directory and `127.0.0.1:7432`. An explicit `--local-address` selects an IPv4 loopback port for the same database; a positional address is connect-only. A local service reports its protocol, canonical database path and PID. The terminal rejects an incompatible, unidentifiable or different-database listener. If absent, it launches the same executable as an independent service and waits for its readiness pipe; the listener is acquired before opening storage so a losing concurrent launch cannot initialize a different database. Logs append to `aviary-service.log`, created with mode 0600 subject to umask; existing file permissions are unchanged. The child survives terminal exit. A startup timeout is an unknown outcome and may leave a service starting; inspect the endpoint and log before retrying. The identity response is not authentication and any process able to connect remains trusted. Stop the service with SIGTERM after inspecting the current `service_info` PID. This replaces the earlier startup decision; status/stop commands, non-Linux and broader platform validation remain open.

## Managed service terminal separation (2026-11-11)

The automatic startup child creates its own POSIX session before executing the service, with terminal input detached and output directed to the readiness pipe and service log. This keeps a controlling-terminal hangup from terminating it along with the TUI. Failure to create a session fails startup; this is process-lifecycle isolation, not a security boundary.

## History reading position on resize (2026-11-11)

History now keeps a scalar text anchor for its current bounded page, remapping it to the corresponding wrapped line when the terminal width changes. Explicit scrolling updates the anchor; page or section transitions reset it. As with other history navigation, pages are separate snapshots and concurrent changes can shift their contents. Terminal-specific Unicode widths and all resize combinations are not guaranteed by the local test.

## Queue swap with new arrivals (2026-11-11)

Swap versions protect the two identified records and their positions, not a version of the whole queue. A newly inserted equal-priority decision appends without changing the existing two versions; swapping those unchanged records remains valid and leaves the new record in its position. Deferral, priority changes, another swap or answering an identified record invalidate its listed version or availability. These operations and durable event creation remain serialized by the current service request loop and SQLite transactions.

## Suspending custom answers (2026-11-11)

Ctrl-O suspends an inline custom answer and allows navigation; Ctrl-O from a queue view or decision detail restores the exact text and original request, then asynchronously refreshes its original queue page. If the request is missing from that page, its saved display and draft remain visible with a warning; any explicit answer still targets the original ID and is subject to service validation. Only one custom answer can be suspended, and another custom editor is blocked until it is resumed. This is an in-memory draft and is lost when the terminal exits; it does not make decision submissions idempotent or automatically retry unknown outcomes.

## One service per database file (2026-11-11; revised 2026-11-17)

Aviary V1 is centered on one service. Two service processes sharing a SQLite database have separate subscriber sets: a local experiment showed that a commit through one process did not notify a subscriber of the other. The service acquires a nonblocking exclusive advisory `flock` on a sidecar next to the canonical database path before SQLite opens the database, and holds it for the service lifetime. Canonicalization makes symlink aliases share the lock; databases with multiple hard links are refused because independent names would undermine the one-file ownership boundary. The listener is still acquired first; failed startup releases it. New sidecars are created without truncation with mode 0600 subject to umask; existing permissions are not changed. The lock is released on process exit, including a local process kill. This is not authentication, a guarantee against external SQLite writers or file replacement, or evidence for network filesystems and untested POSIX platforms; external writes also do not generate change hints.

On orderly guard release, the service explicitly unlocks the sidecar before closing it. A concurrently forked child may briefly inherit the same open file description before close-on-exec; explicit unlock prevents that inherited descriptor from prolonging a normally released lock. Abrupt process termination does not run the guard, so an inherited descriptor could still delay release until the child closes or executes.

## Versioned SQLite initialization (2026-11-17)

Schema creation, decision retry-key backfill, and queue-index backfill are applied in one `BEGIN IMMEDIATE` transaction when `PRAGMA user_version` is below the supported schema version. Successful migration advances the version in that transaction; a failed migration leaves both the prior schema and version intact. Existing rows and queue positions are preserved, and missing legacy queue positions are appended after existing positions. A database with a newer schema version is rejected instead of opened with an older binary. Future schema changes must add a versioned migration and preserve this all-or-nothing boundary.

## Bounded local startup (2026-11-17)

Automatic local service startup uses one 15-second deadline across endpoint probing, child readiness, and service identity verification. Service identity verification also retains a five-second maximum, further limited by the remaining shared deadline. Timing out does not prove that the detached child failed or stopped; the endpoint and service log remain the recovery evidence. The deadline bounds the caller's startup wait, not child lifetime or work already accepted by the operating system.

## Selected option wrapping (2026-11-17)

The split-pane decision detail keeps selected-option styling attached to the option's Unicode-scalar range before wrapping. Each wrapped visual row uses its scalar start anchor to decide whether it belongs to that selected option, so continuation rows stay highlighted and the following option does not. Wrapping remains grapheme-aware and measures terminal cells with `unicode-width`.

## Shared-work queue proposal (2026-11-11)

The [P-03 proposal](shared-work-queue-proposal.md) makes one-claim/manual-recovery, fencing, idempotent action receipts, bounded discovery and nondestructive coexistence concrete for review. These are proposed choices, not current behavior or an approved replacement for `all` group fan-out.

## Saturated change-hint queues (2026-11-11)

When a dedicated subscriber's outbound queue fills, the service coalesces further hints while queued hints remain. It emits one debug diagnostic per saturation episode, without logging participant identities or payloads; a later successful enqueue clears the diagnostic state. Durable state remains authoritative and other peers retain independent queues. This is not a guarantee of prompt partition detection, a latency target or a total process-memory bound.

## Terminal capability evidence (2026-11-11)

The current scheme uses terminal-controlled basic ANSI cyan for focus and selection and basic yellow for warnings, with bracketed focus and `>` selection cues independent of color. `NO_COLOR` and `TERM=dumb` suppress color emphasis. A documented [verification matrix](terminal-support.md) records the local configurations and explicitly untested platforms. During complete-workflow testing the rejection screen exposed an indexed yellow sequence; the output adapter now maps that sequence to basic yellow as well. This does not claim contrast or accessibility on every terminal.

## Retained-record search (2026-11-12)

The terminal now searches retained decisions, messages and completion notices, including answered decisions and dismissed notices. The new `search_records` operation searches decision agent, question, explanation, context, activity, options, recommendation reason and answer value; message sender, body, context and activity; and notice agent, work, result and activity. It returns bounded previews in decision, message, notice order, then ID order, with an exclusive kind-and-ID cursor. Matching and query limits remain as in the message-search decision. Search result pages are separate snapshots, and scans have no latency bound. Search results open their own kind of history with the selected root first; notice roots can also be looked up by ID. The existing `search_messages` operation remains available. Labels do not authenticate and search exposes retained records to trusted clients.

## Custom answer cursor editing

The custom-answer editor tracks its cursor in Unicode grapheme clusters, so left/right, insertion, backspace and delete do not split a combining sequence or emoji cluster. Home and End move to the line boundaries. The cursor remains part of a suspended custom draft when temporarily navigating elsewhere. Enter still submits the exact nonempty draft; Esc retains its existing cancel behavior.

## Managed projects (2026-11-17)

Projects are explicit service records identified by a caller-chosen stable string ID, independent of agent/workspace identity and distinct from the existing activity correlation field. V1 status values are `in_progress`, `blocked` and `completed`; default priority is 0–5. Existing decisions can be associated or disassociated explicitly. Their effective priority is decision override, then associated project's default, then the request's submitted importance; changing a project default therefore reprioritizes only decisions without explicit overrides. Completion is descriptive project status and does not answer or archive decisions. New operations and optional queue response metadata preserve existing decision payloads and operations. Schema v2 adds project and association tables transactionally; existing records remain unassociated.

Project writes and the associated decision-queue version updates commit in one SQLite transaction. If either write fails, neither change is acknowledged or retained; a failed update cannot leave an inherited priority changed under an old queue version.

## Terminal project overview (2026-11-17)

The existing `v` overview remains the entry point; `p` opens its in-flight projects subview and `p` returns to counts. The list excludes completed projects, shows each active project's ID, status and default priority, and shows the selected description and associated decision count. Keyboard selection and existing change-hint refresh are reused. Create/update/association management stays available through documented API/CLI operations; decision queue navigation and priority controls are unchanged.

## Accumulated operator feedback and integration handoffs (2026-11-18; open)

The new stories and candidate requirements in [user stories](user-stories.md) and [requirements](requirements.md) capture operator notes and both handoffs. None asserts implementation or acceptance.

- **Terminal text and layout:** review a block cursor, Ctrl-A/Ctrl-E, multiline editing, paste behavior, no-confirmation draft discard, wrapping, and a possible line-length policy. Preserve ordinary terminal and tmux workflows. Markdown rendering, a table-like property layout, exact timestamp format and fixed line limits are undecided; validate readability before selecting a renderer.
- **Decision defaults:** first option should embody the recommendation when one is supplied; the custom-answer editor should submit only entered text. This proposal complements SYS-008 and is not permission to submit automatically. Improve agent-skill advice on priorities and options, but choose the importance scale, urgency/importance mapping and external ticket/dependency mapping before claiming a policy.
- **Notices and commands:** the question “should inbox go away?” and the proposal to make command requests decisions remain unresolved. Keep notices separate from decisions for now. Dismissing a notice is not answering a decision. Do not execute agent-supplied commands as part of this documentation change; authority, preview, sandbox, confirmation and failure semantics require a separate design.
- **Content rendering and arrival speed:** the reported green text after `>` is unreplicated and its cause unknown. Preserve it as a defect report. Existing change hints do not define a response-time target; agree a measurable commit-to-awareness bound before evaluating a monitoring shell or changing transport behavior.
- **Handoff 19 (Firstmate-owned):** observed wake prompts told a read-only session to drain a queue owned by another session. The named Stop hook, turn-end guard and supervision paths are places to investigate, not established causes. Aviary cannot resolve the behavior alone; verify it in Firstmate with the session-lock ownership state and actual emitted prompt.
- **Handoff 20 (coordinated protocol change):** Aviary accepts a nonempty `reason` without a recommendation and displays it as agent context; with a recommendation, the reason remains required as its rationale. Service, CLI, terminal and portable skill now share this contract. Firstmate outbox validation is a separate change and remains outside this repository task; verify that staging rejects malformed requests before writing them.

These proposals are tracked by P-09 in [tickets](tickets.md), with T-083–T-093 in [verification](verification.md). Acceptance remains open pending product review and, for Firstmate-owned behavior, evidence in that repository.

Historical P-09.6 choice (superseded for `all` by the startup decision below): retain explicit provisioning of `all` using `create_channel` with `operator` and the intended participant labels. Repeating identical membership is idempotent; a conflicting membership is rejected without modification. The portable skill includes a setup example. Group delivery is fan-out to other members, while shared work is separate. This resolves the local engineering choice without automatic enrollment or migration; representative operator review remains open.

The earlier automatic-enrollment proposal conflicts with immutable membership; the P-09.6 choice above records the selected behavior for US-091/SYS-084. Paste quality is explicitly low priority because it works today; improve it only after core editing and interaction issues are addressed. For command-request interactions, the recorded candidate alternatives are a decision option confirming “I ran it,” a dismissal option that notifies the requester, or Aviary executing the command on acceptance; no alternative is selected.

## Decision 16: distinct shared work and group fan-out (2026-11-18)

Support both group fan-out and single-claim shared work as separate constructs. The existing channel/message model, including `all`, remains unchanged. Shared work uses its own durable records and protocol operations; it does not require a connected agent at submission. One claimant owns an item at a time. Claims survive service restart and are fenced by a persistent generation. Owners explicitly release; an operator may explicitly recover a stranded claim. There is no automatic expiry, heartbeat reclamation or reassignment. Resolution requires the current owner and generation, an action identity and a result; resolved records remain retrievable while disappearing from the active list. Failed work remains active until released or resolved. Agents use the CLI call interface for discovery and claim lifecycle. The terminal offers `w` to explicitly compose shared work; existing `m` remains the group fan-out composer.

The implementation uses an additive schema migration and distinct protocol operations. It never rewrites existing channel or message data. Retries reuse the same action identity and payload; conflicting identity reuse is rejected. Local process restart and stale-generation behavior are covered by `shared_work_claim_recovery_and_group_coexistence`; this does not prove OS-crash/power-loss durability, remote behavior, authenticated ownership or exactly-once external effects. Active list uses 100-record offset pages that are independent snapshots.

## Story review and release priorities (2026-12-02)

The operator approved the story scope in the [catalog](user-stories.md). Release assignments guide future requirements and acceptance work. The named-recipient composer and blocking participant message wait are the first V1 slice. The composer keeps `all` as its default, with a visible named-recipient choice when the operator opts in. Shared-work claims remain distinct from message delivery. The deployment chooses single or multiple claimants, and recovery must work under that policy. Decision 16 records the current single-claim implementation.

The selected queue behavior is one pending list, with a deferral moving the item to the end of its current priority group and notifying the requester. Highest effective priority comes first. Within a priority group, FIFO is the default and explicit swaps or deferrals can change it. Browse continuously over bounded background reads, retaining context on refresh and surfacing read failures where they occur. See the [workflow decisions](user-stories.md#workflow-decisions) for details.

Prioritize in-flight visibility in V1. Explore a work-first extension of the existing overview to surface blocked work, stale updates and missing status. Defer dictation, operator-facing message receipts, linked decision supersession, standing approvals, listener feedback and notice-dismissal feedback to V2. Retire US-112 and US-114. Keep command or dialog details optional in US-111.

For initial SYS-128 recovery, an agent can retain its notice ID and read its
notice-rooted `history_page` outcomes with `root_first:true`, then verify the
returned ID. The stored dismissal flag is not an action-completion receipt.
This read does not provide a notification. Agent workflow and broader
acceptance remain open.

Aviary integrations use a harness-neutral contract and portable guidance. US-089 and US-090 are historical reports retired from the product story catalog. The related Firstmate references and T-092 record the earlier investigation scope. The underlying Aviary protocol behavior in US-088 remains in V1.

## Open baseline decisions

### Multiple shared-work claims (2026-12-02)

The deployment policy defaults to `single`; an explicit setting can select `multiple` for subsequent submissions. Each item snapshots its policy atomically, so changing the setting does not reinterpret existing items or their active claims. Legacy items remain single. The existing single-claim operations and generation fencing remain intact. Multiple-mode claims use a per-item monotonic generation and a retained claim ledger; one participant may have at most one active or completed claim on an item. An identical action retry returns its original receipt, with claim retries additionally reporting whether the claim is still active.

In multiple mode the first completion closes enrollment. Each active claimant may complete with a retained result, release, or be explicitly recovered by participant and generation. Once there are no active claims and at least one completed claim, the item resolves once; a release or recovery can satisfy this final condition. If all claims leave before any completion, the item becomes available. Recovery fences only the targeted generation; it does not cancel a worker or its external effects. The legacy untargeted `recover_work` is rejected for multiple mode. This is the engineering proposal implemented for local exercise; operator review of partial completion and recovery scenarios remains open.

### Linked operator follow-ups (2026-12-02)

The `f` action on a decision or completion notice opens an instruction-style draft addressed to that item's retained agent label, with its source and destination visible before confirmation. The recipient is fixed for this draft. `send_followup` checks the source and its agent, and requires the immutable `all` channel to include both the operator and that agent; it never substitutes a group target. The message, source link and identity record commit together. Identical retries return the original message ID, and the link is retrievable with `get_followup` or source/message-root history. A follow-up does not answer or supersede a decision. Labels are routing information, not authentication.

### Atomic message handling (2026-12-02)

`handle_message` records one handling action per original-message recipient and, optionally, a reply to the original sender in the same transaction as the handled state and global retry key. An identical retry returns its original receipt; changed identity reuse or a second handling action for the same recipient is rejected. Group recipients can each reply independently. A direct request expecting a response also records the existing response link, preserving `get_message_response` and rejecting a second response. A group or non-request reply is linked through its handling record and appears in message-root history. Existing standalone state and reply operations remain available and do not implicitly perform each other's effects. The service cannot roll back external side effects performed by the agent, and participant labels do not authenticate.

### Recipient message state (2026-12-02)

An addressed recipient begins with implicit `unread` state. `set_message_state` monotonically advances that recipient to `read` or `handled`; direct unread-to-handled is permitted, repeats are idempotent, and an old read retry cannot undo handled. Each update commits before acknowledgement and cannot modify another recipient's state. `message_state` retrieves the effective state, and `pending_inbox_page` provides non-destructive unhandled discovery for a replacement session. Offset pages are separate snapshots and must be restarted when they change. Legacy inbox operations and retained messages are unchanged, and upgraded existing recipient records begin unread. Labels are routing data, not authentication. Atomic handling with an optional reply is specified separately above.

### Project freshness prototype (2026-12-02)

The terminal provisionally classifies a project report as stale at an age greater than or equal to the configurable `--stale-after` threshold, with a default of 3600 seconds. It compares the report's service-recorded Unix seconds to the terminal's wall clock. A missing report, unavailable clock, or future timestamp is unknown. Blocked remains an independent project state, and a fresh report is not a health judgment. Only `report_project_work` supplies the meaningful update used here; changing priority or state does not reset it, and replaying an old report cannot make it recent. The project view redraws as time passes without periodic service reads. This is a configurable prototype, not an operator-approved threshold; clock synchronization, non-project work and representative review remain open.

### Project work reports (2026-12-02)

The existing managed project is the first work record in the in-flight prototype. A `report_project_work` action retains an explicit, nonempty set of owner labels and a meaningful update, with an independent identity and service-assigned timestamp; identical retries return the original report without moving it ahead of later reports. Existing project state remains managed through `update_project`. The project view shows the latest report, missing owners or update as unknown, and the lowest-ID linked decision that is still pending. Completed projects leave the in-flight list. Project status changes or priority edits do not count as a work report. This prototype does not yet aggregate work that is not represented by a project, and it does not define a stale threshold. These choices need realistic operator review under P-13.

### Agent status reports (2026-12-02)

`report_agent_status` records an immutable, individually identified self-report in the same durable transaction as its retry key. A retry returns the original report and time without superseding later reports; changed reuse of an identity is rejected. The service records wall-clock Unix seconds, while report ID orders updates even when timestamps tie. The `agent_status_page` view includes channel member labels (excluding the operator label), decision requester labels, status reporting labels, and owners named in project, shared and independent work reports, with null status and time when no report exists. A label is not proof of a running agent, and neither a report nor its age establishes health or connectivity. The overview's `a` view displays these records and supports scrolling and pages. Offset pages are independent snapshots and may shift as known labels change. This implements the status-report portion of P-13; definitions of meaningful work updates and stale thresholds remain open.

### Named instruction recipient (2026-12-02)

Each instruction starts with group `all` selected. Ctrl-T opens a recipient editor; Enter selects a nonempty participant label, Ctrl-D selects the group, and Escape cancels the edit. Named destinations are abbreviated in the composer so the draft remains visible; Ctrl-R opens the complete escaped recipient in pages and Esc returns without sending. The displayed destination is included in the explicit send confirmation. The existing `all` channel membership validation rejects an unknown label; no fallback is performed. Once a send is rejected or unconfirmed, its destination and payload remain locked with the same identity for a deliberate retry. This is routing on a trusted network, not authorization.

### Participant message position (initial implementation)

The `inbox_next` operation uses an exclusive nonnegative message ID and a participant label to select one retained recipient snapshot in ascending ID order. The position belongs to that participant and service database, and clients persist it only after processing. Reusing a position deliberately replays the same message. The blocking CLI reconciles durable state on initial read and after subscription connection or hints; hints carry no delivery guarantee. A disconnection ends the wait so a caller can restart from its saved position. The operation is additive: older clients retain their existing inbox operations, and the service must be upgraded before this client. This position covers messages only; decision and answer recovery and complete startup guidance remain open under P-10.4. Retention currently has no message deletion operation; changing retention requires a separate cursor-expiry contract.

The P-14.2 count uses a dedicated `decision_count` read, counting all unanswered decisions including deferred ones. Inbox and Notices display unavailable on read failure or disconnection and require a fresh count after reconnect. This additive operation requires upgrading the service before the terminal; older services cannot supply the count.

For P-14.1, schema 10 stores service wall-clock Unix seconds when a decision or notice is first committed; retries retain that time. Earlier records have unknown receipt times rather than an invented migration time. The terminal displays receipt time as a space-separated date and time with the local offset for that instant, falling back to UTC, and elapsed time in human units. Missing or unrepresentable receipt times and missing, future or unavailable clock values for age are unknown. It redraws while the queue is visible without changing ordering. Clock synchronization and representative review remain open. The service must be upgraded before the client to supply these fields; schema 10 cannot be opened by older services.

The P-14.3 navigation uses `i` and `n` in any primary queue to switch to Inbox or Notices; pressing the shortcut for the current view returns to Decisions. `m` opens or resumes an instruction composer from any primary queue. Active composer and custom-answer text consume these characters as text.

The P-14.4 notice contract accepts an optional integer priority from 0 to 5, matching the decision importance range. Missing means unspecified, not zero. The value is part of the immutable retry payload. Old payloads omit the field and retain the same serialized retry identity. Upgrade the service and terminal together before sending the new field: an older terminal rejects notice payloads with unknown fields. P-16.4 subsequently orders the notice view by this priority.
The P-14.5 decision contract accepts an optional nonempty `action_detail` string. The exact submitted string is stored and participates in retry comparison; omission keeps the prior serialized shape. The terminal labels its display as escaped, representing control characters and backslashes visibly while preserving the original string for protocol retrieval. It is searchable, and neither submission nor answer executes it. Upgrade service and terminal together before using the field because older versions reject unknown decision fields. Local terminal inspection passed; representative review remains open.

The P-13 extension treats shared work as a second source of in-flight work, alongside projects. `report_shared_work` explicitly records a nonempty owner list, `in_progress` or `blocked` state, meaningful update, optional decision link and service time under a stable report identity. It does not infer health, owners or progress from claims, and labels do not authenticate reporters. Identical retries return the original report even after newer reports or resolution; new reports require unresolved work. `shared_work_reports_page` returns unresolved items with their latest report and shows a linked decision only while unanswered; absent reports remain unknown. Each bounded page is an independent snapshot. In the overview, `s` shows reports and applies the same provisional stale threshold as projects; `n`/`b` traverse pages. Schema 11 is required and older services cannot reopen the migrated database. Cross-machine behavior and representative review remain open.

The P-13 independent-work reporting covers reported work that is neither a project nor a shared-queue item. `report_independent_work` records a stable work key, description, meaningful update and optional owners, state and linked decision under a separate retry identity. Omitted owners or state remain unknown; `completed` removes the latest work from the active view, while a later new report can explicitly reopen it. Retrying an older report does not supersede a newer one. In the overview, `i` opens bounded independent-work pages using the same provisional freshness threshold; work keys are labels, not authentication. Schema 12 is required. Representative operator acceptance, remote and OS-crash verification remain open.

For P-15.2 the compiled CLI embeds its matching portable skill and operation reference. `aviary skill` prints the skill, and `aviary skill --reference` prints the reference; neither requires a source checkout. The installed skill points to that reference command. Installed examples passed locally; broader platform packaging remains open.

For P-15.1 the default local database is `$XDG_DATA_HOME/aviary/aviary.sqlite` (falling back to `$HOME/.local/share/aviary/aviary.sqlite`) and the detached service log is `$XDG_STATE_HOME/aviary/service.log` (falling back to `$HOME/.local/state/aviary/service.log`). Relative base paths are rejected. Default startup refuses when the current directory contains a legacy database or SQLite sidecar, whether or not the per-user database already exists. It never silently copies, overwrites, merges or selects among legacy data. Explicit database paths continue to work. A documented, offline SQLite backup can populate a missing per-user store, retaining the source; legacy files must then be moved deliberately before default startup. Only the current directory can be checked automatically, so operators must account for stores elsewhere. Platform and live upgrade verification remain open.

| Decision to close | Review owner and evidence needed | Gates |
|---|---|---|
| Message resume position, eligible decision and answer events, retention and duplicate handling | Engineering proposes a versioned recipient/cursor contract and demonstrates the start/reconnect race and the older-client path. | P-10, SYS-087–089 |
| Multi-claim completion, recovery authority and policy changes with active claims | Engineering proposes the state transitions and compatibility behavior. The operator reviews scenarios for partial completion and recovery. | P-12, SYS-093–096, SYS-135 |
| Meaningful updates and stale-work threshold | Operator and engineering review the work overview prototype with realistic blocked, quiet and missing-status cases. | P-13, SYS-097–099 |
| Default data paths and legacy state selection | Engineering reviews supported platform conventions and proves data preservation in upgrade fixtures. | P-15, SYS-104–106 |
| Update latency, capacity, payload and retention bounds | Engineering records representative workload and baseline measurements. The operator agrees acceptance bounds and the test profile. | SYS-039, SYS-081, V1 acceptance |
| Supported POSIX and terminal matrix and representative workflow success criteria | Operator and engineering agree environments and exercise the validation scenarios. Record actual trusted second-machine and crash-recovery evidence separately. | V1-19, V1-22, V1-23, V1 release |

The stakeholder approved the consolidated requirements and architecture direction. Resolve the open parameters and design details before their dependent work, then collect verification and operator validation evidence for V1 release. Review deviations explicitly against the affected requirement IDs. Preserve original local evidence with its setup and limitations.

## External-editor release decision

Opening substantial drafts in a configured external editor such as Vim is V3 (US-071, SYS-121, L-18). Built-in draft editing, the Aviary TUI and its existing terminal support retain their assigned releases.

## Multiline draft input (2026-12-03)

The terminal requests bracketed paste and inserts paste events as text in instruction, shared-work, follow-up, reply and custom-answer drafts; paste never triggers submission, and locked unconfirmed drafts reject edits. Ctrl-N inserts a newline; in the main composer and custom answers Home/Ctrl-A and End/Ctrl-E move within the current line. Compact draft previews show newlines as `↵`; the submitted content retains them. This safety property requires a terminal that sends bracketed paste; an unbracketed stream is indistinguishable from typed keys. Block cursor, selection/replacement, remaining editable fields and broader terminal support remain open under P-09.1.

## Decision paragraph rendering (2026-12-03)

Decision question, explanation, context, recommendation rationale and suggested-answer details retain supplied line feeds in the main detail pane and expanded detail pages. Other control characters remain neutralized; list summaries remain single-line. The interface treats Markdown syntax literally. Answer following uses the selected answer's range rather than matching a `>` at the beginning of arbitrary supplied text. Local resize and rendering checks do not establish readability in every terminal or representative-operator acceptance.

## Literal content styling (2026-12-03)

The main detail renderer styles selected answers by their recorded range, not by a leading `>` in displayed text. Generic mixed-content pages use plain text instead of inferring styles from words or prefixes, because their lines can come from untrusted request content. Structural labels and non-color selection markers remain visible. This fixes a locally reproduced style misclassification; it does not establish the cause of the separately reported original terminal issue.

## Instruction draft Unicode editing (2026-12-03)

The instruction, shared-work and follow-up editor tracks its insertion point in grapheme clusters, matching the custom-answer editor. Left/right, Backspace and Delete operate on whole clusters; insertion and bracketed paste retain their exact text. The caret uses terminal-cell width rather than scalar count for its horizontal position. This does not establish block-cursor support or full Unicode behavior on every terminal.

## Primary editor cursor (2026-12-03)

The terminal requests a steady block cursor and shows it at the instruction/shared-work/follow-up insertion point and the visible custom-answer insertion point. The existing caret and underscore remain as fallback cues. The cursor hides outside those editors and while a submission is in progress; ordinary exit and handled signals request the terminal's default cursor shape. If composer header lines wrap or the insertion point is outside the visible pane, the fallback cue remains instead of guessing a cursor position. Terminal support for the cursor-shape escape and the other editable fields remains to be verified.

## Primary editor selection (2026-12-03)

Shift with Left/Right or Home/End extends a visible selection in instruction, shared-work, follow-up and custom-answer drafts. Selection boundaries follow grapheme clusters; typing and bracketed paste replace the selection, while Backspace/Delete remove it. Unshifted arrows collapse a selection to the corresponding edge. Suspended drafts retain their selection with their original target; an unconfirmed instruction remains locked against content edits. Terminal support for shifted keys and selection in other fields remain open.

## Reply editor controls (2026-12-03)

Reply identity and text fields use the same grapheme-aware navigation, selection and block-cursor presentation as instruction drafts. Ctrl-N inserts a newline in the reply body; the review represents it with `↵` before explicit confirmation. The existing review stage retains the exact reply and identity for an unchanged retry after an unconfirmed result. Selection and cursor support in recipient, search and history lookup fields remain open.

## Recipient editor controls (2026-12-03)

The named-recipient editor has an independent grapheme-aware cursor and selection. Typing and control-filtered paste replace the selection; Enter chooses the nonempty name, Ctrl-D chooses the group, and Escape discards recipient edits. Opening and cancelling the editor preserve the instruction body and its own cursor/selection. A recipient remains a routing label, and the service validates it against immutable `all` membership. Search and history lookup editing remain open.

## Search and history lookup editing (2026-12-03)

Search and numeric history lookup use grapheme-aware movement, Shift-selection, replacement and block cursors. Search accepts up to 256 Unicode scalars, including when replacing a selection at the limit; control characters are filtered from paste. History lookup accepts digits only and validates a positive ID before opening. Editing a search after viewing results places its cursor at the end of the existing query. The input changes do not alter search or history data. Representative terminal support remains open.

## Per-recipient receipt read (2026-12-03)

The additive `message_receipts_page` operation reads the retained acceptance-time recipient snapshot and its recorded state, ordered by participant in pages of at most 100 and bounded response bytes. `unacknowledged` means no read or handled state was recorded; it does not imply a listener, delivery failure or neglect. Each page and its audience count are read in one SQLite snapshot, while pages traversed at different times can show state changes. Identical message retries and existing records are unchanged. Upgrade the service before clients use this operation. Terminal presentation, listener evidence and representative operator review remain open under L-20.1/L-20.2.

## Recipient history view (2026-12-03)

Message history offers a fourth section for the accepted audience and recorded per-recipient state. The view labels `unacknowledged` as no recorded state; it does not assert non-delivery or neglect. `[` and `]` traverse bounded pages, `R` rereads the current page, and an unavailable read is displayed explicitly. Pages are separate snapshots, so recorded states may change between them. Message history can be opened by ID or from search/inbox. The service must support `message_receipts_page`. Operator review, cross-machine and OS-crash evidence remain open.

## Message audience feedback (2026-12-03)

`send_message` acknowledgment now includes the count of recipients in the committed snapshot and `listener_presence: "unknown"`; an identical retry obtains its count from the stored snapshot. The terminal displays the count only when a valid acknowledgment arrives and treats missing metadata from an older service as unknown. It never infers a participant listener from generic subscribers, message acceptance or recorded reads. There is no participant-specific presence source yet, so known presence and T-136 remain open. The acknowledgment fields are additive; coordinate clients with strict response schemas. Follow-up and reply acknowledgments have not gained audience feedback.

## Operator feedback design choices and open questions (2026-12-04)

Use aligned, table-like properties where they improve scanning; use terminal-scheme-aware emphasis with non-color cues. The actual recommended answer is distinguished in the choices, with its rationale retained and no redundant recommendation property; a fallback first selection is not a recommendation. Receipt times use a space-separated ISO 8601-style date/time, local offset when detectable and UTC otherwise; unknown remains unknown. Durations use human units. Exact layout and accessible emphasis require operator review.

Notice priority is primary, with agent reordering confined to equal-priority groups, consistent with decisions. List wrap applies to selection, not text editing or scrolling; reconcile the requested h/up and l/down bindings with existing j/k and any horizontal-navigation bindings before changing keys.

For P-16.4, use numeric priorities from 5 down to 0, followed by a distinct
unspecified group; missing is not silently converted to a numeric priority.
Within each group, use original notice ID order until an explicit swap. A swap
names two distinct, open notices in the same group and includes both observed
ordering revisions and a stable submission identity. In one transaction, check
the identity and payload, validate both revisions and eligibility, exchange
their durable position keys, increment both revisions, and commit the retry
record before acknowledging. An identical retry returns the original result;
a conflicting identity or stale, dismissed, missing, or differently prioritized
target is rejected without changing order. New notices take a position after
existing notices in their group. Dismissal removes a notice from the open view
without deleting its retained record. The migration must assign positions in
existing ID order and preserve all payloads and retry identities. Expose the
ordering revisions needed for swaps to agents; document separate page snapshots
and preserve legacy readers and history semantics. Test simultaneous swaps,
insertion, dismissal and lost acknowledgments, including rollback and restart.

Build identity should identify both actual client and running service, with an explicit unknown revision when unavailable. Investigate automatic replacement only for a positively identified local service: process ownership, version comparison, remote endpoints, schema compatibility, connected agents, in-flight acknowledgments, restart failure and recovery need design and evidence. Do not assume a mismatch means a compatible upgrade or authorize a restart from this request. Agent guidance names actors explicitly in newly authored decision questions and choices, including recommendations and custom-response examples; preserve submitted content verbatim rather than rewriting it.

## List wrap increment (2026-12-05)

Decision choices wrap between the recommendation-first first choice and the
custom-answer last choice; moving selection never submits. The unpaged active
project list wraps between its first and last active projects. Empty project
lists retain no selected project. In focused decision, inbox and notice lists,
Up/Down wraps at both ends if the whole list fits on one page; Down at the last
item of a later page reloads the first page. Up on the first page traverses
subsequent pages to select the last item. This traversal uses independent
snapshots, stops on a change hint, error, user input, or after 1,000 pages, and
reports the interruption. User cancellation and change hints reload the first
page and invalidate in-flight responses; the cancelling input is consumed. The
same cancellation applies to bracketed paste as to key and mouse input, without
inserting the pasted text. Traversal cannot guarantee a snapshot in the presence of
unobserved concurrent changes. The grouped-requester list similarly traverses
pages and wraps, stopping after 1,000 pages or on failure, cancellation or a
change hint; stale group-page responses are rejected by their request epoch.
Search-result navigation follows the returned cursor across pages and wraps;
its bounded reverse traversal also stops on a change hint or interruption.
Search pages are independent snapshots. Shared and independent work use the
same bounded page traversal, reset the detail position when selection changes,
and cancel an in-progress traversal on input or a change hint. A request epoch
rejects old work-page responses even when a later traversal reuses the same
mode and offset. Their pages also
are independent snapshots. Full terminal verification and any remaining
navigable-list cases remain open under SYS-140. Horizontal list
navigation retains its existing behavior.

## Detail property presentation (2026-12-05)

Decision and notice metadata use a right-aligned label column and bold UI-owned
labels, retaining the colon as a non-color cue. Narrative content and choices
continue to wrap in the existing detail pane; supplied text is never used to
determine which spans receive label emphasis. The design does not claim
physical-terminal or representative-operator acceptance.

## Readable decision prose (operator decisions #54 and message #218)

In the Decisions pane, display long or multiline explanation, context,
reason, and escaped action details as separate sections. Short fields can
share their heading line. Prefer whitespace boundaries for terminal word
wrapping, and split a token that exceeds the pane width at a grapheme
boundary. Keep source character offsets for the resize anchor and selected
answer styling. Use cell wrapping for the editable custom answer to match
its cursor and selection. These are presentation rules for SYS-064 and
SYS-136. Stored text and decision actions use the existing contract.

## Build identity (2026-12-05)

The executable embeds its package version and, when supplied by its builder, a
full hexadecimal source revision. An absent or invalid revision is unknown;
the build system does not infer a clean revision from a dirty checkout. The
additive `service_info` build field is reported by the running service process.
`aviary build-info` reports the client and can query a service; the overview's
`b` view shows both. Missing or unrecognized service build information is
unknown, including when an older service omits the field. These are
self-reported labels on an unauthenticated trusted connection, not executable
hashes, proof of source provenance, compatibility decisions, or authority to
restart a service. Builders supply a revision only for the exact source used.

## Local daemon replacement investigation (2026-12-05)

Do not automatically replace a running daemon using the current protocol and
startup machinery. Build labels do not establish process ownership, ordering or
storage compatibility; safe draining and rollback are also unresolved. The
[investigation](daemon-replacement-investigation.md) records the cases, the
operator-managed fallback and prerequisites for a future prototype.

## Terminal editor cursor (2026-12-05)

Use the terminal block cursor as the insertion indicator. Do not draw a second
caret below text or an underscore inside the custom answer; retain a blank cell
at an end-of-text insertion point. Cursor movement and terminal restoration remain
part of T-153, including editor paths not yet exercised locally.

## Decision authorship guidance (2026-12-05)

Guide agents to name the acting person or agent in new questions and choices,
including recommendations. Preserve submitted wording and custom answers.

## Wrapped editor header cursor (2026-12-06)

For paragraph editors, position the cursor and selection using the same
Ratatui layout as the text, including an end-of-text insertion cell. Internal
layout markers are removed before display. An input outside the viewport can
still hide its cursor; full narrow-height and editor coverage remain open
under P-16.9. Preserve the visible destination and explicit confirmation; do
not silently scroll it away.

## Detail page-key step (2026-12-06)

Page Up and Page Down in decision, inbox and notice details use the most
recently rendered detail pane's inner height rather than the total terminal
height. This keeps successive pages from skipping visible lines when narrow
layouts stack the list above the detail or when status text changes the footer.

### P-06 scoped round-robin registration candidate (2026-12-07)

The uncommitted candidate registers only PUSH and DEALER connections for
round-robin sends; ROUTER routes by identity and PULL does not send. This
prevents unused entries for those latter socket types. It does not resolve
PUSH/DEALER churn, cancellation, session replacement or subscriber fencing.
Acceptance remains open pending the normal-entry and broader P-06 verification
in [the candidate evidence](evidence/p06-router-scheduling-candidate-2026-12-07.md).

A separate P-06 fair-queue experiment uses insertion generations and removes
stale ready entries, but is not accepted: its key-only backend callbacks still
race replacement. The review patch and controlled test evidence are in
[evidence](evidence/p06-fair-queue-experiment-2026-12-07.md); session fencing
must span the queue, backend and service before integration.

A temporary writer-session experiment fences one delayed writer-failure case
and reclaims its map on normal disconnect, but its synchronous map operations
under a mutex and its unfenced receive and service paths are not accepted. See
[the experiment](evidence/p06-writer-session-experiment-2026-12-07.md).

Do not release peer-map guards by creating a fresh futures mpsc sender clone per
send: the isolated [sender-clone experiment](evidence/p06-cloned-sender-experiment-2026-12-07.md)
accepted 100 messages into an unread capacity-one queue. A shared bounded send
resource and session-fenced outcomes still need design and verification.

A standalone shared-sender experiment avoids the observed per-send sender-clone
capacity bypass, but old in-flight sends and the distinction between a busy
sender lock and a full notification queue remain unresolved. See
[the evidence](evidence/p06-shared-sender-prototype-2026-12-07.md); it is not
an adopted transport design.

A busy shared-sender lock must not be treated as an already-queued hint or a
confirmed disconnection without a verified policy: the current subscriber
loop assigns those meanings to `BufferFull` and other errors respectively.
The standalone retirement experiment remains exploratory; see
[its evidence](evidence/p06-shared-sender-prototype-2026-12-07.md).

An isolated backend experiment combines a shared bounded sender with
reference-identity checks for failed sends and writers, but remains unaccepted:
receive callbacks, successful old sends, cancellation and subscriber busy
handling are not fenced. See [the experiment](evidence/p06-shared-backend-experiment-2026-12-07.md).

The temporary P-06 receive experiment carries a session token to generic
backend EOF callbacks, but stream items, read errors and service monitoring
remain unfenced. It is not accepted; see
[the evidence](evidence/p06-receive-session-experiment-2026-12-07.md).

The experimental ROUTER can carry a session token from receive to a
session-checked enqueue; it is not adopted. The service must carry identity
through asynchronous storage work and subscriber bookkeeping, not only check at
receipt. See [the tagged-reply experiment](evidence/p06-tagged-reply-experiment-2026-12-07.md).

An isolated P-06 service experiment carries session identity through replies
and subscriber/used-peer bookkeeping. It is not adopted because busy-queue
retry and other transport/session paths remain unresolved. See
[the experiment](evidence/p06-service-session-experiment-2026-12-07.md).

An isolated candidate distinguishes a busy shared sender from a full queue and
uses one event-driven hint waiter per subscriber session. This is not adopted:
combined service retry, lifecycle, race and acceptance evidence is still
missing. See [the experiment](evidence/p06-busy-retry-experiment-2026-12-07.md).

The temporary busy-retry candidate factors notification handling into one
helper; an in-memory test exercises it after a committed mutation. This is not
adopted or live-verified. See [the combined experiment](evidence/p06-combined-busy-experiment-2026-12-07.md).

A temporary P-06 service-loop experiment uses synthetic framed peers to combine
request parsing, durable storage and a busy hint retry. It is not adopted or a
substitute for normal listener and live acceptance; see
[the evidence](evidence/p06-service-loop-experiment-2026-12-07.md).

### Linked decisions from work overview (2026-12-10)

In project, shared-work and independent-work overviews, `H` opens the selected
item's linked pending decision in the existing history view. It does
nothing when the link or current data is unavailable. Closing history returns
to the retained overview; refresh preserves the selected project by ID when it
is still present, and the existing work-page refresh preserves its selected
item within the refreshed page. Offset pages can move an item between pages,
so a refresh searches by stable identity and retains its detail position if
found. A scan that reaches the end retries once from the start because a
concurrent deletion may move the item into a page already read. Both passes
share a 1000-page bound and can be cancelled. If the scan cannot locate the
item, or a read fails or is cancelled, the old selection is retained and an
error offers retry or return; it is not silently replaced with a stale fallback.
Offset pages are not a snapshot, so repeated mutation can still leave the
selection unconfirmed. This is an initial SYS-116 path; the complete scope and
representative operator acceptance remain open.

### Custom-answer preview width (2026-12-11)

Size the custom-answer preview from the actual queue detail pane and retain
the insertion grapheme in the visible preview. Derive grapheme positions from
the original draft before rendering controls, so display substitutions do not
change the editing position. Other editor layout and acceptance remain open.

### Standalone combining marks in draft previews (2026-12-11)

Render each original draft grapheme independently. A zero-width standalone
mark receives a visible dotted-circle base in the preview; cursor and selection
columns follow that display while the underlying submitted text is unchanged.

Agent status discovery also includes authors of retained completion notices, including dismissed notices. A notice author without a status report is shown as unknown; submitting a notice does not imply current presence or health. This extends the existing known-label sources without changing stored records.

### December operator workflow follow-up

The [reconciled intake](operator-intake-2026-12-07.md#current-disposition) adds
independent V1 acceptance slices. Project priority leads the active project
view. Use stable ties and readable state and freshness text at all supported
widths. Prototype placement alongside Decisions and a compact table at wider
sizes, then review both the scan and return-to-decision tasks with an operator.
The terminal owner will resolve the layout and within-priority presentation
from that review for P-17.1. Color can reinforce the text cues.

Use the current project brief in linked decision details because the operator
needs the context when reading the request. The existing link identifies the
project. Reply uses the existing follow-up composer and its retained link.
The terminal owner will settle the label placement and shortcut with the
operator during P-17.7. A healthy view relies on automatic refresh. For
P-17.3, retain an explicit failed-read retry until an automatic recovery path
passes the partial-read and reconnect scenarios.

Remove seen-state badges from decision and notice rows and details under
P-17.6. Stored seen markers stay available for L-17. The product owner will
choose how V2 exposes new and changed records and what viewing counts as,
using the open, update and concurrent-read cases in T-129. The release
maintainer will settle dirty-tree labeling and release provenance for P-17.8
using builds from known commits plus a dirty checkout and an exported source
tree. Project upkeep follows the deployment's designated owner and the
existing portable skill guidance.

## Decision and notice seen-state presentation (2026-12-12)

For SYS-150, omit seen-state badges from decision and notice queues and the
grouped requester list. Retain seen revisions and marking operations, and keep
the existing inbox presentation. The V2 presentation for new and changed items
remains a separate open decision; badge removal does not erase retained state.

- For SYS-151, label the existing `f` linked follow-up shortcut as Reply in
  the decision and notice queue footers and help. Keep the established key and
  source-linked confirmation flow; hide the footer action while a suspended
  instruction prevents it.

The overview and terminal help explain the three work categories by their
coordination semantics: managed projects have status and priority, shared work
is claimable from a queue, and independent reports cover work outside both.
Ownership can include multiple contributors and does not define the category.

For SYS-145, `active_projects_page` returns only active projects, ordered by
priority descending then ID, in count- and byte-bounded pages. The terminal
collects these pages for its existing scrolling and selection behavior, sorts
and deduplicates them, and reports an error after 1,000 pages. Pages are
independent snapshots: concurrent changes can move or omit a record until a
later refresh. The legacy unpaged `list_projects` operation is unchanged. The
new terminal requires a service supporting the paged operation.

Project rows place numeric priority under a single column heading and reserve
space for plain status and freshness before shortening a long ID; the selected
detail shows the complete ID. Limit the visible project rows so details and
navigation remain accessible on ordinary terminal heights. Full descriptions
remain available in the details.

For SYS-149, grouped decision and resurfacing queue results carry the selected
original's project ID and up to 256 characters of its current description in
the same database snapshot. Longer descriptions receive an ellipsis. If the
extra context would exceed the response item limit, omit the description and
keep the decision; the terminal labels missing linked context unavailable. An
unassociated decision has no project property. Older services omit the new
field, so the terminal likewise treats their linked description as unavailable.

For SYS-146, the agent list shows elapsed report age in human units beside the
reported state and redraws while open. Missing reports are identified as such;
a future report time or unavailable clock yields unknown age. Report age is
not a health or connectivity indication.

For SYS-154, terminal history formats decision, message and notice records as
labeled fields, preserving multiline content and sanitizing terminal controls.
It identifies the history root, activity and message reply link where supplied;
correction and recipient sections retain their dedicated views. History pages
remain independently read sections in ID order, with an optional root first;
the service does not supply a global cross-kind chronology or every direct
source relationship in these page records.

For SYS-155, horizontal queue navigation uses the same boundary wrapping and
bounded reverse-page scan as vertical list navigation, whether the list or detail
pane has focus. Text editors retain their own cursor and character handling;
changing the selected record does not submit or dismiss it.

For SYS-152, normal Cargo builds capture the checkout HEAD and a separate
`clean`, `dirty`, or `unknown` source state. Dirty includes non-ignored
untracked files and tracked changes; the commit is then only the base, not an
exact content identity. The build script checks every Cargo build so checkout
and dirty-state changes cannot reuse stale embedded metadata. Outside a Git
checkout, or when Git cannot establish provenance, the value is unknown. This
is a build-time snapshot, not an artifact checksum or a release attestation.
The release maintainer's acceptance of dirty labeling and release provenance
remains open.

For SYS-147, overview counts, active projects, agent status and work reports
are fetched and reported independently. A failed section displays its own
error and retry path without hiding successful sections; project selection is
retained through a failed read and a return to the project view. Normal
overview footers no longer advertise routine refresh, while R remains available
to retry a failed read. The parallel reads still finish as a group before the
view updates.

For SYS-147, an open history section is invalidated on durable change hints and
reloaded on reconnect, with the current page and reading offset retained. A
failed read displays an error and allows R to retry. Independent history pages
can shift as records change; retained visual offsets do not guarantee the same
record if content before them changes.

For SYS-147, an open search reloads on change hints and reconnect. It retains
the selected kind and ID, following subsequent cursor pages when an insertion
moves that result forward, up to 1,000 pages. If the selected result cannot be
found, the view reports uncertainty and offers retry rather than silently
selecting another record. Query editing remains local and is not interrupted by
refreshes. Search pages are independent snapshots, so changes during a scan can
still make the selected result temporarily unavailable.

For SYS-153, the bundled skill includes a runnable project handoff report after
an active-project read, using caller-provided project, owner and retry identity.
It distinguishes a project report from a status or priority update and
instructs the caller to reuse the exact report after an uncertain result.

For SYS-154, message history includes the retained direct decision or notice
source of a follow-up when it fits in the bounded response. The terminal labels
that link separately from shared activity and message reply relationships.
When the optional link would exceed the frame limit, history retains the message
and `get_followup` remains the explicit source lookup. Older services omit the
field; clients must not infer a direct link from matching activity alone.

Build provenance always overrides inherited metadata variables, including when
Git is unavailable, and ignores caller-supplied Git environment redirection
when identifying the checkout. Unknown provenance therefore cannot be replaced
by an unrelated inherited revision or clean-state label.

## Explicit decision supersession (SYS-124, 2026-12-12)

The operator can explicitly send a source-linked message that supersedes one
pending decision. The message, recipient snapshot, source link, supersession
outcome and retry identity commit together; an already resolved decision rejects
the action and leaves no message. Ordinary follow-ups do not resolve decisions.
The terminal uses a separate X composer, names the selected decision and warns
that Enter sends and resolves it. Supersession is a distinct outcome, not an
answer or approval; upgraded `decision_status` and `aviary wait` return the
linked message ID. Legacy get/status calls receive an explicit error instead
of a false answer or indefinite pending state. Schema 18 rejects older services
that cannot understand the outcome; upgrade clients and service together.

## Capability declarations and discovery (SYS-130, 2026-12-12)

Participants and existing channel groups may publish explicit capability
snapshots using a fresh retry identity. The latest committed snapshot for each
kind and name is discoverable by exact, case-sensitive capability; an empty
snapshot withdraws it. A retry returns its original report and cannot replace a
newer snapshot. The service bounds fields and returns count- and byte-bounded
pages in kind/name order; separate pages are separate snapshots. A declaration
is a self-report, not authentication, authority or presence, so availability
is explicitly unknown. Schema 19 requires service upgrade before using this
operation. Known presence and richer delegation remain open.

### Structured direct delegation

Structured delegation uses existing durable direct messages and their single correlated reply. The request context and response body carry versioned JSON with a work key; capability declarations are advisory and do not establish presence. This avoids a second queue or schema migration and preserves existing peer follow-ups. Generic messages can carry similar JSON and generic replies can be unstructured, so consumers validate the response and treat sender labels as unauthenticated. A reported status does not change a separate work item. New operations require an upgraded service.

### Explicit local outbound retention

For SYS-133, a sender can stage one validated `send_message` and its service address in an owner-protected file, then explicitly send or retry that unchanged file. Publication never overwrites another file; the retained record remains after acceptance until the caller records the receipt and removes it. An error, interruption or malformed acknowledgment may leave acceptance unknown; the outbox validates the message ID and optional audience metadata before reporting acceptance. Service retry identities resolve that ambiguity when the same database is available. Staging is not delivery, a receipt is not a read, and this initial workflow does not schedule retries or provide an operator failure dashboard. Local files need appropriate protection and are not a substitute for replicated storage.

### Independent operator client reference

The first alternative operator reference uses the existing version-2 wire envelope through Python and system libzmq; it lists and inspects pending decisions and submits only explicit answers. It does not add a second server or imply authentication or a stable future protocol. Page traversal can miss concurrent shifts, and operator answers are not retry-identified. A small Tk reference adds manually refreshed decision listing, context and explicit answers using that client. After an uncertain answer it disables new submissions until a durable status check, distinguishing an answer or supersession from a pending snapshot that can still race an in-flight request. It does not cover the full terminal workflow. A complete alternative interface and compatibility policy remain future work.

### Communication visibility

`unanswered_messages_page` exposes direct reply-expecting messages with no recorded response, including operator-directed messages, using bounded ID-ordered pages. It does not infer delivery, presence, deadline or failure. `report_delivery_rejection` converts an explicitly supplied sender, recipient, original submission identity, context and rejection reason into a durable operator notice, using a separate globally unique retry identity. Quoted field encoding preserves the original values and does not require a schema migration. The report is a participant claim and an uncertain timeout is not a known rejection; notice dismissal does not resolve the original communication. The terminal Overview and graphical reference expose waiting messages, while open notices show reported failures separately. The terminal fetches waiting pages only while that view is open and shows an explicit error for older or unavailable services. Automatic failure detection, resolution tracking and operator acceptance remain open.

### Source activity and operator feedback

Source activity uses separate lifetime counts of retained messages, decisions and notices grouped by exact sender label, ordered by message count. It includes inter-agent and group messages as well as answered and dismissed records, and neither applies a threshold nor infers intent or quality. Explicit unhelpful/cleared feedback and its reason are append-only, retry-identified records; the latest revision is shown, while an old retry never replaces a newer one. Labels do not authenticate feedback authors. Schema 20 prevents older services opening the upgraded store. The terminal Overview and graphical reference expose the evidence and explicit feedback. The terminal composer locks an uncertain action for an unchanged retry; the graphical retry identity is held in memory, so cross-restart recovery requires a caller retaining the CLI identity. No automatic suppression occurs. Representative operator and remote acceptance remain open.

The source view additionally reports creation events in the trailing 24 hours, using the service clock, and orders sources by that count before the previous lifetime-message and label tie breakers. Missing or future timestamps are counted separately instead of being treated as recent. Legacy and older-service results therefore remain distinguishable from zero recent activity. The window is descriptive and does not set a threshold or infer quality.

### Per-instruction identity and channel overrides

The terminal instruction composer defaults to a generated identity and channel `all`, but allows explicit edits of each before submission. Its full escaped routing review includes the exact identity, channel and recipient, including group selection. The retained uncertain draft locks all fields and retries the identical message; editing requires discarding the uncertain action. These controls do not alter linked follow-up routing or execute the instruction, and the service still validates channel membership. Representative operator and broader terminal acceptance remain open.

### Primary navigation keybindings

The optional per-user JSON configuration maps primary navigation, history, lookup, queue filtering, retained-record search and resurfacing to distinct F1–F12 keys. The corresponding default letters are replaced in primary queue views, while subviews and text entry keep their own bindings. Queue-only mappings leave contextual commands, including inbox reply, intact. Missing configuration uses defaults; invalid, duplicate or oversized settings stop terminal startup with a diagnostic before raw mode. Configuration is read on restart, and help shows the selected keys. Broader configurable actions, terminal compatibility and representative acceptance remain open.

### Addressed reply audience feedback

Reply, operator follow-up, supersession and peer follow-up receipts report the retained message-recipient count and unknown listener presence, using the same snapshot as recipient-state reads. Retries recover the stored audience; legacy services may omit these additive fields, which clients treat as unknown. The terminal validates supplied metadata and shows the count and unknown presence for the linked messages it sends. The snapshot does not establish delivery, reading or execution. Known presence and broader acceptance remain open.

### Cross-session activity timeline

Schema 21 records a service receipt timestamp and durable insertion sequence for each new decision, message and notice in the same transaction as the record. A timeline rooted at any of these records groups the same nonempty caller-supplied activity and includes directly linked follow-ups, replies and the root peer exchange even without an activity label. It orders known receipt times chronologically, breaking equal timestamps by the stable sequence; it does not recursively traverse links from every related record. Pre-upgrade records are retained with unknown timeline time and order, displayed first without claiming a chronology. A changed wall clock may reorder later timestamps, and offset pages are independent snapshots. Schema 22 also records subsequent answers, supersessions and notice dismissals as separate events in the same transactions; pre-upgrade outcomes retain current state without a fabricated transition time. The existing creation-only response is retained unless the client opts into transitions, and the terminal requires the corresponding capability marker. Schema 23 adds correction creation and acknowledgment as separately timed events, preserving multiple corrections and the distinction between a participant acknowledgment and any action or rollback. Earlier corrections are not assigned fabricated event times. A separate opt-in and capability marker preserve the schema-22 outcome-only response; subsequent timeline additions are described below. Shared activity is not proof of causality. The terminal history view exposes the timeline on `5`. Schema 24 prevents older services opening the upgraded store. Remote and representative operator acceptance remain open.

History reads are applied only while their record, section, page and root ordering still match the active view and no newer reload is pending. This prevents an in-flight response from being rendered as a different history section when a correction submission changes the view.

The same function-key configuration also covers opening the selected decision or inbox message history and opening history lookup. Bindings are replaced only in primary queue views; history subviews and editors retain their contextual keys. Help and the inbox detail use the configured labels, and conflicts are checked across all six configurable actions.

The operator inbox offers explicit `R` read and `D` handled actions for the operator recipient using the existing monotonic recipient-state operation. They do not send a reply or change another recipient. The terminal validates the returned identity and effective state; after an uncertain outcome the same action can safely be repeated. These recipient claims are distinct from operator seen markers.

Inbox page requests may opt into the selected participant’s recipient state without changing the legacy response by default. The operator inbox displays no state recorded, read, handled or unknown; absent metadata from an older service and unavailable reads remain unknown. No recorded state does not prove the recipient failed to read. This state is independent of the operator seen marker.

The operator inbox also offers `A` to review and atomically record handling with a linked reply to the original sender. This uses the existing stable-identity `handle_message` operation, including group messages; the original `r` reply action retains its separate behavior. Unknown results retain the draft and identity for unchanged retry. The confirmation identifies both the reply and the handling action.

The retained outbox also accepts decision submissions, completion notices and linked replies, each with a stable identity and local payload validation. A reply receipt must name the original request; malformed or mismatched receipts leave acceptance unknown and the retained file intact. The same explicit retry and same-database limitations apply.

The operator inbox can switch to the existing server-filtered pending inbox with `U`. The view includes no-state and read messages, excludes handled messages, and preserves the service’s independent-page semantics. Seen-marker metadata is unavailable in this view. Unsupported or failed pending reads fail closed; switching back reloads the all-message view.

When a later unhandled inbox page becomes empty after a state change, the terminal reloads the previous page (or the first page if its navigation history is unavailable), avoiding an empty view while earlier work remains. Pages remain independent snapshots and this does not provide atomic traversal under concurrent changes.

The retained outbox accepts structured delegation requests and responses, using the same validation as the service and preserving their identities. Response receipts must identify the original request. The outbox does not establish participant presence or capability and does not retry automatically.

Ctrl-X hands active instruction, follow-up, correction, reply text or custom-answer drafts to a configured executable in `VISUAL` or `EDITOR`, passing an owner-only temporary file as its only argument. A successful UTF-8 result of at most 1 MiB replaces the draft; cancellation, failure or invalid output preserves the previous draft. Terminal input and raw mode are suspended during the editor and restored afterward. Ordinary cleanup removes the temporary file; abrupt termination may leave it behind. Editor arguments require a wrapper executable. This action does not submit.

While an external editor is running, SIGINT and SIGTERM terminate and reap the editor process, clean up the ordinary draft file and exit through terminal restoration. An uncatchable termination or machine failure can still leave the file behind; child subprocess trees and broader terminal environments are not established by the local check.

From Awaiting responses, `H` opens the selected retained message in history and returns to the selected page and item when still present. A stale or failed read cannot open a previous selection. The message may have received a response while history is open; the view reconciles on return.

For initial SYS-117 workspace navigation, a message may carry an exact `tmux-pane:<server-start>:%<pane-id>:<pane-pid>` context generated in the originating pane. `O` in the operator inbox resolves only a matching current-server, current-session pane and requires exactly one client viewing Aviary. The terminal invokes tmux without a shell, checks the target before a single client switch, and reports missing, stale or ambiguous references. It does not start an agent or authenticate the sender. Availability may change between inspection and switching; tmux pane IDs identify the final target. Other workspace types, remote tmux and representative operator acceptance remain open.

The awaiting-response view also offers `O` for the selected message’s workspace. A message may retain ordinary context alongside one `aviary-workspace=` line carrying the tmux reference; duplicate workspace lines are rejected. Exact-reference contexts remain supported.

Message-rooted history also offers `O` to open the root message’s workspace. It rereads the root before switching and requires the returned ID to match, rather than using whichever related record happens to be visible. Failed or stale reads do not navigate.

Decision context supports the same reference and explicit `O` navigation in the decision queue and decision-rooted history. History rereads and checks the root decision before following its context; navigation does not answer the decision.

For SYS-122, `AVIARY_TRANSCRIBER` names an operator-configured local executable, invoked directly without a shell or arguments. It owns audio capture and any transcription-service integration, receives the terminal on stdin and stderr, and returns UTF-8 transcript text on stdout. Ctrl-W in an editable instruction, reply or custom-answer draft runs it and inserts successful output at the cursor for review. Failed, invalid or oversized output leaves the draft unchanged; no transcription submits the draft. The adapter and its service determine recording, privacy, cancellation and connectivity behavior.

An optional reference adapter records a fixed-duration clip with ALSA and posts it to a configured multipart HTTP transcription endpoint. It requires explicit endpoint and model settings, does not follow redirects, and keeps its credentials out of terminal output. It does not prescribe a hosted service or claim compatibility with every transcription API.

On Linux the reference adapter arranges for its recorder to receive a termination signal if the adapter dies, including when the terminal is interrupted. This applies to that recorder, not arbitrary independently configured adapters or their descendants.

An optional participant-labeled inbox subscription provides connection-scoped listener evidence without changing generic watchers or durable acknowledgments. The opt-in `wait-inbox --announce-presence` uses that subscription; `listener_presence` queries return observed or unknown, never absent. An opt-in direct `send_message` can include a current `listener_observation` alongside the unchanged legacy presence field; group observations remain unknown. Observed means the service currently sees a labeled subscription, not authenticated identity, delivery, reading or action, and a partition may delay disconnect detection. Identical retries keep the same message ID but can show a different transient observation. Old services may omit the field.

Opt-in listener observations now cover group messages, operator follow-ups, supersessions, peer follow-ups and replies. The service counts distinct currently observed participant labels against the retained recipient snapshot after acceptance. Zero observations remain unknown, not absent; a failed observation lookup leaves acceptance intact and the count unavailable. Retried submissions preserve message identity but can have different transient observation counts. Older services may omit the optional fields.

The listener-observation option also covers structured delegation requests, responses and atomic handling replies. Handling evidence uses the committed reply ID and its single recipient; handling without a reply reports unknown without a count. These observations remain optional and transient, and an unavailable observation does not undo acceptance.

The pending inbox can optionally include operator seen metadata, without changing the legacy response or exposing that metadata for other participants. The terminal validates supplied revisions and supports `S` there; omitted metadata from older services remains unknown. Seen state is separate from the per-recipient read and handled state.

Schema 24 records per-recipient read and handled transitions in the same transaction as the state change, with a separate actor key so multiple recipients do not collide. Repeated or backward requests do not create events; a direct transition to handled does not invent a read event. Earlier states retain their current values without fabricated times. The new events require `include_transitions` and a separate `include_recipient_states` opt-in and capability marker; previous response shapes exclude them. They are participant claims, not independent proof of action. Schema 24 prevents older services from opening the upgraded database.

The source activity view opens an exact-label record list with Enter, using a dedicated bounded source-record operation rather than broad text matching. Results are ordered by kind and ID and expose only short previews before opening retained history. Sender previews are derived from the exact matched label using Unicode scalar values, including embedded NULs. Pages are independent snapshots. The terminal validates the echoed source and preview sender, fails closed on an older or mismatched service, and returns to the source view. Editing the query explicitly switches to ordinary broad search.

### Primary objective weighting

An operator may select one existing project as the primary objective; explicit decision-to-project association defines related work. For associated decisions without a per-decision operator importance override, effective importance is the project priority plus one, capped at five. An explicit decision override takes precedence. Clearing the objective restores inherited priority. The same effective value controls grouped and individual queues, filters, swaps and resurfacing; within a value, existing queue position rules apply. The selection remains until changed, including when the project is completed. Overview > projects shows the objective and `o` sets the selected project or clears it; when there are no active projects `o` clears the current objective. Objective changes require an expected revision and stale updates are rejected; after an unknown outcome, read current state before acting again. Changing the objective invalidates affected queue positions and updates applicable seen revisions. Schema 25 is required and older services cannot open an upgraded store. This is a local policy pending representative operator review.

The explicit outbox also retains operator follow-ups, supersession, peer follow-ups and decision corrections. Staging validates their local fields; the service still checks source state, recipient and routing when sent. Peer receipts must match the parent and corrections must match the decision; an invalid receipt leaves the file and outcome unknown. Operator follow-up receipts contain a message ID, with the source available through `get_followup`. Identical retries use the original identity and do not replace the retained file.

The outbox also retains explicit delivery-rejection reports, using the same validation as the service. A positive notice ID is required in the response before reporting acceptance; errors retain the unchanged report for retry. This does not turn an unknown original outcome into a known rejection.

Shared-work submission, claim, release, recovery and resolution actions can also be retained in the outbox. Action receipts must match the work ID; claims additionally require the participant, positive generation and a boolean current flag. Release and recovery require a released flag; resolution requires a boolean resolved flag, which can be false for a partial multiple-claim completion. Retrying a claim may return `current:false` and does not revive it.

Shared-work summary and claim-page reads provide a bounded alternative to unpaged `get_work`. Multiple-claim history is ordered by exclusive generation cursor, with each page read from one database snapshot and byte-bounded. Single-claim records expose their current active or completed claim, and explicitly mark earlier claim history incomplete. Pages across requests are not one snapshot; fenced mutations still validate the current claim.

When a notice page becomes empty after earlier notices are dismissed, the terminal retains the selected notice ID while falling back to the prior page and reselects it if present there. If it is no longer on that page, the existing last-item fallback applies. A dismissal attempted while the page is loading is not submitted and reports that the operator should retry. This does not provide a cross-page snapshot or search for an item that moved to another page.

Agent status and project, shared and independent work reports can be retained in the outbox. The receipt must identify the accepted report and match its supplied target and fields. Reports become latest in acceptance order, so callers must order previously unaccepted updates for the same target; an identical retry of an accepted report returns its original receipt without creating a later update.

Atomic message handling, with or without its optional linked reply, can be retained in the outbox. Receipt validation requires the requested message and participant, handled state, and a positive reply ID when a reply was requested or null otherwise. The service remains responsible for validating recipient and response state at submission.

### Standing approvals (provisional policy)

An operator may grant one active standing approval for an exact, case-sensitive participant label and action-class label, with nonempty report-back instructions. The service neither interprets the class nor performs the action. There are no wildcards, automatic matching from a decision, expiry or inferred authority. A check returns a distinct `standing_approval` or `no_standing_approval` result; ordinary one-time decision answers remain independent. A grant persists until explicitly revoked. Both grant and revocation have globally unique retry identities; repeating an old grant never reinstates it and repeating an old revocation never revokes a later replacement. Only one grant for a scope may be active at once. Listing retains revoked records; pages are independent snapshots. The execution harness must enforce applicable user and environment permissions, classify work and report back; labels do not authenticate anyone. A check is only a point-in-time observation, and revocation does not cancel in-flight execution. Schema 26 prevents older services opening the upgraded store. The overview's `P` view reads bounded approval pages and displays escaped scope and report-back fields; `r` opens an explicit revocation confirmation. A failed or malformed response remains unconfirmed, and `r` retries the same identity and target while the terminal session remains open. After restart, inspect the durable record before acting. The same view offers `g` to enter and review every escaped page of the participant, class, report-back and generated identity before explicitly confirming a grant. An uncertain grant locks those fields for unchanged retry or explicit discard in the same session. Representative policy review, remote and OS-crash acceptance remain open.

### Pending decision clarification

`request_clarification` sends a linked, reply-expecting operator message to the original decision requester using the provisioned `all` channel. The decision payload, identity, queue state and any subsequent answer remain independent. Acceptance and the pending check occur in the same write transaction: if the answer commits first a new clarification is rejected, while if clarification commits first the decision may still be answered. An identical retry recovers the original message even after an answer. The request and its direct reply are visible in decision history and the activity timeline, and history opened from the reply links back to the decision; a reply is not itself a revision of the decision. The terminal `C` action uses the existing destination review and unchanged uncertain-retry behavior. The outbox can retain this operation. No schema migration is needed, but the service must be upgraded before clients use the new operation. Representative operator, remote and OS-crash acceptance remain open.

### Decision deferrals in activity history

Schema 27 records a timeline transition in the same transaction as each new durable decision-deferral event, preserving the event ID, recipient label and service time. An identical retry does not create a second transition; a failed timeline write rolls back the deferral. `include_deferrals:true` requires `include_transitions:true` and the response confirms `includes_deferrals:true`; absent that flag, legacy responses omit these events. The terminal timeline requests and validates the expanded response and shows that a requester notice was recorded, not that it was read. Existing pre-upgrade deferral events remain retrievable through `decision_events` but lack reconstructed timeline timestamps. Schema 27 prevents older services opening an upgraded store; upgrade the service before the terminal. Remote, OS-crash and representative operator acceptance remain open.

The independent Python delegation example publishes and discovers capability declarations, submits and receives structured direct work, and sends or retrieves correlated replies using the version-2 wire interface. Caller-provided stable identities support unchanged retries; malformed or mismatched submission receipts remain unknown. Discovery and inbox use explicit bounded pages, not a single snapshot; inbox filters each page and retains the original next offset even when no delegations match. Declarations do not prove live presence, and labels do not authenticate participants. Local cross-runtime checks do not establish remote operation or operator acceptance.

Capability discovery optionally adds a separate transient listener observation for each participant match using the existing connection-scoped inbox subscription evidence. Group matches remain unknown, and capability availability remains unknown even when a listener is observed. The opt-in field preserves the prior response by default; an older service rejects the new request field. Listener labels are unauthenticated and the observation can lag a disconnect.

Capability publications and withdrawals can be retained in the outbox with the same field validation as the service. Receipts must match kind, name and capabilities. Previously unaccepted snapshots take effect in acceptance order; an identical retry of an accepted older snapshot returns its original receipt without replacing a later report.

The V2 inspection-state prototype uses a separate terminal review opened with `!`, rather than adding badges to the decision and notice queues. Its bounded kind-and-ID cursor lists retained decisions, operator-addressed messages and notices with their durable unseen/seen/changed state. Opening a row uses history; explicit marking is tied to the record snapshot revision. Pages are separate snapshots, and an unavailable service is not reported as an unseen record. Full operator and race acceptance remain open.

The review can request only unseen and changed records; filtering happens before cursor paging. A marked item may leave that view, and an emptied later page returns to the first page. The unfiltered view and old request shape remain available. Filtered responses explicitly confirm the filter; clients reject an older service's unconfirmed response.

The terminal validates seen-mark receipts against their current and seen revisions. If a record changes after the displayed snapshot, it reports that the latest version needs inspection; malformed or failed receipts are reported as unconfirmed in history as well as primary views. A delayed mark never promotes an unseen revision.

For SYS-147, when an emptied notice page forces a fallback, search earlier
visited pages for the selected notice before choosing a replacement. Keep notice
actions disabled while the fallback page is loading. If the notice is no longer
found by the first page, the replacement selection requires review before an
action; this is not a snapshot across concurrent changes.

For SYS-147, if a refreshed nonempty notice page no longer contains the
selected notice, search bounded pages from the beginning by notice ID before
enabling notice actions. The search may be cancelled and stops after 1,000
pages or a non-advancing cursor. If the ID is not found, report uncertainty and
reload the first page for review. Pages are independent snapshots; concurrent
changes can still prevent recovery, and this does not prove a consistent scan.

For SYS-147 and SYS-090, when an inbox refresh no longer contains its selected
message, search from the first page by message ID within the current filter.
Inbox actions wait while the bounded scan runs; it may be cancelled. If the
message is not found or traversal cannot advance, report uncertainty and reload
for review. Each page is a separate snapshot, so concurrent changes can still
prevent recovery. A validated receipt confirming that the selected operator
message was handled instead reloads the unhandled view from the first page,
including when handling includes a reply. Uncertain outcomes do not take this
path.

For SYS-147, a main decision-queue refresh that moves the selected request off
the current page starts a bounded ID search from the first page before normal
queue actions resume. The search retains the active filter and selected detail,
can be cancelled, and reports uncertainty when the ID cannot be found. Existing
custom-answer drafts remain anchored to their original request. Resurfacing
captures the selected ID before a timer or reconnect restarts its paging and
uses the same search; its timer waits for an active search to finish.
Independent page snapshots do not guarantee recovery under concurrent changes.

During decision, inbox and notice selection recovery, mouse list selection and
scrolling wait for the scan to finish. Heading navigation and an open decision
detail overlay retain their existing behavior. Decision recovery applies the
identity captured at scan start even if stale selection state changes.

If a decision, inbox message or notice selection search is cancelled or cannot
find its target, the refreshed replacement requires explicit Enter review
before record actions. Enter acknowledges the displayed selection and does not
perform the action; the action needs a separate key. Navigation and failed-read
retry remain available. A priority edit also cannot submit while a decision
selection search is in progress.

For SYS-114 and SYS-151, the optional `linked_reply` function-key binding
replaces `f` for the linked reply action in decision, resurfacing and notice
queues. Help and queue hints display the configured key. Inbox `r` and text
entry retain their existing behavior, and the same unique-key validation
applies as for other configured actions.

For SYS-146, agent status lines place the reported age before the status text.
Long statuses still wrap in full, but cannot push the age behind the report.
Unknown reports and unknown clock values remain explicit; the displayed age is
not a health or connectivity indicator.

For SYS-097, the agent overview displays the formatted service report time as
well as the advancing age. A reported status with a missing or unformattable
time displays `Reported: unknown`; a future timestamp remains visible while its
age is unknown. The time follows the complete wrapped status, so a long report
may require scrolling to reach it.

For SYS-098 and SYS-138, project, shared-work and independent-work details
format service report times with the existing local-offset/UTC formatter instead
of raw Unix seconds. Missing or unrepresentable times remain unknown; this does
not change stored timestamps or freshness classification.

For SYS-145, each project description summary fits its available display cells
on one row, using grapheme-safe truncation and an ellipsis when needed. The
selected details retain the complete description. This keeps the row layout
and mouse scroll region predictable for wide-character text.

For SYS-114, optional `defer` and `dismiss` function-key bindings independently
replace `d` in decision and notice queues. Configuring either leaves `d` in the
other queue unchanged. The same unique-key validation applies across all
configured actions; help and notice hints show the selected keys, and drafts
retain their own input handling.

The uncertain-selection review gate also covers selected-record history, group
and workspace shortcuts. Decision details remain available for inspection
before review without implicitly marking the replacement seen. A configured
history key follows the same gate; unrelated lookup, navigation and failed-read
retry remain available.

During a failed queue selection search, `R` retries the same page and retains
the target; while disconnected it reports the unavailable connection without
cancelling the search. Mouse view switching preserves in-progress inbox and
notice searches so they can resume on return. Other keyboard input still cancels a search
and requires review of a replacement. This does not make independent pages a
consistent snapshot.

A completed queue selection search clears its own progress message only. A
background search must not erase an unrelated operator warning or status.

The optional `inbox_reply`, `inbox_handle` and `inbox_handle_reply` bindings
customize the three distinct inbox actions. Their default keys remain independent
of decision and notice shortcuts, and the uncertain-selection review gate and
reply confirmation still apply to remapped keys.

The optional `inbox_read` binding adds a function-key shortcut for the recipient
read action. `R` remains available for read and for retrying failed refreshes,
so configuring it cannot remove the recovery path.

History and the activity timeline include atomic handling replies to a linked
decision or notice follow-up, even when the follow-up did not request a
response. Opening the reply also recovers its originating decision or notice.
These links use the existing handling and follow-up records; no new event or
recursive history traversal is implied.

An uncertain replacement selection keeps a `Review · Enter` cue in its queue
border until it is explicitly reviewed. The cue is derived from the active
queue's review state, so an unrelated status message or a view switch cannot
hide the remaining review requirement.

Agent status discovery also includes participant capability declarations and
current or retained shared-work claimants, including released claims. Group
capability names are not participant labels. A declaration or claim does not
supply a status report or establish current availability; those labels remain
unknown until they report status.

A scrolled agent-status page retains its visible agent and relative wrapped line
when a refresh changes earlier entries, provided that agent remains on the same
page. At the top, the view stays at the top so newly inserted labels are visible;
explicit page changes also start at the top. Separate offset pages can shift a
label off the current page, so this is not a cross-page snapshot guarantee.

`recover_claim` supports single-claim work as well as multiple-claim work. It
matches the active participant and generation atomically with recovery, so a
stale recovery cannot release a replacement. Identical retries return the
original receipt without affecting a later claim. The existing `recover_work`
remains untargeted for compatibility and is still rejected for multiple-claim
items; clients need an upgraded service for targeted single-claim recovery.

The Awaiting responses and Source activity views search bounded pages for the
selected message ID or source label when a refreshed page no longer contains
it. A change hint restarts the search; at most two traversals and 1000 pages
are attempted. If the item cannot be located or a page fails, item-specific
actions remain disabled, `R` retries and `c` explicitly resets to the first
page. These offset pages are independent snapshots and the bounded search does
not guarantee a result under continuous changes.

The standing-approval overview retains its selected approval ID across shifted
pages with the same bounded two-pass search used for overview selections. A
failed or unsuccessful search disables revocation, offers `R` retry and an
explicit `c` reset, and leaves an open confirmation tied to its original ID.
Independent pages and continuous mutations can prevent recovery; reset does not
revoke anything.

Agent-status reading-position recovery also searches bounded pages when the
scrolled agent moves off the current page. It retains the label and relative
wrapped line if found, restarts on change hints, and offers `R` retry or `c`
reset if the agent cannot be located. Stale overview fetches are discarded when
the view or scan changes. Searches are bounded to two passes and 1000 pages;
continuous mutations and terminal resizing can still affect reading position.

If a refreshed project overview no longer contains the selected project, it
retains that ID for a later refresh and marks the displayed replacement for
explicit Enter review before objective changes or linked-history actions. If
the original reappears first, its selection is restored automatically. This
also covers a transient omission across independent project pages; it does not
make those pages a consistent snapshot.

If the operator navigates to a different project while replacement review is
pending, that deliberate choice supersedes automatic restoration of the missing
project. The review gate stays active until Enter, including after later
refreshes; keyboard and mouse-wheel selection follow the same rule.

Missing operator-seen metadata does not suppress retained decisions, grouped
members, resurfacing items, notices or inbox messages: those pages omit the
optional seen field and leave its state unknown. The separate inspection-state
review fails explicitly on a page containing a record without revision
metadata, rather than presenting an incomplete list or inventing an unseen state;
earlier unaffected pages remain usable. No metadata is
reconstructed automatically; this protects reads but does not repair the store.

Notice reads detect a missing order-index entry in the same SQLite snapshot and
report an incomplete index instead of silently omitting a retained notice or
inventing its position. Open-only reads require the open-notice index; reads
including dismissed notices require the full index. New swaps fail while an open
entry is missing, while an identical retry of a previously committed swap still
returns its original receipt. This detects but does not repair missing order data.

The terminal mouse dispatcher now lets active decision, inbox and notice
selection searches reach the queue's mouse guards. Wheel input cannot retarget a
search, and a header click can switch views without cancelling the target.
Other navigation searches retain their existing mouse-cancellation behavior.

The retained outbox accepts `set_message_state` for a named recipient. This
operation has no submission identity, but its read/handled transitions are
monotonic and can be retried unchanged. A read retry may legitimately return
handled; the outbox validates the message ID, participant and compatible
returned state before reporting acceptance. The retained file is not removed.

Successful queue submissions now reset only the queue whose selected record is
expected to leave: answers and resurfacing acknowledgments reload decisions,
while notice dismissal reloads notices. Recipient-state updates leave decision
and notice selections intact; deferral and importance changes retain the
selected decision for refresh recovery. Returning to Notices reloads before
allowing actions and restores the previous notice or searches for it if its
page shifted. Background notice refreshes retain the same selection without
replacing an unrelated status message.

Notice reentry captures a selected ID only from a loaded page. Switching views
again while its reload is pending retains the original reentry intent; a page
reset after an acknowledged dismissal does not resurrect the dismissed item.

Returning to Inbox reloads before message actions and retains the selected
message identity. If its page shifted, the terminal searches for that identity;
an explicit filter change or acknowledged removal clears pending reentry intent.

An acknowledged handling receipt invalidates the matching selected pending
inbox message even when another view is active or inbox reentry is loading.
The all-messages view retains the handled message and its selection.

Decision refreshes retain the selected identity even while another queue is
visible. Background recovery leaves that queue's status intact; returning to
Decisions surfaces an ongoing search or the required replacement review.

A last-page search suppresses identity recovery only for its own queue. Other
queues continue to protect their selections during independent refreshes.

The optional `inbox_filter` binding replaces the unhandled inbox toggle with a
unique configured function key; the help screen displays its current binding.
It applies only in the inbox and leaves the default `U` when unconfigured.

The optional `workspace` function-key binding replaces `O` in the primary
decision and inbox queues. It leaves workspace navigation in history and
other subviews unchanged and retains existing connection and selection guards.

## Reserved `all` at service startup (2026-12-14)

Revise US-091 / SYS-084 / P-09.6 / T-093. Startup reconciles the existing channel row inside the serialized SQLite startup transaction. A missing row is initialized with `operator`. Keep legacy members and add `operator` if absent. No schema change is needed. Prior membership is evidence of enrollment. Labels from requests, unrelated channels, discovery or listener observations do not convey enrollment intent. Existing agents outside `all` use the same enrollment step as new agents.

The portable startup workflow calls `join_all` with the agent's participant label before reading or waiting on the inbox. Acknowledgment follows commit. Repeating the call after interruption or restart is safe. Membership survives disconnect and restart, with no automatic expiry. Labels remain unauthenticated. Ordinary `create_channel` rules remain intact. For reserved `all`, the old call succeeds only if it matches the current set. It cannot add or remove anyone.

Enrollment and message acceptance serialize as SQLite writes. Each accepted message keeps its original recipient rows and identity. Identical message retries report the original audience size. New group messages exclude their sender. Group sends with no eligible recipient fail as before. Shared work retains its separate lifecycle.

## Approved project reporting and Notices retirement (2026-12-15)

Use the project as the operator’s place to catch up on progress, blockers and
results. Put active projects and freshness in a dedicated pane in Decisions.
Keep completed results discoverable and route requests for operator action
through linked decisions. Shared and independent work use their existing report
surfaces for informational updates. Preserve legacy notice history and retry
recovery while retiring queue navigation, sorting and dismissal as an active
workflow. Retain linked follow-up through replies to work reports.

The [requirements disposition](requirements.md#notice-retirement-disposition)
records superseded obligations. The [delivery tickets](tickets.md#project-status-and-notices-retirement)
sequence the cutover after the replacement reporting and decision workflows.

## Approved operator Inbox retirement (2026-12-15)

Retire the operator Inbox page and its navigation and counts. Decisions and
Projects carry action requests and status. Search and history provide
on-demand access to retained messages, including correlated replies where
applicable. Preserve backend message delivery and agent inbox workflows.
See [SYS-160](requirements.md#operator-inbox-retirement-disposition).

### Project reporting cutover implementation

Store the supplied author and final result in the existing durable report
submission payload. The newest explicit result remains findable after later
progress reports. Scope duplicate decision grouping to the associated project
and commit new linked decisions and their associations together. The Projects
pane uses independent bounded reads and reconciles on service changes; its
stale count covers active projects beyond the currently displayed rows.

Schema 28 widens the existing follow-up source relationship to include project
reports while preserving decision and legacy notice links. Retained message
history supports correlated replies. Delivery rejection reports have a
dedicated read view, and the legacy notice operation recovers committed
identities while rejecting first-time submissions.

For SYS-114 and SYS-111, the optional `clarify` function-key binding replaces
`C` in the decision view. The queue hint and help show the selected key;
text editors and other views retain their existing input behavior. Configured
keys share the existing uniqueness validation.

For SYS-012, SYS-086 and the SYS-134 graphical reference, Compose defaults to
the `all` channel and group target, with an optional exact participant target
and editable channel. The send button is explicit. A failed or malformed
receipt locks the submitted fields and identity for unchanged retry or
confirmed discard; its retry exists only in memory. Navigation preserves an
unsent draft while the client remains open. These labels route but do not
authenticate. Live GUI, operator and remote acceptance remain open.

For SYS-145, SYS-156 and SYS-157 in the SYS-134 graphical reference, Projects
loads bounded active or completed pages and displays the latest report, owners,
result and linked pending decision. Opening a link reads the exact decision and
refuses to enable answering when the returned ID differs, the response is
invalid, or the decision is already answered. A pending read is a snapshot;
the service remains authoritative at submission. Report times do not establish
live presence. GUI, remote and representative acceptance remain open.

For SYS-056 and SYS-160 in the graphical reference, unsent replies are held
per source message while navigating or refreshing in the same client session.
An accepted reply clears that source draft; an uncertain submission retains
its original retry identity and content. Drafts and retry identities are not
persisted across client exit. Live GUI and representative acceptance remain open.

For SYS-159 and SYS-134, the graphical reference can reply to either the
selected project's latest authored update or its authored final result. The
report ID and author are displayed and the service validates the retained
source and recipient. An unconfirmed reply retains its exact target, body and
identity for retry or confirmed discard; per-report drafts are separate from
message drafts even when numeric IDs match. A reply does not change project
state. Drafts and retry identities are session-only; live GUI and operator
acceptance remain open.

For SYS-099 and SYS-145, the graphical reference displays the selected
project's report-age freshness and stale/unknown counts for the currently
cached project page. It updates as the local clock advances without replacing
selection or drafts. The threshold is configurable and defaults to 3600
seconds; missing, future or unavailable-clock timestamps are unknown. A failed
or incomplete page read makes the cue unavailable, not zero. Page counts are
not global, and a recent report is not proof of health. Tk, remote and
representative acceptance remain open.

For SYS-156, project lookup uses a separate `search_projects` operation rather
than adding an optional filter to a legacy operation that an older service
might ignore. Filtering precedes pagination, matches literal ID or description
substrings with ASCII-only case folding, and echoes query and completed scope.
The graphical reference clears stale results while loading and rejects a
mismatched echo. Independent pages are not a snapshot; live GUI, remote and
representative acceptance remain open.

For SYS-054 in the graphical reference, a status read showing a decision still
pending does not unlock an unconfirmed prior answer: the earlier request may
still commit. A recorded answer or supersession clears the lock. An operator
may explicitly release the lock after a warning that a subsequent answer can
race the earlier one. The lock is session-only; inspect durable state after
restart. Live GUI and broader acceptance remain open.

For SYS-056 in the graphical reference, unsent custom answers are retained per
decision across selection, refresh and view changes for the current session. A
Drafts view permits inspection and explicit discard even if the source decision
is no longer pending. A directly acknowledged submission of that custom answer clears its draft;
a different answer or an externally resolved decision does not silently erase
it. Drafts do not persist after client exit. Live GUI and representative
acceptance remain open.

For SYS-097 and SYS-146, the graphical reference lists bounded pages of known
agent labels, their latest reported status and advancing report age, with
missing, future and unavailable-clock values shown as unknown. The selected
record includes the full status and report time. Repainting age preserves the
list selection and scroll position; a report does not prove presence or
health. Live GUI, cross-platform, remote and representative acceptance remain
open.

For SYS-098, SYS-099 and SYS-156, the graphical reference shows bounded
active or completed shared and independent work pages, with owners, status,
latest update or result and linked pending decisions. It reports selected and
cached-page freshness from report timestamps, not claim or health inference;
unknown and unavailable remain explicit. Linked decisions use the same exact-ID
and pending-status check as project links. Pages are independent snapshots.
Live GUI, remote and representative acceptance remain open.

For SYS-094–096, the graphical reference inspects bounded shared-work claim
pages and explicitly confirms recovery of a selected participant and generation.
It validates the work ID, page ordering and policy/history markers, and uses
`recover_claim`, never untargeted recovery. An unconfirmed outcome retains the
exact retry identity and target in memory; confirmed discard clears the page
and requires a fresh read. Recovery can resolve a multiple-claim item if its
completion condition is met. Single-claim history may be incomplete; pages are
independent snapshots. Live GUI, concurrency, remote and representative
acceptance remain open.

For SYS-061 and SYS-045, the graphical reference offers a separate shared-work
submission form. It calls `submit_work`, explains that the service snapshots
its configured claim policy and does not send a group message, and retains an
unchanged identity and body for uncertain retry or confirmed discard. Its
unsent draft and retry identity are session-only. Live GUI, no-listener,
restart, remote and representative acceptance remain open.

For SYS-093 in the graphical reference, claim policy is read before an explicit
change confirmation. A change affects new shared-work items only. An
unconfirmed write locks further changes; a later read is a point-in-time
snapshot and does not prove the earlier write cannot still complete. The
operator can explicitly release the lock after a race warning, then must read
again before changing policy. The service does not fence concurrent policy
changes, and the lock is session-only. Live GUI, remote and representative
acceptance remain open.

For SYS-072 and SYS-074, the additive `update_project_if` operation compares
the full previously observed project fields before changing them and invalidates
linked queue positions in the same transaction. It rejects a no-op and a stale
comparison. This is value comparison, not a revision: a change reverted to
identical values is indistinguishable, and legacy unconditional writers remain
available. There is no submission identity; after an uncertain outcome, read
current state without assuming a pending earlier request cannot still commit.
The graphical reference uses this operation after a full before/after review.
It retains unsent drafts during the session and locks an uncertain outcome
until explicit acknowledgment of the race and a fresh project read. The lock
does not survive client restart. Live GUI and transport acceptance remain open.

For SYS-072, the graphical project creation form reviews the complete ID and
fields before sending `create_project`. The ID is unique but is not an
idempotency identity: an uncertain outcome locks the form until explicit
release with a warning to inspect the ID, because the request may still
complete. Draft and lock are session-only. Live GUI, transport and operator
acceptance remain open.

For SYS-073, `associate_decision_if` atomically compares the observed project
association before assigning or clearing it. Both nullable fields are explicit,
and a stale comparison or no-op is rejected; the association and queue-version
change commit together. This value comparison does not detect a change reverted
to the same value, and the legacy unconditional operation remains available.
The new operation has no retry identity; after an uncertain outcome, a read is
a snapshot and an earlier request may still complete. The graphical decision
view reviews the decision ID, question and association change before confirmation,
and locks uncertain outcomes until explicit release after a race warning. The
lock is session-only. Live, remote and representative acceptance remain open.

For SYS-123 and SYS-132, the graphical reference can inspect bounded retained
recipient states for a selected searched or unanswered message. It validates the
message ID and page structure, labels absent recorded state as unacknowledged,
and does not infer delivery failure or presence. The audience is retained at
acceptance; pages are separate snapshots. Live GUI, remote and representative
acceptance remain open.

For SYS-132 and SYS-151, the graphical reference can explicitly check the
correlated response for a selected reply-expecting message without changing
its state. It retains the original message context and validates the returned
request ID. An absent response is a snapshot, not a delivery-failure finding.
Live GUI, remote and representative acceptance remain open.

For SYS-111, the portable `inspect-proposal` command reads the retained
message by ID, checks the participant target, version marker and complete
proposal fields, then validates the linked decision source. It does not change
the source or send a response. The marker and labels do not authenticate the
sender; a compatible service and trusted network remain necessary.

The proposal inspector also retrieves the original request and recorded answer
for comparison. Its message, source and decision reads are separate snapshots;
a null answer is not a reservation and the decision can change immediately.
The original requester must match the inspected recipient.

For SYS-151, the graphical decision view offers a linked reply with full
decision question, destination and body review before confirmation. It uses
`send_followup` and keeps the source pending; an unconfirmed reply retains its
identity and exact fields for retry during the session. Drafts are kept per
source in memory. Live GUI, restart, remote and representative acceptance
remain open.

For SYS-099 and SYS-145, `attention_projects_page` filters stale or unknown
active projects before priority-ordered pagination, optionally combining a
literal ID/description search. Callers supply a nonnegative reference time
and positive age threshold and reuse them across pages; the response echoes
the filter. Missing and future report times remain unknown. Database pages
are independent snapshots, newly stale work requires a fresh clock reference,
and clock disagreement can affect classification. The graphical reference
provides this filter; live GUI and representative acceptance remain open.

For SYS-099, `attention_work_page` applies the same explicit clock and age
threshold to the latest active shared or independent work reports before
pagination. Unreported shared work and future reports have unknown age; missing
status is independently unknown even when report age is fresh. Each page is a
separate snapshot. The graphical reference exposes the filter and refreshes
the clock on first-page reads; live and representative acceptance remain open.

For SYS-099, the terminal shared and independent work views can toggle the
bounded stale-or-unknown age filter with `t`. The clock reference is fixed
across pages; toggle off and on for a new reference. Filtered responses are
validated against their requested kind, time and threshold; an older service
can reject the operation and the operator can toggle the filter off. Pages
remain independent snapshots. Live terminal and representative acceptance
remain open.

For SYS-099 and SYS-145, the Decisions project pane counts unknown report ages
and supports `u` to select the next unknown-age project alongside `s` for stale
ones. Missing reports are labeled unreported; a present timestamp that cannot
be classified is unknown. The cue uses cached project data and the local clock,
not a health claim. Live terminal and representative acceptance remain open.

For SYS-098 and SYS-099, `attention_work_state_page` filters active shared or
independent work with blocked or absent reported status before pagination,
independently of report age. The terminal toggles this view with `B`; selecting
it clears the age filter and vice versa. Unknown is not a health or presence
claim. Pages are independent snapshots; live and representative acceptance
remain open.

The graphical Work view also exposes the blocked-or-unknown status filter. It
validates the work kind, state and page before showing results, and selecting
this filter clears the age filter and vice versa. Missing status is shown as
unknown rather than interpreted as a healthy or unhealthy state. Live GUI and
representative acceptance remain open.

For SYS-098, SYS-099 and SYS-145, `blocked_projects_page` filters active
blocked projects before priority-ordered pagination, optionally with a literal
ID/description query. The graphical reference offers the filter independently
of freshness; the Decisions project pane uses `b` to select the next blocked
project in its cached list. Pages are independent snapshots. Live, remote and
representative acceptance remain open.

For the existing trusted-network transport, the vendored ZeroMQ greeting
exchange rejects a peer whose mechanism differs from the locally advertised
`NULL` mechanism, a nonzero NULL server role, and malformed mechanism padding.
This follows the mechanism agreement and NULL-role rules in [ZMTP 23](https://rfc.zeromq.org/spec/23/). It prevents proceeding under inconsistent
mechanism expectations; it does not provide authentication, authorization or
confidentiality. The V3 security design and its acceptance gates remain open.

For L-13–L-15, the [security-boundary candidate](security-boundary-design.md)
proposes authenticated workspace/principal binding, object-level authorization
and separate workspace stores. It is a review proposal, not an approved
design or implemented security. The gateway bridge, operation policy,
credential lifecycle and legacy-data mapping remain open gates.

The V3 candidate has a separate in-memory Python TLS identity experiment for
feasibility. It is not connected to the service and selects no production
transport or authorization policy. Its results do not close the gateway,
principal binding, credential lifecycle or security-review gates.

## Agent workflow stream and effects (CLI coordination goal)

Use one store-backed stream per participant, with an explicit expected store
ID on stream operations. Before returning a new batch, commit its identity,
delivery description, and cursor boundary. Read status and replay pending
explicitly after uncertain notification. A second wait observes pending
work without emitting a new wake. This replaces the portable persistence,
fencing and rearm responsibilities in Chief's `inbox.py`; the caller
continues to manage optional Herdr routing and model prompt admission.
Persist stable acknowledgment receipts. Inbox work keeps its existing
per-recipient handled state, which must be recorded before checkpoint.

Track decision and request IDs explicitly. A requester label differs from
the stream owner for delegated work. Use authoritative decision and reply
records and their durable event sequence for reconciliation. The legacy
`decision_events` operation retains its deferral-only contract. Terminal
resolution takes precedence over obsolete pending deferral state. A later
typed cancellation remains in force through resolution. The agent interprets
concurrent free-text directives before dispatch and checks for previously
recorded effects. No database receipt guarantees exactly-once effects in an
external program.

Coalesce an addressed response or superseding message with its active
track when reserving that inbox item. The one batch checks its message
handling receipt and advances both checkpoints. Deliver a tracked
transition without an addressed message independently of the inbox cursor.
Record deferral progress by event ID and terminal progress by original
request ID. Read current outcomes at reservation, so registration after
an answer or reply still recovers it. This keeps old deferral consumers
compatible and works even for terminal outcomes recorded before timeline
transitions existed.

### Dispatch, cancellation and reviewed inbox boundary

Admit an effect once for an ordinary inbox message, an answered decision
or a requested reply in the pending batch. A typed stop is final for its
target and a supersession has no dispatch path. The agent first reviews
the entire batch and every page of the unhandled inbox. It records
applicable stops. If later messages remain unhandled for another batch,
the agent can attest to reviewing through the last ID returned by drain.
Admission checks for new arrivals after that boundary in the same write
transaction as recording the effect start. A start response can be lost
after commit; an identical retry then reports uncertainty and admits no
second attempt. Existing handled receipts fence late tracking of an
already-processed reply. Use a stable effect key, reconcile the external
outcome, and record the verified disposition before acknowledgment. Keep
the trusted routing boundary and human approval rules.

### Correction-aware reservations

Use additive workflow actions `reserve_v2` and `pending_v2` and persist opt-in
per stream. An older daemon can discard an unfamiliar request, so check the
existing store response for support first. Preserve the legacy inbox-first
algorithm for old consumers. Rotate the first eligible lane using the durable
reservation generation. This also bounds starvation with large payloads that
cannot share one frame. Retain addressed replies in inbox order. Reuse the
original correction receipt for delegated handling, with no new global cursor
that could skip an older correction after registration. In this mode any
correction fences a fresh effect on that answer. The supervisor reconciles
prior work and owns delivery to the host.

### Native submissions and tracking handoff

Keep the existing wire operations for ask, send, reply and report. Generate
the identity once and persist the intended tracking owner in the private
outbox before transmission. A separate acceptance checkpoint binds the full
retained operation, endpoint and owner to its receipt. This makes a crash
between acceptance and registration recoverable by ID. A missing checkpoint
requires an identical retry. The explicit bridge path gives the caller a
handoff obligation and never claims a supervisor is listening. Keep registration
and execution authority separate.
