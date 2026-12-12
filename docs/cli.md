# Aviary CLI and operation reference

This is the **provisional** contract for the Aviary version in this repository. Deploy the service, CLI and portable skill together; a stable compatibility policy has not yet been established. The service is for a trusted single-user network: it does not authenticate, authorize, or encrypt traffic. Anyone who can connect can impersonate a label and access or alter communications.

## Invocation and results

`aviary serve [DB] [BIND]` starts the service, defaulting to the per-user database and `127.0.0.1:7432`; an explicit DB remains supported. `aviary paths` prints the database and detached-service log paths as JSON. They use absolute `XDG_DATA_HOME` and `XDG_STATE_HOME` bases, falling back to `HOME/.local/share` and `HOME/.local/state`. Default startup refuses when legacy SQLite files are found in the current directory; `aviary data-transition` prints the non-overwriting offline backup guide. `aviary tui` starts or reuses a local service at `127.0.0.1:7432`; `aviary tui --local-address 127.0.0.1:PORT` selects another IPv4 loopback endpoint. Both verify service protocol and canonical database path. An explicit positional `aviary tui ADDRESS` only connects and never starts a service. The local child continues after TUI exit and logs to the per-user state path. A startup timeout is an unknown outcome: the child may still start. `aviary call ADDRESS JSON` sends one operation; ADDRESS is `host:port`, and JSON is one serialized object. Use `aviary call ADDRESS - < operation.json` to read one JSON operation from standard input until EOF; this avoids operating-system command-line argument limits. Input is limited to 1 MiB including whitespace, and the serialized wire envelope must also fit the request frame limit. Malformed or oversized input exits nonzero before sending. `aviary wait ADDRESS ID` waits for a decision answer or deferral event, while `aviary wait-message ADDRESS ID` waits for a direct message response. Both subscribe to change hints and reread durable state; they exit on a connection or service error. Restart with the retained ID and, for a consumed deferral, its event cursor after an interruption.

`aviary build-info` reports the running client executable's package version and
build-supplied source revision as JSON. Add `--service ADDRESS` to query that
service's build identity; an older, unreachable or unrecognized service has a
null identity, with an error string when the query fails. In the terminal,
open the overview with `v` and press `b` to inspect client and service builds.
Normal Cargo builds inspect the source checkout and embed its HEAD revision and
`source_state`: `clean`, `dirty`, or `unknown`. Dirty includes tracked changes
and non-ignored untracked files. A dirty revision identifies the base commit,
not the exact source contents. Builds outside the checkout or without usable
Git report unknown provenance. The build script checks on each Cargo build;
the result is a build-time snapshot, not an executable checksum. The service
reports its own identity over the trusted, unauthenticated connection. Older
services can report a revision with unknown source state.

Successful `call` and completed `wait` commands write one JSON object to stdout and exit zero. Errors produce a nonzero exit and diagnostic text on stderr; error strings are not a stable machine-readable error-code API. The CLI uses a version-2 ZeroMQ envelope with a 1 MiB request limit and a 3 MiB response limit, including each envelope. An operation or response can exceed its limit even if an individual field is smaller. Upgrade the service before version-2 clients; version-1 clients remain supported with a 1 MiB response limit. `call` has a ten-second send and receive timeout; an interrupted or timed-out operation may already have committed.

Decision, message, reply, and notice submissions each require a caller-supplied, deployment-wide unique `identity`. Retain the identity and exact content before sending. For an unknown outcome, retry the same operation and content with the same identity: the service returns its original ID for an identical retry and rejects a conflicting reuse. A successful application response follows the SQLite commit. This identity mechanism does **not** apply to operator answers: a second answer is rejected, so retrieve the request's answer before deciding what to do after an uncertain answer. IDs for different record kinds can overlap; use the right operation and history root kind.

## ZeroMQ wire envelope

The CLI is the recommended integration boundary. A direct client compatible with this provisional version connects a DEALER socket to `tcp://HOST:PORT` and sends exactly one UTF-8 JSON frame per operation:

```json
{"version":2,"correlation":"client-chosen-token","operation":{"op":"list_page","offset":0}}
```

The service ROUTER supplies its routing identity as transport metadata; the application does not place that identity in its JSON. The service responds to that connection with one JSON frame of the form `{"version":2,"correlation":"client-chosen-token","result":{...}}`. Version 2 permits responses up to 3 MiB; version 1 remains supported with a 1 MiB response limit and receives a version-1 envelope. Requests for both versions remain limited to 1 MiB. Configure direct clients for the response size they negotiate. A service error is represented inside `result` as `{"error":"..."}`. Use a nonempty correlation string of at most 128 UTF-8 bytes and match replies by correlation when multiple operations are outstanding; do not use it as a durable retry identity. Unsupported versions receive an error, while malformed envelopes or multipart messages may be discarded without a reply. A send, reconnect, or missing reply is not proof of acceptance. The CLI translates the result into its stdout/exit-status contract above. This envelope is provisional and is not a commitment to interoperability with future versions.

`aviary wait ADDRESS ID` returns an answer or a `deferred_event` ID. To continue waiting after handling a deferral, pass `--after-event EVENT_ID`; a final answer is returned in the original answer shape. The waiter subscribes to change hints and rereads durable state after each hint; it exits on a connection or service error.

`aviary wait-inbox ADDRESS PARTICIPANT --after ID` returns the first retained message addressed to that participant with an ID greater than `ID`, including group deliveries. The default position is zero. Persist the returned `id` only after processing the message; restart with the last processed ID to replay unprocessed messages. IDs are scoped to the service database, and a position must be kept separately for each participant. Reads do not mark messages handled. The waiter rereads after change hints, not on an idle timer, and exits on connection or service errors; restart it with the saved position. A service upgrade is required before using this command.

`aviary wait-correction ADDRESS PARTICIPANT --after ID` similarly waits for the next retained correction addressed to a requester label. Save a correction cursor only after processing each record. Reading or waiting does not acknowledge it: the recipient explicitly calls `acknowledge_correction` with a fresh action identity, retrying the same identity and payload after an unknown outcome. A receipt is a client's acknowledgment, not proof of understanding, action, cancellation or rollback. Labels route traffic and do not authenticate clients.

`aviary tui [ADDRESS] --stale-after SECONDS` sets the in-flight project's update-age threshold; the provisional default is 3600 seconds and the value must be positive. A report is stale when its age is at least the threshold. The terminal compares the service's report timestamp to its own wall clock and redraws as time passes without polling the service. No report, an unavailable local clock, or a report timestamp in the future produces unknown freshness. Clock skew can affect the classification. Fresh means a recent report, not proof that work or an agent is healthy; blocked state is displayed independently.

Direct change subscriptions require a fresh dedicated connection: the service rejects a subscription after any prior request and silently discards later messages on an accepted subscription. Retry a rejected subscription on a new connection. `aviary watch ADDRESS` emits newline-delimited JSON containing `connected` and a process-local `revision`. It reports disconnections and reconnects automatically. A connection event or revision change is a hint to reread the relevant durable queue, event cursor, or inbox; it is not a durable event ID and notifications can coalesce. When building a multi-page decision-queue view, discard the partial traversal and restart at offset zero after a change hint or reconnection; a removal or reorder can shift an unread item before the old offset. Hints can be delayed, so even a completed traversal is not a single consistent snapshot and must not be used as proof that no concurrent change occurred.

## Operation shapes

The provisional `operator_record_snapshot` (`kind`, `id`) returns a record,
revision, seen revision and state from one database snapshot.
`mark_operator_seen` takes the same kind and ID plus the revision actually
displayed; it never lowers a newer marker. `operator_seen_state` reads state
alone and cannot establish which version an operator saw. Terminal
live terminal verification remains open. The grouped decision and resurfacing queues,
group-member pages,
operator inbox page and notice page accept `include_seen: true` to return
snapshot-consistent `operator_seen` metadata; omitting it preserves the prior
shape. Inbox metadata is supplied only for the operator recipient. `kind` is `decision`,
`message` or `notice`; message state is limited to the operator's addressed
inbox and is distinct from recipient read/handled state.

### Shared work (separate from channel messages)

Use `aviary call ADDRESS JSON` with these operations. `submit_work` accepts `{"op":"submit_work","work":{"identity":"unique-work-id","body":"Build the artifact","context":"optional context","activity":"optional-reference"}}` and returns `{"id":ID}` after durable commit. Retry the exact operation with the same identity after an unknown result. `work_page` accepts an offset (default 0) and returns active `items` with ID, identity, bounded body preview, `available`/`claimed` status, claimant and generation, plus `next_offset`; pages contain at most 100 entries and are separate snapshots. `get_work` returns the retained item and its current state, including resolved result.

`get_work_policy` returns the deployment policy; `set_work_policy` takes `policy` of `single` or `multiple`. The default is `single`. A submission snapshots the current policy; changes affect new items only, including when existing items have active claims. `work_page` includes each item's policy. Existing pre-upgrade items remain single-claim.

`claim_work` takes `id`, nonempty `participant` label and unique `identity`; each accepted claim receives a generation. Identical retries return the original receipt with a `current` flag. In single mode one active claimant is allowed, and the existing `recover_work` operation explicitly releases that claim. In multiple mode distinct participants can hold claims concurrently; `get_work` returns the item's policy and a generation-ordered `claims` array including active, completed, released and recovered claims and retained results. `recover_claim` requires `id`, `participant`, `generation` and unique `identity`, and releases only that active claim; legacy `recover_work` is rejected for multiple mode. `release_work` uses the same participant, generation and action identity to release its own active claim.

`resolve_work` takes `id`, participant, generation, unique identity and nonempty result. In single mode it resolves the item. In multiple mode it completes that claim, and the first completion closes the item to new claims. The item resolves once no active claims remain and at least one claim has completed; releasing or recovering the last active claim can therefore finish the item if another claim already completed. Completed results remain in `get_work`; if all claims are released or recovered before any completion, the item becomes available again. The `resolved` field on each action receipt records the outcome of that action and does not change on retry. Reuse each action identity only for an identical operation. Stale generations and competing transitions are rejected. Claims are not reclaimed automatically and survive restart. Participant labels are routing labels, not authentication or authorization. These operations never create or alter the `all` channel, and `send_message` group fan-out remains unchanged. The unpaged multi-claim detail can exceed the response frame for a sufficiently large claim history.

The table lists the JSON object supplied to `call` and the success result. Strings described as required must be nonempty. An `id` is a numeric record ID returned by the service. Payload structs reject unknown fields; the outer operation envelope is provisional. Fields marked optional may be omitted. A field shown as `null` in a result is JSON null.

| Operation | Input object | Success result and notes |
| --- | --- | --- |
| Service identity | `{"op":"service_info"}` | Returns service name, protocol version, canonical database path, current process ID and `build` version/revision. The optional revision is supplied at build time and null when unavailable. This is an operational identity check, not authentication. |
| Overview | `{"op":"overview"}` | Returns `{"decisions":N,"messages":N,"notices":N}` from one database snapshot: unanswered decisions, retained messages addressed to `operator`, and undismissed completion notices. Messages are not an unread count. |
| Pending decision count | `{"op":"decision_count"}` | Returns `{"count":N}` for all unanswered decisions, including deferred ones. |
| Manage project | `{"op":"create_project","id":"launch","description":"Launch","status":"in_progress","priority":4}` | `update_project` takes the same fields for an existing project. State is `in_progress`, `blocked` or `completed`; priority is 0–5. `associate_decision` takes a decision `id` and `project_id`, which can be null to remove the link. |
| List projects | `{"op":"list_projects"}` | Each project includes state, priority, associated decision count, latest reported `owners`, `latest_update` and `reported_at`, and the lowest-ID `pending_decision` or null. Missing reports have null owners, update and time. This legacy operation is unpaged and may exceed a response frame. |
| List active projects | `{"op":"active_projects_page","offset":0}` | Returns the same project fields for non-completed projects in descending priority, then ID order. Follow `next_offset`; pages are bounded by item count and response size. Pages are independent snapshots and may shift during concurrent changes. Upgrade the service before using this operation. |
| Report agent status | `{"op":"report_agent_status","identity":"unique-report","agent":"a","status":"building"}` | Returns `id`, `agent`, `status` and `reported_at`, an integer Unix timestamp in seconds assigned by the service. Each report requires a new deployment-wide identity; retry the exact report with the same identity after an unknown outcome. An old retry returns its original timestamp without replacing a newer report. Agent and identity are limited to 256 UTF-8 bytes, status to 4096; all must contain non-whitespace. |
| List agent statuses | `{"op":"agent_status_page","offset":0}` | Returns `agents` and `next_offset`, at most 100 entries per page. Each entry has `agent`, `status` and `reported_at`; the latter two are null when no report exists. Known labels are channel members other than `operator`, decision requesters, completion-notice authors, status reporters, and owners named in retained project, shared and independent work reports, including earlier reports. Pages are separate snapshots, and a change in known labels can shift offsets. Status is self-reported; the timestamp is service wall-clock time, not a connectivity or health guarantee. |
| Report project work | `{"op":"report_project_work","identity":"unique-report","project_id":"launch","owners":["agent-a","agent-b"],"update":"Waiting for review"}` | Returns `id`, `project_id`, `owners`, `update`, and service-assigned `reported_at` (Unix seconds). The project must exist; 1–64 distinct nonempty owner labels are required, each at most 256 UTF-8 bytes. The identity is at most 256 bytes and the nonempty update at most 4096 bytes. A retry with the same identity and exact payload returns its original receipt and does not supersede later reports; conflicting reuse is rejected. |
| Submit decision | `{"op":"submit","request":REQUEST}` | `{"id":ID}`; see decision fields below. |
| Get decision | `{"op":"get","id":ID}` | `{"id":ID,"answer":null}` while pending, or an answer object below. |
| List decision queue | `{"op":"decision_queue","offset":0}` | Returns pending requests in descending importance and position order, each with `id`, `request`, `importance`, opaque `position`, `version`, and nullable `received_at` in Unix seconds; `next_offset` traverses bounded pages. `newest_id` is the highest submitted decision ID or null. Pages are not one snapshot. |
| List grouped decisions | `{"op":"grouped_decision_queue","offset":0}` | Returns one representative for each exact-content group with pending decisions, plus `pending_count` and `total_count` including answered originals. The highest effective priority and then queue position select the representative and group position. The original `decision_queue` remains individual. |

| Read a low-priority grouped queue | `{"op":"filtered_grouped_decision_queue","max_importance":1,"offset":0}` | Read-only view of groups with a pending member at or below the supplied 0–5 effective priority. The representative is the highest-priority eligible member, then queue position; counts still describe the full group. Follow `next_offset`. Upgrade the service before using this operation; older services do not support it. |
| Inspect a decision group | `{"op":"decision_group_page","id":ID,"offset":0}` | Returns bounded `members` pages including each original request, its requester, ID, receipt time and answer or null. Any original ID can identify the group, including an answered member. Follow `next_offset`; pages are independent snapshots. |
| Read resurfacing policy | `{"op":"resurfacing_policy"}` | Returns `interval_seconds` (null means disabled) and `max_importance`. This service-side prototype is disabled by default. |
| Set resurfacing policy | `{"op":"set_resurfacing_policy","interval_seconds":3600,"max_importance":1}` | Set a positive interval in seconds and an effective-importance ceiling from 0 to 5; null interval disables resurfacing. |
| Read due decisions | `{"op":"resurfacing_page","offset":0}` | Returns bounded `requests` pages of pending eligible decisions, with service-time `anchor`; follow `next_offset`. `interval_seconds`, `max_importance`, `unknown_anchors` and `next_due_seconds` describe the policy, excluded missing/future anchors and seconds until the next time-driven eligibility change. Unknown or future anchors are excluded. Each page is an independent snapshot. |
| Read grouped due decisions | `{"op":"grouped_resurfacing_page","offset":0}` | Returns one oldest-due representative per exact-content group, with `due_count`, `pending_count` and `total_count` including answered originals. Policy and timing metadata match `resurfacing_page`. Acknowledgment and answers affect only the displayed original; the individual read remains available. |
| Acknowledge resurfacing | `{"op":"acknowledge_resurfacing","id":ID,"identity":"unique-action"}` | For a currently due item, schedule its next period without answering it. Identical retries retain the original effect; changed identity reuse fails. |
| Defer decision | `{"op":"defer_decision","id":ID,"identity":"unique-action"}` | Returns `{"id":ID,"event_id":EVENT_ID}` after atomically moving the pending request to the bottom of its importance group and recording a deferral event. Identical retries with the same identity return the same event. |
| Swap decisions | `{"op":"swap_decisions","first":A,"first_version":VA,"second":B,"second_version":VB,"identity":"unique-action"}` | Atomically swaps equal-importance pending decisions if both versions match the queue listing. A stale version or changed priority is rejected. Identical retries retain the result. |
| Decision events | `{"op":"decision_events","agent":"a","after":0}` | Returns retained `events` with increasing IDs, each containing `id`, `request_id`, and `kind`. If `next_after` is non-null, continue from that cursor. Labels route; they do not authenticate. |
| Decision status | `{"op":"decision_status","id":ID,"after":0}` | Returns `id`, current `answer`, and the first `deferred_event` after the cursor, or null. An answer takes precedence when using the CLI waiter. |
| Set priority | `{"op":"set_importance","id":ID,"importance":N}` | `{"id":ID,"importance":N}`; N is 0–5 and the request must be pending. |
| Legacy decision queues | `{"op":"list_page","deferred":false,"offset":0}` | Compatibility-only active/deferred view of the old flag; `list`, `list_deferred`, and `set_deferred` retain old semantics. Use `decision_queue` and `defer_decision` for the single queue and requester events. |
| Answer suggestion | `{"op":"answer","id":ID,"index":N}` | `{"id":ID}`; index is the **original zero-based** option index. A later `get` includes `"answer":{"type":"suggested","index":N,"value":"..."}`. |
| Answer custom | `{"op":"answer_custom","id":ID,"value":"text"}` | `{"id":ID}`; value must be nonempty. A later `get` includes `"answer":{"type":"custom","value":"text"}`. |
| Correct an answer | `{"op":"submit_correction","identity":"unique-correction","decision_id":ID,"text":"revised guidance"}` | For an answered decision, retain exact correction text and the original requester's label without changing the original answer. Returns correction `id` and `decision_id`; identical retries return the same ID and conflicting identity reuse fails. Multiple corrections are retained in ID order. |
| Read correction | `{"op":"get_correction","id":ID}` | Returns the linked decision ID, recipient, text, original answer, creation time and nullable acknowledgment time. A null acknowledgment is not proof of nondeliverability. |
| Discover corrections | `{"op":"corrections_page","recipient":"a","after":0}` | Returns retained corrections in ID order; process each before saving its ID and follow `next_after` when non-null. Reads do not acknowledge. The cursor is exclusive and scoped to the database and recipient. |
| Decision corrections | `{"op":"decision_corrections_page","decision_id":ID,"offset":0}` | Returns linked corrections and original answers in bounded pages; follow `next_offset`. Pages are independent snapshots. |
| Acknowledge correction | `{"op":"acknowledge_correction","identity":"unique-action","id":ID,"participant":"a"}` | Records an acknowledgment for the captured recipient label and returns `acknowledged_at`. Identical retries retain the result; a different participant or conflicting identity is rejected. This is a client claim, not authentication or evidence of action. |
| Create channel | `{"op":"create_channel","channel":{"name":"team","members":["a","b"]}}` | `{"channel":{"name":"team","members":["a","b"]}}`. Names and members must be nonempty, members unique. Membership is sorted and immutable; identical creation is idempotent. |
| Send message | `{"op":"send_message","message":MESSAGE}` | Returns `id`, `audience_size` for the retained recipient snapshot and `listener_presence: "unknown"`. Identical retries return the same ID and audience size. The audience count is durable acceptance, not proof of a listener or reading; older services return only `id`. Upgrade strict response decoders with the service. See message fields below. |
| Send source-linked follow-up | `{"op":"send_followup","identity":"unique-id","kind":"decision","source_id":ID,"recipient":"agent-a","body":"Please continue"}` | Atomically sends a message to the original agent on channel `all` and records the source link. `kind` is `decision` or `notice`; `recipient` must equal the retained source agent, and both that label and `operator` must belong to `all`. Missing or incompatible routing fails without group delivery. Retry an uncertain outcome with the same identity and exact fields. The source's activity, if present, is copied. |
| Send peer follow-up | `{"op":"send_peer_followup","identity":"unique-id","parent_id":ID,"sender":"a","body":"Please clarify"}` | Adds a reply-expecting direct request to the two-party exchange containing the parent request or response. Returns `id`, `root_id` and `parent_id`. The other original participant receives it; channel, context and activity are inherited. Retry an uncertain outcome with the same identity and exact fields. |
| Read peer exchange | `{"op":"peer_exchange_page","id":ID,"offset":0}` | From any request or correlated response in the exchange, returns `root_id` and ID-ordered `messages` with `kind`, `parent_id` and `message`; follow `next_offset` while non-null. Pages are independent reads. A large inherited context plus follow-up body can exceed the version-1 response limit; use a version-2 client. A reply is still submitted with `reply_message` and retrieved with `get_message_response`. |
| Read follow-up source | `{"op":"get_followup","id":MESSAGE_ID}` | Returns `{"id":MESSAGE_ID,"source":{"kind":"decision","id":SOURCE_ID}}` (or kind `notice`); a message without a follow-up link returns an error. History pages also include the source and linked messages in their respective sections. |
| Read inbox | `{"op":"inbox_page","participant":"b","offset":0}` | `{"messages":[{"id":ID,"message":MESSAGE}],"next_offset":N_OR_NULL}`. `inbox` gives the unpaged array. Reads do not remove messages. |
| Inspect message state | `{"op":"message_state","id":ID,"participant":"b"}` | Returns `id`, `participant`, and `state` (`unread`, `read` or `handled`). A message is initially unread for each recipient independently. Non-recipients receive an error; labels route and do not authenticate. |
| Inspect message recipients | `{"op":"message_receipts_page","id":ID,"offset":0}` | Returns `id`, the retained `audience_size`, `recipients` and `next_offset`. Each recipient has `participant` and `state`: `read`, `handled`, or `unacknowledged` when no state was recorded. Pages contain at most 100 recipients and are separate read snapshots; follow `next_offset`. Missing acknowledgment does not establish that a recipient ignored or failed to receive a message. The audience is the snapshot at acceptance, not listener presence. Upgrade the service before using this additive operation. |
| Mark message state | `{"op":"set_message_state","id":ID,"participant":"b","state":"read"}` | Set `read` or `handled` after processing; returns the effective state after durable commit. Transitions only move forward. Repeating a transition or requesting `read` after `handled` has no additional effect; no action identity is needed. Merely retrieving or replying does not change state. |
| Handle with optional reply | `{"op":"handle_message","identity":"unique-action","id":ID,"participant":"b","reply":"Done"}` | Atomically marks that recipient handled and, if `reply` is supplied, creates a linked message addressed to the original sender. Omit `reply` for no reply; an empty reply is invalid. Returns `id`, `participant`, `state` and nullable `reply_id`. Retry an uncertain result with the exact same identity and payload; a different handling action for the same recipient is rejected. Group recipients can each handle and reply independently. For a direct request expecting a response, the reply is also available through `get_message_response`; a previously accepted response prevents a second. History links the reply to its original message. |
| Find unhandled messages | `{"op":"pending_inbox_page","participant":"b","offset":0}` | Returns unhandled `messages` with each item's `id`, `message`, and `state`, plus `next_offset`. Traverse until null; pages are independent snapshots, so handling or arrival can shift later offsets. Reads are non-destructive. |
| Read next inbox message | `{"op":"inbox_next","participant":"b","after":0}` | `{"message":{"id":ID,"message":MESSAGE}}`, or `{"message":null}`. `after` is an exclusive retained-message ID. |
| Search records | `{"op":"search_records","query":"text"}` | Returns up to 25 `items` with `kind`, `id` and bounded `sender`, `body` and `context` previews. Searches retained decisions (including answers), messages and notices, including dismissed notices. Use the returned `next_after` object as `after` on the next request. Results sort by kind (decision, message, notice), then ID. Matching is a literal substring with ASCII-only case folding; the query must contain non-whitespace and be at most 256 Unicode scalar values. Pages are separate snapshots; concurrent changes can affect traversal. |
| Search messages | `{"op":"search_messages","query":"text","after":0}` | Returns at most 25 retained messages with `id`, `sender`, `body`, and `context` previews, and `next_after` as a message-ID cursor or null. The query is a literal substring of body, sender, context or activity, with ASCII-only case folding; it must contain non-whitespace and be at most 256 Unicode scalar values. `after` defaults to zero. Pages are separate snapshots; new higher-ID messages can appear on later pages. |
| Reply | `{"op":"reply_message","reply":{"identity":"unique-reply","request_id":ID,"sender":"b","body":"done"}}` | `{"id":REPLY_ID,"request_id":ID}`. Only the addressed label may supply one reply to a direct request. |
| Get reply | `{"op":"get_message_response","id":ID}` | `{"id":ID,"response":null}` while waiting, or `{"id":ID,"response":{"id":REPLY_ID,"message":MESSAGE}}`. |
| Submit notice | `{"op":"submit_notice","notice":{"identity":"unique-notice","agent":"a","work":"build","result":"passed","activity":"task","priority":3}}` | `{"id":ID}`. `identity`, `agent`, `work`, and `result` are nonempty; `activity` and integer `priority` 0–5 are optional. A missing priority is unspecified. |
| Read notice order | `{"op":"notices_page","offset":0,"include_order":true}` | Returns notice pages with `order_version` for each item. Open notices sort by priority 5 through 0, then unspecified; ties start in submission order. Follow `next_offset`; pages are independent snapshots and concurrent changes can shift them. Omit `include_order` for the earlier response shape. |
| Swap notices | `{"op":"swap_notices","first":1,"first_version":0,"second":2,"second_version":0,"identity":"unique-swap"}` | Swap two open notices of equal priority, including two unspecified notices, using versions read from `notices_page`. A stale version, dismissed target, or priority boundary is rejected; refresh before preparing a new action. Retry an uncertain result with the identical identity and fields. Upgrade the service before using these operations. |
| Report shared work | `{"op":"report_shared_work","identity":"unique-report","id":1,"owners":["a"],"status":"blocked","update":"Waiting for input","decision_id":2}` | Records an explicit meaningful update for an unresolved shared-work item; status is `in_progress` or `blocked`. `decision_id` is optional. Matching retries return the original report and time; changed reuse conflicts. |
| Shared-work reports | `{"op":"shared_work_reports_page","offset":0}` | Pages unresolved shared work with its latest explicit report and pending linked decision. Null report fields mean unknown; claim state does not imply a report. Follow `next_offset`. A single large item can exceed a version-1 response; version 2 supports the larger response limit. |
| Report independent work | `{"op":"report_independent_work","identity":"unique-report","work_key":"task-1","description":"Investigate","owners":["a"],"status":"blocked","update":"Waiting","decision_id":2}` | Records an explicitly reported work item outside projects and shared work. `owners`, `status` and `decision_id` are optional; status is `in_progress`, `blocked` or `completed`. Each update requires a new stable identity. |
| Independent work | `{"op":"independent_work_page","offset":0}` | Pages latest reports by work key, excluding completed work. Missing owners or status mean unknown. Follow `next_offset`; pages are independent snapshots. |
| Read notices | `{"op":"notices_page","include_dismissed":false,"offset":0}` | `{"notices":[{"id":ID,"notice":NOTICE,"dismissed":false,"received_at":TIME_OR_NULL}],"next_offset":N_OR_NULL}`; receipt time is Unix seconds. Inputs default to false/zero; `list_notices` is unpaged. |
| Dismiss notice | `{"op":"dismiss_notice","id":ID}` | `{"id":ID,"dismissed":true}`. The record remains available when dismissed notices are included. |
| Read history | `{"op":"history","kind":"decision","id":ID}` | `{"root":{"kind":"decision","id":ID},"activity":STRING_OR_NULL,"decisions":[...],"messages":[...],"outcomes":[...]}`; kind is `decision`, `message` or `notice`. |
| Page history | `{"op":"history_page","kind":"message","id":ID,"section":"messages","offset":0}` | `{"id":ID,"section":"messages","messages":[...],"next_offset":N_OR_NULL}`. Section is `decisions`, `messages`, or `outcomes`; traverse each separately. Offset defaults to zero. Optional `root_first: true` puts a root first in its matching section; remaining records retain ID order. |
| Recover notice dismissal | `{"op":"history_page","kind":"notice","id":ID,"section":"outcomes","offset":0,"root_first":true}` | The first outcome is the requested notice, including its `dismissed` flag. Confirm the ID; dismissal does not prove an action was performed. An error is not a dismissal status. |

Grouped decision and grouped resurfacing results include the representative's
optional `project_description` alongside `project_id`. The description is
limited to 256 Unicode characters plus an ellipsis when longer. It can be absent
when context is unavailable or a near-limit request leaves no frame space;
clients should retain the decision and show that context is unavailable. Older
services do not supply this field.

A `REQUEST` contains required `identity`, `agent`, `question`, and `options` (an array of nonempty strings, possibly empty). Optional `importance` is 0–5 and defaults to zero. Optional `explanation`, `context`, `activity`, and `action_detail` are strings; if supplied, activity and action detail cannot be empty. Use `action_detail` for the exact command or dialog relevant to a decision. The terminal displays its control characters and backslashes as escapes; the retained value remains unchanged. Aviary records the answer and does not execute the detail. A zero-based `recommendation`, when supplied, must be in range and accompanied by a nonempty `reason`. A nonempty `reason` may also be supplied alone as agent context; empty reason strings are invalid. The operator explicitly confirms the selected answer.

A `MESSAGE` contains required `identity`, `channel`, `sender`, `target`, and `body`; the first three and body are nonempty. `target` is `{"kind":"participant","name":"b"}` or `{"kind":"group"}`. The sender and direct target must be channel members. A group snapshots all members except the sender and must have at least one recipient. Optional `context` and `activity` carry caller-supplied text; `expects_reply` defaults to false and can be true only for a direct target. A reply inherits the request's channel, context and activity and appears in the original sender's inbox.

History groups records with the same nonempty activity and also includes direct request/reply links for a message root without activity. Decisions are `{"id":ID,"request":REQUEST,"answer":ANSWER_OR_NULL}`; messages include `id`, `message`, `reply_to` and, for a linked follow-up, an optional `source` with `kind` and `id`; outcomes are `{"id":ID,"notice":NOTICE,"dismissed":BOOL}`. The source can be omitted if a near-limit message leaves insufficient response space; `get_followup` retrieves the retained link separately. Older services omit this field. Each section is ordered by its own record ID, not a global chronology. A page and its root lookup use one read snapshot, but separate pages do not: concurrent changes can shift offsets. Start at offset zero and follow `next_offset` until null. Unpaged operations and records imported from older databases can exceed a response frame. No page traversal or terminal aggregation is a guarantee of bounded total process memory.

## Executable local example

Run the following only against a disposable, trusted deployment. It creates uniquely named records, explicitly answers a decision to demonstrate the machine-readable result, sends a direct agent request and reply, and checks linked history. Replace the example actor actions with your own operator and agents in real use.

```python
import json
import os
import subprocess
import uuid

address = os.environ["AVIARY_ADDR"]
key = "example-" + uuid.uuid4().hex
channel = key + "-channel"
activity = key + "-activity"


def call(operation):
    completed = subprocess.run(
        ["aviary", "call", address, json.dumps(operation)],
        check=True, text=True, capture_output=True,
    )
    return json.loads(completed.stdout)


call({"op": "create_channel", "channel": {"name": channel, "members": ["a", "b"]}})
decision = {"identity": key + "-decision", "agent": "a", "question": "Proceed?", "options": ["No", "Yes"], "recommendation": 1, "reason": "Ready", "activity": activity}
decision_id = call({"op": "submit", "request": decision})["id"]
assert call({"op": "submit", "request": decision})["id"] == decision_id
assert call({"op": "get", "id": decision_id})["answer"] is None
call({"op": "answer", "id": decision_id, "index": 1})
answer = call({"op": "get", "id": decision_id})["answer"]
assert answer == {"type": "suggested", "index": 1, "value": "Yes"}

message = {"identity": key + "-message", "channel": channel, "sender": "a", "target": {"kind": "participant", "name": "b"}, "body": "Check this", "expects_reply": True, "activity": activity}
message_id = call({"op": "send_message", "message": message})["id"]
assert call({"op": "get_message_response", "id": message_id})["response"] is None
reply = {"identity": key + "-reply", "request_id": message_id, "sender": "b", "body": "Checked"}
reply_id = call({"op": "reply_message", "reply": reply})["id"]
assert call({"op": "reply_message", "reply": reply})["id"] == reply_id
assert call({"op": "get_message_response", "id": message_id})["response"]["message"]["body"] == "Checked"
call({"op": "submit_notice", "notice": {"identity": key + "-notice", "agent": "b", "work": "Check", "result": "Done", "activity": activity}})
history = call({"op": "history", "kind": "decision", "id": decision_id})
assert history["activity"] == activity
assert history["messages"][0]["id"] == message_id
assert history["messages"][1]["id"] == reply_id
assert history["outcomes"][0]["notice"]["result"] == "Done"
print(json.dumps({"decision_id": decision_id, "answer": answer, "message_id": message_id, "reply_id": reply_id}))
```
