---
name: aviary
description: Uses the Aviary CLI for agent inboxes, requested replies, human decisions and work reports on a configured trusted deployment.
---

# Aviary

Use the installed `aviary` CLI and configured `host:port` address. The CLI accepts one JSON operation with `aviary call ADDRESS JSON`, prints JSON on success, and exits nonzero on error. Run `aviary skill --reference` for the bundled operation reference and current schemas.

For ongoing coordination, follow **Supervise an agent inbox** below. Use a single owner for delivery and recovery.

Aviary separates three kinds of work:

- **Decisions** are actionable questions for the operator. Submit one only when human judgment or authorization is needed. The operator's answer is explicit; a recommendation is not an answer.
- **Messages** are targeted communications between participants or groups. They appear in the recipient's inbox, not the decision queue.
- **Work reports** carry progress, blockers, and results. Report managed work on its project, queue work on its shared task, and standalone work as independent work.
- A decision may include a nonempty `action_detail` string with the exact command or dialog the operator needs to inspect. Aviary records the answer; the caller remains responsible for any action.
- For unresolved shared work, `report_shared_work` can record an explicit owner list, `in_progress` or `blocked` state, meaningful update, and optional linked decision. Use a fresh stable identity for each report and retry an uncertain result with the same content. `shared_work_reports_page` lists latest reports; unreported fields are unknown.
- Work outside a project or shared queue may be reported with `report_independent_work`: provide a stable `work_key`, description, meaningful update and a fresh report identity. Owners, `in_progress`/`blocked`/`completed` status and linked decision are optional. `independent_work_page` returns latest non-completed reports; absent owners or status are unknown.

For capability discovery, `publish_capabilities` records a participant or
existing channel group's self-reported capability snapshot; use a fresh
identity for each changed snapshot and retry an uncertain report unchanged.
`discover_capabilities` finds exact, case-sensitive matches across bounded
pages. An empty snapshot withdraws earlier capabilities. Declarations do not
prove presence, authority or successful delivery; availability is unknown.
On a compatible service, set `observe_listener:true` to request a separate
participant `listener_observation` of `observed` or `unknown`. An observation
is an unauthenticated, potentially stale inbox subscription, not proof of
availability, delivery or action; groups remain unknown. Older services reject
the opt-in field, so omit it when using them.
Capability publications and withdrawals may be retained with `outbox-stage`.
Send previously unaccepted snapshots for the same label in intended order;
the last accepted snapshot is discoverable. A retry of an already accepted
identity returns its old receipt without restoring an older snapshot.
See `aviary skill --reference` for operation shapes and limits.

To delegate work directly, use `delegate_work` with the channel, sender,
recipient, stable work key, requested capability and task. The capability is
advisory. The recipient can use `respond_delegation` with the request ID,
matching work key, status and result. Track the reply by request ID or use
`get_message_response` for a single lookup. Validate its version, kind and
work key: legacy generic replies can contain arbitrary text. Status is a
participant's report, not an update to a work record. Retry uncertain calls
with their original identity and fields. These operations need an upgraded
service; participant labels and structured markers do not authenticate anyone.

A decision may include a nonempty `reason` as agent context even when it has no recommendation. If you provide a `recommendation`, also provide a nonempty `reason` explaining it; the index must identify an existing option. The operator can inspect standalone reason/context in full decision details.

When authoring a decision, name the actor in the question and in each choice:
each offered choice must say who will do what. For a pause, name the work
being paused and, when known, what would let it resume. Omit generic choices
such as “Yes,” “No,” “Revise the plan,” or “Other.” Offer only the concrete
directions available, even if that leaves one or zero suggested options.
The built-in custom answer lets the operator supply a different direction.

For example, ask “What should agent-a do with the release checks?” Offer
“Agent-a reruns the release checks now” or “Agent-a pauses release checks
until the operator reviews the failure log.” A custom answer could say
“Agent-a reruns the integration checks only.” Apply this guidance to new
requests and revision proposals. Preserve submitted questions, choices, and
operator answers exactly as received.

Pending decisions have importance 0–5 (default 0). Higher importance appears first; items of equal importance retain their queue order. The operator can change importance, and deferral keeps a decision pending while moving it to the bottom of its importance group. Post informational updates on the work record. For an action on a managed project, use `submit_project_decision` with the project ID and the usual decision request. A project blocker can have both a work update and a linked decision.

Suggest importance based on consequences and blocked work, not urgency alone. As an example, 0 can suit routine review, 2 ordinary follow-up, 4 consequential blocked work, and 5 a critical blocker; these are guidance, not a mapping from any external ticket system. The operator's override takes precedence. Report discovered failures plainly so the operator can choose a concrete response. Put a preferred option in the structured `recommendation` field with its `reason`, rather than adding recommendation markers to option text. A default selection is never a submission.

## Submit and retrieve a decision

Give every new submission a fresh deployment-wide `identity`; retain it with the exact content. If the result is unknown after timeout or disconnect, retry the same operation with the same identity and content. An identical retry returns the original ID; changed content with that identity fails. Set `AVIARY_ADDR`, `AVIARY_KEY`, and `AVIARY_AGENT` for these examples.

```sh
request=$(python3 -c 'import json,os; agent=os.environ["AVIARY_AGENT"]; print(json.dumps({"op":"submit","request":{"identity":os.environ["AVIARY_KEY"],"agent":agent,"question":f"Should {agent} publish the report?","options":[f"{agent} holds the report unpublished until the operator reviews it",f"{agent} publishes the report"],"importance":4,"recommendation":1,"reason":"The report checks passed"}}))')
accepted=$(aviary call "$AVIARY_ADDR" "$request")
printf '%s\n' "$accepted"
id=$(printf '%s' "$accepted" | python3 -c 'import json,sys; print(json.load(sys.stdin)["id"])')
aviary call "$AVIARY_ADDR" "{\"op\":\"get\",\"id\":$id}"
```

`get` returns `answer: null` while pending. Register ongoing requests with `track decision ID` below. For a standalone wait, use `aviary wait ADDRESS ID` for an answer, deferral or explicit supersession. A deferral is not an answer; retain its `deferred_event` ID and resume with `aviary wait ADDRESS ID --after-event EVENT_ID`. A `superseded_message_id` is not an answer or approval: read that linked message through the recipient inbox or `history_page` with kind `message`, section `messages`, that ID and `root_first: true`. Older `get` and `decision_status` calls return an explicit error for superseded decisions. Do not answer on the operator's behalf unless explicitly authorized.

When a decision concerns an existing managed project, associate it when that context would help the operator: after submission, call `associate_decision` with the decision `id` and the existing `project_id`. The association is optional; decisions without a relevant project remain valid. A linked decision uses the project's default importance unless the operator has set an explicit override. See `aviary skill --reference` for the operation shape and project management commands.

An answer may later receive a linked correction. Keep a separate last-processed correction ID for this service and requester label. Read `corrections_page` with `recipient` and `after`, or use `aviary wait-correction ADDRESS PARTICIPANT --after ID` after draining the page. Process each correction in ID order and explicitly call `acknowledge_correction` with its ID, your participant label and a fresh action identity; retain and retry that same identity and payload after an uncertain acknowledgment. Advance the cursor only after processing and resolving the acknowledgment. Reads do not acknowledge, and acknowledgment does not prove that an external action was changed or reversed. The original answer remains retrievable. Older clients do not discover corrections automatically; use the matching upgraded service and CLI. See `aviary skill --reference` for the operation shapes.

Operators can inspect `unanswered_messages_page` for direct messages awaiting
a response. Absence of a response is not evidence of delivery failure. When a
sender has a concrete known rejection, it can use `report_delivery_rejection`
to report the sender, recipient, original submission identity, work context
and observed reason as an operator notice. This specialized operation has no
priority field. Use a fresh report identity and
retry an uncertain report unchanged. Do not label a timeout or
lost acknowledgment as a confirmed rejection: retain and retry the original
identity. A notice is a participant's report, not independent proof. A report
can be submitted only when the service is reachable; it can be retained with
`aviary outbox-stage` and retried unchanged after recovery.

Reply and linked follow-up receipts may include the retained `audience_size`
and `listener_presence: "unknown"`; older services omit these fields. An
audience is a routing snapshot, not proof of an active listener, reading or
action. Retry an uncertain submission with its original identity and fields.

For a continuing two-agent direct exchange, use `send_peer_followup` with a fresh identity, an existing request or response as `parent_id`, your participant label as `sender`, and the new request body. The service routes it to the other original participant and preserves the root's channel and context. Answer each follow-up with `reply_message`; use `peer_exchange_page` from any exchange message to inspect the linked requests and responses. Retry an uncertain submission with the same identity and fields. See `aviary skill --reference` for operation shapes; labels route traffic but do not authenticate participants.

## Report a project result

For an existing managed project, set `AVIARY_PROJECT` and use a fresh report
identity. Supply your participant label as `author`, the responsible owners,
an update, and the final result or artifact references.

```sh
report=$(python3 -c 'import json,os; agent=os.environ["AVIARY_AGENT"]; print(json.dumps({"op":"report_project_work","identity":os.environ["AVIARY_KEY"],"project_id":os.environ["AVIARY_PROJECT"],"owners":[agent],"author":agent,"update":"Build finished","result":"Passed; artifact: build.tar"}))')
aviary call "$AVIARY_ADDR" "$report"
```

An authorized contributor can then mark the project completed with
`update_project`. The operator can find the result in Completed projects.
For standalone work, use `report_independent_work` with `status:"completed"`
and put the final result in `update`. Complete shared work using its claim
and completion workflow. An earlier accepted notice can still be recovered by
identical retry or history lookup.

A linked decision revision proposal arrives as a reply-expecting inbox message
whose body starts with `Aviary decision revision proposal v1:` and a newline,
followed by JSON containing the proposed fields. Use `get_followup` on the
message ID to inspect its source decision. With the ID obtained from your inbox,
inspect the retained proposal and its decision link with:

```sh
aviary inspect-proposal "$AVIARY_ADDR" "$AVIARY_AGENT" "$AVIARY_MESSAGE_ID"
```

The JSON output contains `message_id`, `decision_id`, the proposed fields and
the original request and recorded answer (or null). Message, link and original
are separate reads; the answer is a snapshot that may change immediately. It
verifies the retained target, proposal shape and source link; it does not change
or answer the original. To acknowledge or discuss the proposal, send a
`reply_message` using the message ID, your participant label and a fresh stable
reply identity. The marker and participant labels are not authentication.
See the CLI reference for the operation and retry contract.

For an outbound communication that must survive service unavailability, use
`aviary outbox-stage FILE ADDRESS JSON` before sending, then
`aviary outbox-send FILE`. Stage accepts `send_message`, `submit`, `submit_project_decision`, `reply_project_report`, `report_delivery_rejection`, `reply_message`, `send_followup`, `request_clarification`, `propose_decision_revision`, `supersede_decision`, `send_peer_followup`, `submit_correction`, `delegate_work`, and `respond_delegation` operations and retains
the exact identity and destination in a private local file. A failed or
interrupted send may have an unknown outcome; retry the unchanged file against
the same service database. Record the returned acceptance receipt before
removing the file. Retention and acceptance do not mean the recipient read it.
See the CLI reference for limits and failure details.

The outbox can also retain `set_message_state` for an addressed recipient. Repeating the same read or handled transition is safe because state advances monotonically; a retried read may return handled. The action has no submission identity, and its receipt records only the recipient state, not proof of external work.

The outbox also retains `submit_work`, `claim_work`, `release_work`,
`recover_work`, `recover_claim`, and `resolve_work`. Save the claim's returned
generation and participant for subsequent fenced actions. A retried claim's
`current:false` means the original claim no longer applies; `resolved:false`
on a multiple-claim completion means other claims remain. Retrying an old
receipt does not make its claim current again.

The outbox can retain `report_agent_status`, `report_project_work`,
`report_shared_work`, and `report_independent_work`. Deliver unaccepted updates
for the same target in intended order: an older report first accepted after a
newer one becomes the latest. Identical retries of an accepted report do not
create another update. Referenced records are validated by the service on send.

## Standing approval records

An operator can explicitly grant a standing approval for one exact participant
label and action-class label with a report-back instruction, or revoke a grant.
Use `check_standing_approval` for the current record and consult the CLI
reference for the grant, listing and revocation operations. A check is a
point-in-time record, not authentication or permission to bypass the caller's
user instructions, sandbox, approval policy or execution controls. The caller
must classify the action, enforce applicable permissions and report back as
instructed. Revocation does not cancel an action already underway.

A linked decision clarification arrives as a direct reply-expecting message.
Use `reply_message` with its message ID to respond; the reply is linked to the
original decision history. The decision may be answered separately while the
clarification is in flight. A reply does not change or retract that decision.

## Send and retrieve a message

The operator's default composer sends group messages to `all`. Aviary creates
this reserved group at startup with `operator` and retains its existing
members. At agent startup, enroll your own configured label before reading or
waiting on its inbox:

```sh
aviary join-all "$AVIARY_ADDR" "$AVIARY_AGENT"
```

Use the same label for enrollment and inbox operations. Repeat the command
after an uncertain outcome. A successful enrollment survives restarts and
disconnects. Subsequent group messages go to the other enrolled labels at
acceptance, including agents that are offline. Earlier messages keep their
original recipients. Ordinary channels use immutable membership. Shared work
has its own queue. Labels route messages and do not authenticate participants.

The message acknowledgment includes the accepted `audience_size` and `listener_presence: "unknown"` on current services. Opt-in message, linked-message, delegation, and handling-with-reply operations can request transient `listener_observation` and a count of distinct observed recipient labels; handling without a reply has no observed reply audience. `wait-inbox --announce-presence` advertises a participant-labeled subscription. The audience size is the committed recipient snapshot. An observation is unauthenticated connection evidence, not proof of delivery or reading, and unknown does not mean absent. Older services may omit the optional fields.

The channel must already include the sender and recipient. Set `AVIARY_KEY` to a fresh identity for this message, and set `AVIARY_CHANNEL` and `AVIARY_RECIPIENT`. Inbox reads do not remove messages.

```sh
message=$(python3 -c 'import json,os; print(json.dumps({"op":"send_message","message":{"identity":os.environ["AVIARY_KEY"],"channel":os.environ["AVIARY_CHANNEL"],"sender":os.environ["AVIARY_AGENT"],"target":{"kind":"participant","name":os.environ["AVIARY_RECIPIENT"]},"body":"Please review"}}))')
aviary call "$AVIARY_ADDR" "$message"
inbox=$(python3 -c 'import json,os; print(json.dumps({"op":"inbox_page","participant":os.environ["AVIARY_RECIPIENT"],"offset":0}))')
aviary call "$AVIARY_ADDR" "$inbox"
```

For manual inspection use `inbox_page` with `offset`, following `next_offset` until null. Use `decision_queue` to read pending decisions. For larger operations, pass JSON on stdin with `aviary call ADDRESS - < operation.json`.

## Supervise an agent inbox

Use the native workflow when the CLI and service support it. Enroll with
`join-all` above. Read `store` once from the intended deployment and save it
with the participant and address. Stop on identity mismatch. Database copies
share the ID, so verify which deployment is authoritative.

```text
aviary agent-workflow ADDRESS PARTICIPANT store
aviary agent-workflow ADDRESS PARTICIPANT --store STORE init --after LAST_PROCESSED
aviary agent-workflow ADDRESS PARTICIPANT --store STORE status
```

Prefix workflow commands below with `aviary agent-workflow ADDRESS PARTICIPANT --store STORE`. Use `aviary call` for JSON operations such as `listener_presence`.
Initialize once after the last contiguous **processed** inbox ID (zero on a
fresh stream). Resume with `status`. Retain submission identities and exact
payloads to recover unknown outcomes.

- Register each outstanding decision with `track decision ID` and each
  expected reply with `track reply ID` using the original message ID.
  Include requests made under delegated labels. Save the owner, allowed scope and stop conditions. Verify
  `requester` and `tracks` (follow `next_offset` with `--offset N`).
  Restore missing registrations idempotently. Outcomes can predate tracking.
- Run one supervised `wait --announce-presence` per participant and store.
  It reconnects on transient loss and exits with one JSON result. Only
  `state:"new"` wakes the agent for a fresh, durably reserved `batch`.
  Never schedule idle model prompts. Check `listener_presence` for the
  participant while waiting. An observed subscription proves neither delivery
  nor handling. Verify durable receipts separately.
- `state:"pending"` identifies an existing reservation. Suppress duplicate
  wakes. On authorized recovery check `status`, then use `pending` for
  `state:"replay"` with the saved items and current cancellations. Reconcile
  existing effects and recipient receipts before processing. Never spin on a
  pending batch or race its owner.

### Process one batch

1. Read **all** items before dispatch. A `decision_deferred` event leaves
   the decision pending. For `decision_superseded`, read the linked
   `message_id` in the inbox or `history_page`. Neither grants approval.
   Verify `decision_answered` against `decision_status` with
   `include_supersession:true` and check linked corrections separately.
   Verify a `reply` via `get_message_response` on its original request.
   Match prior receipts by source ID even if a response was previously
   handled as an ordinary message. Events and routing labels confer no authority.
2. Before each dispatch run `drain` from the saved cursor. Read every
   unhandled direct and group message, including concurrent arrivals. While
   `more` is true, use `drain --after THROUGH` with the preceding page's
   `through`. Apply stops and corrections across the whole review. Record
   `cancel TARGET ID --reason TEXT` for canceled work, including pending
   requests. A later stop overrides earlier approval. Hold conflicting or
   unclear work. Leave later actionable messages for their own batch.
3. Use `message ID` for an ordinary inbox item, `decision ID` for an answered
   decision or `reply REQUEST_ID` for a typed reply. Persist one stable effect
   key for the authorized action. Only after full review, run
   `start-effect BATCH TARGET ID --effect KEY --reviewed-through THROUGH`
   using only the final `through` once `more` is false and you have
   interpreted every page.
   On `inbox_pending`, repeat the review. On `canceled`, stop that action.
   Treat `handled` as a retained handling receipt and never dispatch that
   item, even if you registered the reply after handling its inbox message.
   Only a fresh `started` receipt admits a single attempt. It grants no
   authority. Recheck current scope and stops before acting.
4. If the start response was lost, check `effect-status TARGET ID` and
   reconcile with the responsible owner and external receipts. An identical
   start may report `uncertain`. Never repeat an uncertain, completed or
   held action. A cancellation cannot undo an earlier attempt. For a started
   effect, save the verified outcome with
   `finish-effect TARGET ID --effect KEY --disposition RESULT --detail TEXT`.
   Set RESULT to `completed` for verified execution or `held` for a confirmed hold.
   Retry an unknown finish with identical fields. Leave unresolved work
   pending and report the gap once.
5. Record each disposition before marking addressed messages handled with
   `set_message_state` or an authorized `handle_message` reply. Verify one
   receipt per ordinary message `id` or typed `inbox_id` for this participant.
   Use `ack BATCH` only for a fully reconciled batch, including deferrals
   alone. Retry the same batch ID on uncertainty. Verify `acknowledged` and
   `through`, check `status` and rearm unless stopped. Never substitute a
   drain boundary, message ID or event ID for the batch ID.

## Recover after an agent restart

On a native stream resume with `status` and the pending-batch procedure
above. Use this legacy fallback only for deployments known to lack native
workflow support. Never switch on transient failure or run both listeners.
The legacy inbox wait covers direct and group messages only. Reconcile
tracked outcomes separately on recovery and each wake. Use one supervised
listener, with no timed model prompts.

Keep the service database identity, participant label, last **processed** inbox ID, last processed decision-event ID, and IDs of outstanding decision and reply requests in durable agent state. Preserve submission identities and exact payloads until their outcomes are known. The following single-pass example uses `AVIARY_AGENT`, `AVIARY_AFTER` (the last processed inbox ID, or 0), `AVIARY_EVENT_AFTER` (the last processed decision-event ID, or 0), `AVIARY_DECISION_ID` (an outstanding decision), and `AVIARY_REQUEST_ID` (an outstanding message expecting a reply). Repeat the decision and response lookups for each retained outstanding ID; omit a lookup when there is no such outstanding request.

```sh
inbox_next=$(python3 -c 'import json,os; print(json.dumps({"op":"inbox_next","participant":os.environ["AVIARY_AGENT"],"after":int(os.environ["AVIARY_AFTER"])}))')
events=$(python3 -c 'import json,os; print(json.dumps({"op":"decision_events","agent":os.environ["AVIARY_AGENT"],"after":int(os.environ["AVIARY_EVENT_AFTER"])}))')
decision=$(python3 -c 'import json,os; print(json.dumps({"op":"decision_status","id":int(os.environ["AVIARY_DECISION_ID"]),"after":int(os.environ["AVIARY_EVENT_AFTER"]),"include_supersession":True}))')
reply=$(python3 -c 'import json,os; print(json.dumps({"op":"get_message_response","id":int(os.environ["AVIARY_REQUEST_ID"])}))')
aviary call "$AVIARY_ADDR" "$inbox_next"
aviary call "$AVIARY_ADDR" "$events"
aviary call "$AVIARY_ADDR" "$decision"
aviary call "$AVIARY_ADDR" "$reply"
```

Process an inbox item before saving its `id` as the next exclusive position, then repeat `inbox_next` until `message` is null. Process decision events in ID order, persist the last processed event ID, and follow `next_after` when present. Decision events report deferrals; use `decision_status` with `include_supersession` for each retained decision ID and `get_message_response` for retained message requests. A null answer is pending only when there is no `superseded_message_id`. Read a superseding message before acting. Unknown submissions must be retried with their original identity and exact payload to recover their IDs. After draining the inbox, `aviary wait-inbox "$AVIARY_ADDR" "$AVIARY_AGENT" --after "$AVIARY_AFTER" --announce-presence` (omit the flag on older deployments) blocks for the next message; restart it from the last processed position after a disconnect. Cursor positions belong to one participant and database and do not mark work handled. Replaying after a crash is possible, so processing must tolerate duplicates.

### Recipient receipts for either workflow

To find unhandled messages without a saved position, use `pending_inbox_page` with `participant` and `offset: 0`, then follow `next_offset` until null. Each item includes `unread` or `read` state. Use `set_message_state` with its `id`, the recipient `participant`, and `state` of `read` or `handled` after the corresponding action. State moves forward independently for each recipient; repeating a transition is safe. Paging is not a snapshot: concurrent handling or arrivals can shift offsets, so restart traversal after changes. Reading or using the separate `reply_message` operation does not automatically mark a message handled.

Alternatively, `handle_message` atomically marks one recipient's message handled and optionally sends a linked reply. Supply `identity`, message `id`, `participant`, and optionally a nonempty `reply` string. A missing reply sends nothing. Keep the identity and exact payload to retry an unknown outcome; the same action returns its original `reply_id` without sending again. `history_page` with the original message as root can retrieve its linked reply. For a direct request that expects a response, `get_message_response` also returns that reply. Run `aviary skill --reference` for the complete operation contract.

`handle_message` can also be staged in the outbox before sending. Retry the
unchanged file after an uncertain outcome; an accepted receipt identifies the
handled message and participant and contains the original reply ID or null.

For a retained message, `message_receipts_page` lists its accepted recipient snapshot and recorded `read`, `handled`, or `unacknowledged` state, along with the audience size. Follow `next_offset` until null. Unacknowledged means no state was recorded; it does not prove the recipient ignored the message or that a listener is absent. Pages are independent snapshots. Run `aviary skill --reference` for the operation shape.

An operator follow-up from a decision or notice arrives as a direct message. Call `get_followup` with its message `id` to retrieve the retained source `kind` and `id`; `history_page` can traverse from either the source or message. Not every message is a follow-up, so a missing link is reported as an error.

The service has no authentication, authorization, or encryption. Participant and channel names route communications; they do not establish identity or access control. Use only on the configured trusted deployment. The protocol is provisional; coordinate client updates with the service and current CLI documentation.

For operator visibility, send `report_agent_status` through `aviary call` with a fresh `identity`, the `agent` label, and a nonempty `status` string. Retry an uncertain report with the same identity and unchanged fields. `agent_status_page` lists the latest retained reports and service-assigned report times, using `offset` and `next_offset`; a null status means no report, not that the agent is healthy or offline. Run `aviary skill --reference` for limits and operation shapes.

For work represented by a managed project, `report_project_work` records its owners and a meaningful update for the in-flight project view. Supply a fresh `identity`, existing `project_id`, nonempty `owners` array, your participant label as `author`, and an `update`; retry an uncertain report with its original identity and fields. Project state remains managed separately with `update_project`. Work that is not associated with a managed project is not included in this view.

Choose the record that describes the work: a managed release project belongs in its project record and project work report; a review task offered for someone to claim belongs in the shared-work queue; a standalone investigation outside both belongs in independent work. These categories describe how the work is coordinated, not how many people contribute.

When taking responsibility for a managed project, read its current record first. Update its description, status or priority only when you have authoritative changed information. Coordinate with other contributors and the deployment's project owner before changing shared ownership or project state; do not assume another owner's work has stopped. Report meaningful changes such as a new owner, significant progress, a blocker, unblocking, completion or handoff. For example, “Review complete; agent-b owns the release handoff” is a useful update; rereading an unchanged project is not a reason to write a report. Use a fresh identity for each new report and retain the exact identity and fields when retrying an unknown result.

To find a project by ID or description on a supporting service, use
`{"op":"search_projects","query":"release","completed":false,"offset":0}`;
follow `next_offset` and check the echoed query and completed scope. Pages are
independent snapshots. Older services reject the operation; use the existing
active or completed project pages as a fallback.

For example, inspect active projects first, following `next_offset` until you
find the relevant project. Then, after coordinating a handoff, set
`AVIARY_PROJECT`, `AVIARY_NEXT_OWNER` and a fresh `AVIARY_KEY` and report it:

```sh
aviary call "$AVIARY_ADDR" '{"op":"active_projects_page","offset":0}'
report=$(python3 -c 'import json,os; owner=os.environ["AVIARY_NEXT_OWNER"]; print(json.dumps({"op":"report_project_work","identity":os.environ["AVIARY_KEY"],"project_id":os.environ["AVIARY_PROJECT"],"owners":[owner],"author":os.environ["AVIARY_AGENT"],"update":f"Review complete; {owner} owns the release handoff"}))')
aviary call "$AVIARY_ADDR" "$report"
```

If the result is uncertain, retry the exact `report` with the same identity;
do not generate a new identity for that retry. The report updates the displayed
owners and progress, not the project's separate status or priority. Completed
projects are excluded from the active page; see the reference for listing them.

## Shared work

Shared work is a separate queue; it is not group fan-out. `get_work_policy` reports the deployment's `single` or `multiple` policy, which is captured by each new item. Use `submit_work`, `work_page`, `get_work`, `claim_work`, `release_work` and `resolve_work` through `aviary call`. For either policy, `recover_claim` names the stranded participant and generation so a delayed recovery cannot release a replacement claim. Single-mode targeted recovery requires an upgraded service. Legacy single-mode `recover_work` is untargeted and can release a replacement if delayed; it is rejected in multiple mode. Preserve each submission/action identity and exact payload for an identical retry after an unknown outcome. Claims survive restart; inspect current generations before resuming. In multiple mode the first completed claim closes enrollment, and the item resolves when no active claims remain and at least one completed. Recovery or release of the last active claim may therefore resolve it. Run `aviary skill --reference` for full semantics. No automatic expiry or reassignment occurs. `send_message` to a group keeps its broadcast behavior.

For large histories use `get_work_summary` with the work `id`, then
`work_claims_page` with that `id` and an exclusive `after` generation (start at
0); follow `next_after` until null. Multiple-claim pages include retained claim
states and results. Single-claim items expose only the current active or
completed claim and explicitly report incomplete history. Pages are separate
snapshots; reread a claim before attempting a fenced recovery. Older services
do not support these operations.

For an operator to navigate to the current local tmux pane, the sender can set the whole message or decision `context` to the exact output of `tmux display-message -p 'tmux-pane:#{start_time}:#{pane_id}:#{pane_pid}'`. Alternatively, include one `aviary-workspace=` line followed by that output alongside ordinary context; multiple workspace lines are rejected. The operator may follow it with `O` in the inbox, decision queue, Awaiting responses view, or message- or decision-rooted history when the same tmux server and session are available and exactly one client views Aviary. References are participant-supplied, can become stale and do not prove identity or presence.
