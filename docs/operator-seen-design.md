# Persistent operator seen state (L-17)

This design specifies a candidate implementation of SYS-120 and T-129. It is
not evidence that the feature has been implemented or accepted. The existing
session-local `NEW` indicator reports decision arrivals and is not a durable
per-record state; recipient message read/handled state serves a separate agent
workflow and must not be changed by this feature.

## Scope and meaning

Track operator inspection separately for each retained decision, operator inbox
message and completion notice. Existing and newly submitted records without a
seen marker are **unseen**. Opening a record's full detail view records the
specific version shown as **seen**. If that record's relevant displayed state
subsequently changes, show **changed** until the operator opens that version.
Seen means that a version was opened, not that its contents were completely
read, understood, acted upon, or delivered to anyone. List selection, scrolling,
background refresh and transient arrival notifications alone do not mark it.
A failed or disconnected detail load cannot mark anything as seen. Queues,
ordering, existing messages, answers, notice dismissal and agent read/handled
states remain independent.

Each original record has its own state, including records presented together as
a duplicate group. Opening a representative marks only the version actually
opened; inspecting another original can mark that original. A record leaving a
pending queue retains its state in history. Use textual labels or equivalent
non-color cues in lists and history. The operator must be able to inspect the
full record and explicitly mark its currently displayed version seen again;
opening it is sufficient and must not submit, acknowledge or otherwise act on
it. Persistence is per service database and the single operator, not per client
session, terminal, participant label or authenticated user.

## Version and race contract

The implementation must not reuse `decision_queue_positions.version` as the
record revision. That version also changes for queue-position and project
maintenance, including updates that do not change the displayed record. A
decision's initial revision must cover its submitted payload, receipt timestamp,
answer, explicit deferral, project association and effective importance. The
effective importance depends on the explicit override, then associated project
priority, then submitted importance. A project priority change affects only
associated decisions whose effective importance actually changes; an override
can mask it. The association itself is visible even if the effective priority
is unchanged. Queue swaps, other decisions' group counts, resurfacing policy,
wall-clock age redraws and unrelated project fields are not changes to this
record. Answered decisions remain inspectable through history.

For an operator message, track its retained message payload; the current
inbox's displayed sender, body, context and activity come from that payload.
The recipient's read/handled state is a separate contract. For a notice, track
its retained payload, receipt timestamp and dismissal state. Receipt age is a
derived clock display and does not itself advance the revision. Related replies,
corrections and other activity history are separate records or sections; their
arrival must not silently mark their parent seen or claim the parent payload
changed. This mapping must be checked against each list and detail response
when implementing the client; grouping and history can expose independently
changing related records.

The current main queue automatically displays the selected inbox or notice in
its detail pane, while decisions also have an explicitly opened detail page.
Selection alone therefore cannot be interpreted as opening all three kinds.
Add a deliberate, keyboard-accessible full-record opening or explicit
mark-seen action for inbox and notice items, and preserve selection and drafts
when returning. The detail response and revision must be from one snapshot;
fetching a revision later than the already-rendered record could incorrectly
mark an unseen concurrent update as seen. Do not submit a mark merely because
a background refresh fetched an item.

Give each record a durable revision that advances in the same transaction as a
change to its own operator-visible fields. Define the exact included fields for
each record kind alongside implementation and cover all mutation paths,
including changes to retained decision answer, priority and deferral, and notice
dismissal. Do not advance an unrelated record merely because a global change
hint or an associated record changes. Link changes that are displayed as part
of a record must either advance that record's revision transactionally or be
shown as separate records with their own state. Internal maintenance with no
visible change must not manufacture a changed state.

A detail read returns the record and its revision from one database snapshot.
After successfully displaying that snapshot, the terminal submits an idempotent
mark-seen operation containing kind, ID and the displayed revision. The service
stores only that supplied revision, never silently promotes it to a newer one.
If a concurrent update wins before or after the mark, comparing current and
seen revisions leaves the record changed. Reject nonexistent records and invalid
or future revisions without creating state; define an identical retry and an
unknown result explicitly. If a mark result is unconfirmed, reread durable state
rather than reporting seen on an assumption. A previously stored newer seen
revision must never be lowered by a delayed retry. Store revisions and markers in
the same SQLite database and migrate existing records without marking them
seen or changing the original payloads or retry identities. Revision counters
must not wrap silently.

List reads return item state and revision consistently with their corresponding
record snapshot. On failed reads or unavailable subscriptions, display state as
unavailable rather than asserting unseen or seen from stale data. Change hints
are prompts to reread, not durable revisions; reconnect triggers reconciliation.
Pages are independent snapshots. Document compatibility: old clients do not
mark records and old services cannot satisfy the new contract. Continue to
support existing reads and the separate session-local arrival indicator.

## Required verification

T-129 needs a live terminal: create at least two records, open one, leave one
unseen, change the opened record, close and reopen the interface, and verify all
three states with non-color cues. Exercise each supported record kind, grouped
originals, history and explicit reinspection. Add storage and service tests for
legacy migration, transactional revision updates, irrelevant changes, identical
and delayed mark retries, concurrent update versus mark, unknown replies,
restart and reconnect, inaccessible records and bounded page traversal. Exercise
terminal read failures and draft/selection preservation. Separate local process
restart evidence from OS-crash, remote and representative operator validation.

## December operator feedback

P-17.6 plans to remove seen-state badges from decision and notice lists and
details. SYS-120 remains a V2 obligation. Before L-17 acceptance, choose a
presentation that lets the operator find new and changed records and agree
what counts as viewing. Include concurrent updates and an unavailable detail
read in T-129. The revision and marker store continues to support that work.

The terminal now offers a separate `!` inspection-state review, leaving the
ordinary decision and notice queues without badges. Rows expose unseen, seen
and changed labels and open the existing history snapshot for explicit marking.
The optional `u` filter requests unseen and changed records before pagination.
The local prototype still needs the full race, failure and representative
operator checks above before L-17 acceptance.
