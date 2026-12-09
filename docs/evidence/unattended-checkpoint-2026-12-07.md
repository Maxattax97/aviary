# Unattended checkpoint, 2026-12-07

- UTC startup 02:29; acceptance review 02:30–02:31. HEAD
  `51479755bb6dc216bfa51bb6e0a1d7848ad5480f`; the index and worktree
  already contained unrelated staged, unstaged, untracked and ignored work.
  Review used an archive of HEAD, not the uncommitted product changes.
- The selected P-10.1 / SYS-087 / T-096 normal CLI workflows require local
  sockets. At 02:30 UTC, the environment capability probe
  `python3 -c 'import socket; s=socket.socket(); s.bind(("127.0.0.1",0))'`
  failed at `socket.socket()` with `PermissionError: [Errno 1] Operation not
  permitted`. No live workflow was run or claimed. The prior revision-bound
  local runs are in `p10-wait-c5bd470.md` and `p10-p13-recheck-d7f9e4a.md`;
  current affected source and acceptance paths have changed since the latter.
  P-10.1 remains OPEN; rerun the documented CLI workflows with loopback in an
  authorized environment and audit broader acceptance.
- The P-06 prerequisite remains OPEN. The pre-existing untracked design and
  local reproduction document a deterministic in-memory fair-queue replacement
  interleaving, not a live ROUTER failure. Their proposed transport fix requires
  normal-entry reconnect and subscriber verification, which this environment
  cannot run. No pre-existing work was incorporated or published.
- P-10.3 / SYS-086 / T-095 source and evidence review: the committed
  `tests/named_recipient_terminal.py` checks fresh group defaults, displayed
  named destination, cancellation and reset of recipient selection, no send
  during editing, delivery to the named recipient, exclusion of another group
  member, and rejection without fallback. The prior local PTY run at `d7f9e4a`
  is recorded in `p10-p13-recheck-d7f9e4a.md`. This review is not a new test
  pass. Since that revision, source, test support and acceptance documents have
  changed; the working tree also contains uncommitted changes to source and
  acceptance documents. The register's single SYS-086 criterion does not by
  itself attest the full prerequisite SYS-045 and SYS-057 obligations, or
  representative operator and broader terminal acceptance. P-10.3 remains OPEN;
  rerun the normal terminal workflow on the actual revision and review these
  obligations with appropriate operator and terminal evidence.
- The report at startup was 0/82 V1, 0/20 V2, 0/10 V3 and 0/112 overall
  VERIFIED COMPLETE; all IDs remain OPEN. The checkout's dirty affected paths
  prevent using the report as certification of pre-existing local results.
- The sandbox exposes `.git` read-only, so staging and committing are unavailable
  under the existing permission profile. The push URL is the personal remote
  `git@github.com:Maxattax97/aviary.git` on `main`; no push was attempted.
  Preserve the staged index and all other pre-existing work. This checkpoint is
  new untracked work and is not a commit or a ticket closure.

- Offline regression at 02:31 UTC: `python3 -m unittest discover -s tests -p ticket_report_test.py` passed five tests in the clean HEAD archive. This checks the committed report script only; it does not validate the pre-existing modified script or establish product acceptance.

## P-06 in-memory replacement probe

At 02:32 UTC, expanded a temporary copy of the pre-existing untracked
`tests/fair_queue_repro` harness against the vendored `fair_queue.rs` from the
clean `5147975` archive. In addition to its earlier Pending and EOF cases, the
old stream's in-flight poll inserts the replacement and then returns
`Ready(Some(1))`; the replacement would return `2`. The first poll returned
`Ready(Some((1, 1)))`, and the second also returned `Ready(Some((1, 1)))`.
Thus this controlled case both yields the old item and retains the old stream
instead of the replacement. The diagnostic printed observations and exited
successfully; this is a reproduced defect, not a passing reconnect test. The
other two cases reproduced the previously reported outcomes. Command:

```text
CARGO_TARGET_DIR=/tmp/aviary-fair-queue-repro/target cargo run --locked --offline --manifest-path /tmp/aviary-goal-snapshot/tests/fair_queue_probe/Cargo.toml
```

The temporary probe is available at that path for this environment; it is not
part of the committed revision or this checkpoint. Its `PeerStream` mode 2
returns `Poll::Ready(Some(self.value))` immediately after the existing
replacement callback. The investigation does not establish a real network
failure, message loss, or a safe fix. A session-fenced fix must account for
ready items as well as Pending and EOF, and the normal live reconnect and
subscriber tests remain blocked by the socket restriction. P-06 remains OPEN.

## P-15.1 combined offline backup and migration

At 02:33–02:35 UTC, on Linux, an isolated archive of commit
`51479755bb6dc216bfa51bb6e0a1d7848ad5480f` was built with
`CCACHE_DISABLE=1 CARGO_TARGET_DIR=/tmp/aviary-20261207-snapshot-target cargo build --locked --offline --bins`.
The first build attempt failed because ccache could not write its cache under
`/home/max/.cache`; disabling that optional cache allowed the offline build. The
archive then received only a temporary test addition to `src/storage.rs`; no
checkout source was changed.

`python3 /tmp/aviary-20261207-make-fixture.py` created a version-0 prototype
SQLite store with one decision (ID 7) and one completion notice (ID 3), read the
normal `aviary data-transition` command from the built CLI, and executed its
shell example with isolated XDG paths. It copied the store and retained the
source. The temporary storage test then opened that very destination with
`Storage::open`, checked the decision and notice were available through storage
operations and that the schema reached version 17:

```text
CCACHE_DISABLE=1 AVIARY_TRANSITION_PROBE_DB=/tmp/aviary-20261207-migration-fixture/data/aviary/aviary.sqlite CARGO_TARGET_DIR=/tmp/aviary-20261207-snapshot-target cargo test --locked --offline --bin aviary copied_guide_fixture_opens_and_retains_records -- --nocapture
1 passed; 0 failed
```

A subsequent SQLite comparison confirmed that the decision and notice IDs,
identities, complete payloads and answer/dismissal fields were identical in
source and migrated destination; the source remained at schema version 0 and
the copy was version 17. The temporary fixture generator and modified archive
remain under `/tmp/aviary-20261207-make-fixture.py` and
`/tmp/aviary-goal-snapshot`; they are not committed test artifacts. This is
stronger combined offline evidence than separate backup and migration fixtures,
but the direct storage test bypasses the service's normal bind-before-open path.
It does not show service startup, remote operation or crash recovery. P-15.1
remains OPEN pending live startup and upgrade, complete revision-bound evidence
and broader acceptance; the existing checkout's affected paths are dirty.

## P-13.1 work-owner status discovery probe

At 02:36 UTC, examined `agent_status_page` and tested the committed
`5147975` implementation using direct storage operations in the isolated
archive. A new independent-work report named `work-owner-only` as an owner,
with no channel, decision or status report using that label. The independent
work page returned that owner, but the status page returned `agents: []`.
This is a reproducible local storage observation: the agent is known through a
work report but is omitted from this particular status listing. The documented
initial listing enumerates channel members, decision requesters and reporters;
the source also includes project-work owners, but not independent- or
shared-work report owners. Whether every work-owner label belongs in the
operator's notion of a known agent needs review against the full status and
participant-discovery contract; this does not imply a missing status report or
prove a live terminal failure.

A temporary candidate added the two omitted report-owner sources to the query.
The same storage probe then returned `work-owner-only` with null status and
report time. Both observations ran using
`CCACHE_DISABLE=1 CARGO_TARGET_DIR=/tmp/aviary-20261207-snapshot-target cargo test --locked --offline --bin aviary probe_known_independent_work_owner_status -- --nocapture`.
The test and candidate exist only in `/tmp/aviary-goal-snapshot`, not the
checkout. They do not exercise shared owners, pagination, large histories,
terminal rendering, the normal service/CLI path, or representative operator
expectations. The candidate is not accepted or ready to apply on this evidence;
P-13.1 stays OPEN. Verify the intended known-agent scope and then cover those
cases through the normal entry point in a loopback-enabled environment.

At 02:37 UTC, checked `docs/cli.md`'s explicit `agent_status_page` contract:
it lists channel members except `operator`, decision requesters, status
reporters and project-work owners. It does not promise discovery from shared
or independent reports. Therefore the preceding observation is a possible
scope gap against SYS-097's broader wording, not a demonstrated violation of
that documented CLI contract. No regression was asserted and no candidate
query was applied to the checkout.

## P-15.1 prepared live upgrade workflow

At 02:37–02:38 UTC, added the independent, untracked
`tests/data_transition_live_upgrade.py` to prepare the missing combined T-114
check. It builds a version-0 decision and notice fixture, executes the actual
`aviary data-transition` guide, starts the service on the resulting copy, and
retrieves the retained records through `aviary call`. It checks that the
source remains unchanged. This normal service and CLI portion requires
loopback and has not been run in this sandbox; it must be run and reviewed on
an environment where that capability is already authorized. The separate
`--offline-only` mode ran twice against the isolated HEAD-built binary and
passed fixture construction and backup; it deliberately does not claim a live
upgrade. The script remains new, uncommitted work and P-15.1 remains OPEN.

## P-06 disconnected ready-event retention probe

At 02:39 UTC, instrumented only a temporary archive copy of
`vendor/zeromq/src/fair_queue.rs` with a read-only method returning counts of
`streams`, `ready_queue` and `queued`. In the temporary offline diagnostic,
10,000 insert/remove pairs were performed without polling. Both 10,000 distinct
keys and the same key repeated 10,000 times produced `(0, 10000, 0)`: no
streams, 10,000 retained ready events and no queued-key entries. The command
was `CARGO_TARGET_DIR=/tmp/aviary-fair-queue-repro/target cargo run --locked
--offline --manifest-path /tmp/aviary-goal-snapshot/tests/fair_queue_probe/Cargo.toml`.
The probe exited successfully and reported the described state; it did not
assert a passing memory bound. The temporary diagnostic source and instrumented
archive are under `/tmp/aviary-goal-snapshot`, not the working checkout.

`remove` removes the stream and key from the set but leaves the corresponding
heap event; a later consumer poll can drain these stale events. This controlled
no-poll sequence shows memory growing with removal history, but does not
establish that a live deployment reaches that schedule, a production memory
bound, or that any accepted message is lost. The session-replacement fix and
its tests must consider stale ready events, stale wakers and reclamation as well
as generation fencing. P-06 remains OPEN; live reconnect, saturation and
normal-entry verification remain blocked by the socket capability.

At 02:40 UTC, saved a reusable offline reproduction as the new untracked
`scripts/fair_queue_retention_diagnostic.py`. It instruments only a temporary
copy of the current vendored queue and reports counts for distinct and repeated
keys; it does not modify the vendor file. `CARGO_TARGET_DIR=/tmp/aviary-fair-queue-repro/target python3 scripts/fair_queue_retention_diagnostic.py`
completed and printed 0 streams, 10,000 ready events and 0 queued keys for
each scenario. Exit zero means the diagnostic ran, not that P-06 passed. The
script uses offline Cargo dependencies, observes one no-poll workload and is
not a live transport or production-memory acceptance test. No existing
uncommitted material was included in it.

## Checkpoint after independent-work review

At 02:40 UTC, reviewed the remaining V1 ticket table and current report. The
highest-priority message slice still depends on P-06; its remaining work
requires live reconnection and normal-entry evidence after a coordinated
transport fix. The prepared P-15.1 upgrade test needs the same socket
capability; the other reviewed operator-facing V1 tickets require live
terminal or representative acceptance, and the P-16.8 source investigation
has already been audited. The offline probes in this checkpoint are not
substitutes for those gates. No additional independently verifiable V1
increment was identified in this review. To advance, use a workspace with
loopback socket access and a writable Git metadata directory, preserve and
separately resolve provenance of the existing dirty changes, and run the
prepared workflows. No permission request, repeat socket probe, commit or push
was attempted. Report remains 0/82 V1, 0/20 V2, 0/10 V3, overall 0/112
VERIFIED COMPLETE, with no verified IDs. UTC checkpoint 02:40.

## P-06 existing fair-queue unit baseline

At 02:41 UTC, supplied the missing standalone workspace and Tokio test macro in
an isolated temporary crate, using the unmodified current vendored
`fair_queue.rs` (SHA-256
`78d03ce77835cafdb4824fb684b80d7c44e741ea950e7904175aa038a691c156`).
`CARGO_TARGET_DIR=/tmp/aviary-fair-queue-repro/target python3 scripts/fair_queue_unit_check.py`
passed all seven existing queue unit tests offline. The new untracked script
copies the vendor source unchanged, resolves its pinned direct dependencies
offline, and runs the tests in a temporary crate; it does not run the full
vendored package. These tests cover ready/pending fairness and waking but do
not cover the replacement or retained-event counterexamples recorded above,
backend or service integration, live sockets or memory bounds. Their passing
result does not close P-06. This supersedes the earlier statement that the
queue unit suite could not be run in a standalone setup, while not resolving
the broader vendored package or live test limitations.

## P-06 stale-waker retention

At 02:42 UTC, extended the new offline retention diagnostic with 1,000
streams that each capture their poll waker. Each was polled to Pending and
removed before its captured waker was invoked. Before the old wakers fired,
`(streams, ready_events, queued_keys)` was `(0, 0, 0)`; afterward it was
`(0, 1000, 1000)`. Thus previously removed streams' wakers can enqueue fresh
ready bookkeeping even when no stream remains. The existing command
`CARGO_TARGET_DIR=/tmp/aviary-fair-queue-repro/target python3 scripts/fair_queue_retention_diagnostic.py`
reproduced both churn cases and this stale-waker case against the current
vendored file. It exited zero as a diagnostic, not an acceptance test. This
controlled local observation does not establish that production transport
retains those wakers or that an accepted message is lost. Generation fencing
and cleanup must consider wakers as well as the old poll's return and backend
callbacks. P-06 remains OPEN and needs normal-entry, reconnect and boundedness
verification with loopback access.

## Stop checkpoint

At 02:43 UTC on 2026-12-07, after repeated reviews identified no further
independent V1 increment that can satisfy the requested normal-entry checks in
this environment, stopped at the socket and read-only Git metadata boundaries.
No permission or approval was requested. HEAD remains `51479755bb6dc216bfa51bb6e0a1d7848ad5480f`;
the pre-existing index and worktree changes remain present. The new diagnostic,
unit runner, upgrade test and this record are untracked. No commits, pushes or
VERIFIED COMPLETE closures were made in this run. The report remains 0/82 V1,
0/20 V2, 0/10 V3, overall 0/112, with no verified IDs. The next environment
needs loopback socket access and writable Git metadata while preserving and
separately identifying the pre-existing changes; additional remote, actual
OS-crash and representative human evidence remain distinct acceptance gates.
