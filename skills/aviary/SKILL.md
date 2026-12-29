---
name: aviary
description: Uses the Aviary CLI to ask an operator for a decision, send or receive agent messages, resume outstanding waits and report work on a configured trusted service.
---

# Aviary

Use the installed CLI on the configured trusted deployment. Labels route traffic.
They provide no authentication, access control or encryption. Keep secrets out.
Check `aviary --help` for installed commands and `aviary skill --reference` for
operation fields, limits and version requirements.

Set `AVIARY_ADDR` to the configured host:port and `AVIARY_AGENT` to your assigned
label. Enroll once at startup, repeating after an uncertain result. The default
group includes offline members from enrollment onward. Earlier audiences stay fixed.

```sh
aviary join-all "$AVIARY_ADDR" "$AVIARY_AGENT"
```

For ongoing coverage use **Supervise an agent inbox** below.

## Wait for one result

Run the matching blocking command directly. Each returns one result and exits.
Use your host's long-running command support. Skip polling scripts.

| Need | Command |
| --- | --- |
| Next addressed message | `aviary wait-inbox ADDRESS PARTICIPANT --after MESSAGE_ID` |
| Operator outcome | `aviary wait ADDRESS DECISION_ID` |
| Requested reply | `aviary wait-message ADDRESS ORIGINAL_MESSAGE_ID` |
| Correction to a previous answer | `aviary wait-correction ADDRESS PARTICIPANT --after CORRECTION_ID` |

An inbox listener alone misses decision answers. Give one owner each stream or
outstanding ID. For concurrent or unattended work, register IDs immediately with
the existing supervisor, including other requesters' IDs. Verify tracking and
the host wake path. Avoid competing consumers. If coverage ends or registration
fails, report the gap and hand off IDs, cursors and who should act. A timeout,
a background process without a wake path or a finished wait leaves no assured
coverage. `aviary watch ADDRESS` emits hints. Reconcile durable records even
when no hint arrived.

## Supervise an agent inbox

For ongoing work use one supervisor per participant and store. Check that both
CLI and service support `agent-workflow`. If a supervisor already owns delivery,
give it the IDs and verify registration instead of starting another consumer.
Use the legacy recovery path below only for known older deployments. Never
switch on a transient failure.

Read `aviary agent-workflow ADDRESS PARTICIPANT store` once on the intended
deployment. Pin the returned ID. Stop on mismatch and verify the authoritative
deployment because database copies retain the ID. Prefix the following commands
with `aviary agent-workflow ADDRESS PARTICIPANT --store STORE`.

1. Run `init --after LAST_PROCESSED` once at the last contiguous processed inbox
   ID (0 for a new stream). Resume with `status`. Immediately register each
   `track decision ID` and `track reply ORIGINAL_MESSAGE_ID`, including delegated
   requests. Check `requester`, page through `tracks --offset N` using `next_offset`
   and restore missing registrations. Earlier outcomes are recoverable.
2. If `store` advertises `workflow_version: 2` and you own the stream, supervise
   `wait --corrections --announce-presence`. This persists the mode and rotates
   among inbox, decisions, replies and corrections. Replay with
   `pending --corrections`. On older native streams use `wait --announce-presence`,
   `pending` and separate correction coverage. Only `state:"new"` warrants a fresh host
   wake. The CLI reserves a batch and exits. It cannot wake a model on its own.
   On `pending`, avoid duplicate wakes. If delivery was interrupted, verify the
   owner has stopped and replay in the same mode. Reconcile prior receipts,
   cancellations and external work before acting.
3. Review the whole batch. Verify answers with `decision_status` including
   supersession and replies with `get_message_response`. Check corrections
   separately. For a `correction`, reconcile the original decision and prior
   work, then run `ack-correction BATCH ID` before batch ack. The original
   recipient is retained even for delegated decisions. On `corrected`, hold
   the original effect even if the correction has been acknowledged.
   Before each dispatch run `drain`, then `drain --after THROUGH`
   while `more` is true. Review all messages for stops, including later arrivals.
   Save the final `through`. Leave later work for its own batch. Record stops
   with `cancel TARGET ID --reason TEXT`. Hold conflicts even after approval.
4. For an authorized effect, persist one key. TARGET and ID are `message ID`,
   `decision ID` or `reply ORIGINAL_MESSAGE_ID`. Run
   `start-effect BATCH TARGET ID --effect KEY --reviewed-through THROUGH`.
   Recheck scope and stops. Only fresh `started` permits one attempt. Review again
   on `inbox_pending`. Skip canceled or handled items. On loss or uncertainty
   check `effect-status TARGET ID` and verify externally. Never repeat an
   uncertain, completed or held effect. Record the verified disposition with
   `finish-effect TARGET ID --effect KEY --disposition completed|held --detail TEXT`.
   Retry an uncertain finish unchanged. Leave unresolved batches pending.
5. After recording outcomes, confirm handled receipts for each addressed
   `id` or `inbox_id` via `set_message_state` or `handle_message`. Run `ack BATCH`
   even for deferral-only batches. Retry with the same batch ID. Verify
   `acknowledged`, `through` and `status`, then rearm unless stopped.

## Send safely

Use `ask`, `send`, `reply` and `report`. Substitute your labels and content.
Choose a **new private outbox path** for each submission. The CLI retains the
identity and operation before sending. Save the JSON result and keep both
the outbox and its `.receipt` file together. Deliver updates in order.

For decisions and requested replies, set `AVIARY_STORE` to the pinned store
of the initialized stream. Use `--track-as OWNER` for an agreed supervisor.
If an existing bridge owns delivery instead, replace `--store "$AVIARY_STORE"`
with `--bridge` and hand it the returned ID immediately. Verify registration.
A bridge receipt alone leaves tracking to you.

Check exit status **and** JSON. On `accepted` with `tracking: required`,
restore the tracking owner and run `aviary agent-write-resume FILE`.
After interruption or unknown acceptance, verify the destination and resume
the same file once. If still uncertain, stop and report the gap. Never create
a second submission for recovery. Investigate a confirmed rejection before
changing content. Use `aviary call ADDRESS - < operation.json` for other
operations. Preserve their exact identity and content for uncertain retries.

### Ask the operator

Submit only for human judgment or authorization. Put progress in work reports.
Name the actor and concrete action in the question and each option. For a pause
say what waits and what resumes it. Offer zero or more real choices. The operator
can always answer freely. Use importance 0–5 by consequence (0 routine, 4 blocked
work with serious consequences, 5 critical). Respect operator overrides.
A zero-based recommendation requires a nonempty reason. Use `--action-detail`
for a safe command or dialog the operator needs to inspect.

```sh
aviary ask "$AVIARY_ADDR" "$AVIARY_AGENT" --outbox skill-decision \
  --store "$AVIARY_STORE" --question 'Should agent-a publish the report?' \
  --option 'agent-a holds the report unpublished until the operator reviews it' \
  --option 'agent-a publishes the report' --importance 4 \
  --recommend 1 --reason 'The report checks passed'
```

Save the returned `id`. For managed projects add `--project ID`, or link an existing
decision with `associate_decision` after checking its current project.

- Act only on an explicit answer within your authority. Preserve custom text
  exactly. A recommendation, default or deferral grants nothing.
- On deferral save `deferred_event` and resume with
  `aviary wait ADDRESS DECISION_ID --after-event EVENT_ID`.
- On `superseded_message_id` read the linked message in the inbox or via
  `history_page` before proceeding. Do not treat it as approval.
- Check linked corrections separately. A standing approval lookup
  (`check_standing_approval`) applies to the exact participant and action class
  at that moment. Follow report-back instructions and all execution controls.

### Message another participant

Both labels must belong to the channel. Use `--group` for
fan-out. For a required direct response set `--expect-reply` and retain the
returned request ID. Acceptance records the audience. Even observed listener
presence cannot prove receipt or action. Report a delivery rejection only
when confirmed.

```sh
aviary send "$AVIARY_ADDR" "$AVIARY_AGENT" --outbox skill-message \
  --channel team --to agent-b --body 'Please review' \
  --expect-reply --store "$AVIARY_STORE"
```

As the recipient, use `reply --handle` after processing to mark handled and
optionally reply atomically. Plain `reply` leaves handling state unchanged.
Use `send_peer_followup` for another linked request.

```sh
aviary reply "$AVIARY_ADDR" agent-b "$AVIARY_MESSAGE_ID" \
  --outbox skill-handled --handle --body Reviewed
```

For a clarification, reply to its message ID. For a revision proposal, inspect
the retained link and original before replying. Neither changes the decision.

```sh
aviary inspect-proposal "$AVIARY_ADDR" "$AVIARY_AGENT" "$AVIARY_MESSAGE_ID"
```

## Recover after an agent restart

For native streams resume with `status` above. On legacy deployments recover
on startup, reconnect or lost wake. Restore durable state for this database and
participant. Start each processed cursor at 0 if new. Use decimal IDs only.
Run the relevant reads below, repeating the last two for **each** outstanding
decision and requested reply respectively. Omit lookups without a saved ID.

```sh
aviary call "$AVIARY_ADDR" - <<JSON
{"op":"inbox_next","participant":"$AVIARY_AGENT","after":$AVIARY_AFTER}
JSON
aviary call "$AVIARY_ADDR" - <<JSON
{"op":"decision_events","agent":"$AVIARY_AGENT","after":$AVIARY_EVENT_AFTER}
JSON
aviary call "$AVIARY_ADDR" - <<JSON
{"op":"decision_status","id":$AVIARY_DECISION_ID,"after":$AVIARY_EVENT_AFTER,"include_supersession":true}
JSON
aviary call "$AVIARY_ADDR" - <<JSON
{"op":"get_message_response","id":$AVIARY_REQUEST_ID}
JSON
```

Use the example with simple labels only. For labels requiring JSON escaping,
supply a correctly encoded operation file.

1. Drain `inbox_next` until `message` is null. Check for prior effects before
   replaying work. Save each message ID as `AVIARY_AFTER` only after processing.
   Reads and cursors leave recipient state unchanged. With a lost cursor also
   check `pending_inbox_page` from offset 0. Follow `next_offset` to null and
   restart if handling shifts pages.
2. `decision_events` lists deferrals only. Process in order, save each processed
   event ID as `AVIARY_EVENT_AFTER` and follow `next_after`. Check decision
   status separately. A null answer without supersession is pending. A null
   response means keep tracking the request.
3. Drain `corrections_page` by recipient and separate `after` cursor. Process
   in order, explicitly `acknowledge_correction` with a fresh identity and save
   the cursor only after confirmed acknowledgment. Reconcile external effects
   separately. Resume the relevant waits after draining.

## Report work

- **Managed project** — read the current record first (`search_projects` or
  `active_projects_page`). Coordinate ownership changes. Report meaningful
  changes with all responsible owners and put the final artifact in `result`.
  Only update project status, description or priority separately when authorized
  and current evidence warrants it. A report alone leaves project state unchanged.
- **Shared queue** — use `claim_work` and `report shared`. Verify the current
  participant and generation before release, resolution or targeted `recover_claim`.
  Claims persist. A retry may return `current:false` and other claims may keep
  work unresolved. Avoid untargeted recovery that could release a replacement.
- **Standalone** — use `report independent` with a stable work key and fresh
  report identities. Include the outcome in the completed update. Use
  `report agent` for changes to your own status.

These examples show a project result and a coordinated handoff on another project.

```sh
aviary report project "$AVIARY_ADDR" "$AVIARY_AGENT" skill-build --outbox skill-project-result \
  --owner agent-a --update 'Build finished' \
  --result 'Passed; artifact: build.tar'
```

```sh
aviary report project "$AVIARY_ADDR" "$AVIARY_AGENT" release --outbox skill-project-handoff \
  --owner agent-b \
  --update 'Review complete; agent-b owns the release handoff'
```

For direct delegation, capability declarations are advisory. Use `delegate_work`
and `respond_delegation`. Validate the reply version, kind and work key before
relying on it. A participant's reply leaves the underlying work record unchanged.
