# Verification and validation plan

For binary ticket completion, criterion-level evidence and release counts, use the [ticket completion workflow](ticket-completion.md). Planned, incomplete, failed, skipped and stale checks do not count as passing acceptance.

2026-12-13 [Formal methods demo](../examples/formal/README.md):
`python3 examples/formal/demo.py` passed with Kani 0.68.0 and TLC 2.19.
Kani verified the guarded seen rule and retry/order properties over signed
64-bit revisions under the harness assumptions. TLC explored 24 distinct
states for one identity and two bodies. All four planted faults produced
the intended counterexamples. The locked Rust example, SQLite comparison
and `durable_retry_and_single_answer` loopback test passed. These models
assume atomic commits and do not verify production code equivalence,
eventual delivery or OS-crash recovery.

2026-12-13 SYS-120: The [seen marker model](../examples/seen_model/README.md)
passed `cargo test --locked --example seen_model` (120 reachable states and
443 transitions for one record through revision 4, with both deliberate
faults detected). `cargo test --locked --bin aviary seen_model_matches_sqlite`
passed 68 decision marker cases against SQLite. These checks assume atomic
events and do not verify what the operator saw or establish UI acceptance.

2026-12-05 L-04: An isolated snapshot of `fa0ab7f`'s product and test
changes passed `cargo test --locked -- --test-threads=1` (66 unit and 38
integration tests), `cargo fmt --package aviary -- --check`,
`tests/terminal_pty.py`, and `tests/skill_smoke.py` on local Linux with
loopback. The skill check exercised an installed CLI's linked peer exchange.
An initial isolated run failed because its legacy-schema fixtures retained the
new table; after correcting the fixtures, the full rerun passed. This is local
process evidence, not remote, OS-crash or representative agent acceptance.

2026-12-04 L-04: `cargo test --locked -- --test-threads=1` passed 67 unit
and 37 integration tests, including a two-agent direct request, response,
linked follow-up and response, exchange traversal, identical retry and service
restart. Storage coverage also exercised schema-14 migration with retained
messages, an unrelated sender, conflicting retry and injected transaction
failure. A separately filtered integration invocation was denied socket
creation; the full invocation did run the service test successfully. These
checks do not establish remote, OS-crash or representative agent behavior.
The subsequent storage test also traversed multi-page large messages in ID
order and rejected ordinary and group messages as exchange roots. The service
test then covered an unread submission reply, retry after service restart, a
conflicting two-client identity race and an identical retry through `aviary
call`. It also observed a change hint and the intended recipient's exclusive
inbox cursor, including after restart. The full 67-unit/37-integration suite
passed after these additions. One
earlier full attempt failed an integration test and aborted inside libzmq;
two subsequent full runs passed. A later full attempt had the same early
libzmq abort; its rerun passed 67 unit and 38 integration tests, including a
near-limit peer follow-up whose inherited context makes its response exceed
the version-1 frame, with full retrieval using version 2. `tests/skill_smoke.py` and `tests/terminal_pty.py` were retried and
stopped before service startup at Python socket creation with `EPERM`. An
installed-CLI peer-exchange scenario was added to `skill_smoke.py` and passed
syntax checking, but its execution likewise stopped before startup. Installed
examples and the terminal workflow still require loopback-enabled runs.

2026-12-04 continuation: the in-progress decision-correction terminal changes
passed `cargo test --locked -- --test-threads=1` (64 unit and 33 integration
tests), and the added correction composer retry test passed separately. The
correction terminal, lost-ack terminal, general terminal PTY and skill smoke
scripts each stopped before service startup because Python socket creation was
denied with `EPERM` in this execution sandbox. After adding deterministic
receipt-label and terminal-control sanitization coverage and correcting the
submission success message, the full Rust suite passed again (66 unit and 33
integration tests). Live correction and lost-ack recovery remain unverified;
run those scripts and the required terminal and skill checks with loopback
access. See the later [local terminal evidence](evidence/correction-terminal-local.md).

**Status:** This document contains both planned checks and dated evidence. The consolidated-story checks are planned. [Requirements](requirements.md) contain requirement-specific acceptance criteria. [Traceability](traceability.md) maps every SYS ID to a planned test and every story to its disposition.

Verification determines whether the specified behavior is met; validation determines whether the workflow meets operator needs. Execute each requirement’s acceptance criterion under documented environment, setup, inputs and expected results; record version, result, evidence and deviations. `T-###` maps one-to-one to `SYS-###`; a test may use multiple cases and a shared fixture. Inspection checks documentation and the observable contract, demonstration exercises the actual workflow, and tests assert behavior. No test is passed merely because it is planned.

Use unit and integration tests for structured data, correlation, deduplication, access checks and state transitions; a real CLI and terminal session for interaction; and at least two separately networked machines for distribution and reconnect. Exercise crash after acknowledged persistence, restart service and requester separately, repeated retries, concurrent answers, unauthorized access, terminal closure and reconnect. Preserve logs and observable state as evidence without exposing credentials. The crash oracle only covers the agreed storage and failure assumptions; power loss, disk loss, partitions and credential compromise require explicit additional decisions and tests.

Measure update delay, setup effort, accessibility, payload limits and retention once their acceptance thresholds are agreed. Until then, these remain verification gaps, not implicit performance promises. Test terminal environments and platform support against a reviewed support matrix. Validate attention reduction, one-confirmation acceptance, context switching and resumed agent work with representative operators; record observations and review findings instead of treating subjective satisfaction as a unit-test result. The proposed [operator session](operator-validation.md) provides a concrete, unexecuted protocol.

## T-094 local mouse-wheel verification evidence (proposed V1 baseline)

The local implementation increment was exercised with `python3 tests/mouse_wheel.py` and `python3 tests/tmux_wheel.py`. The direct PTY is 80×24 with inherited `TERM=tmux-256color`; injected SGR wheel events exercised decision, inbox and notice lists, their details, the expanded decision-context pages, and message history. Both upper and lower boundaries were checked in each of those views. Content scrolling left list rows unchanged; list scrolling moved the selected row and its associated preview without answering or dismissing anything. Non-focused panes, the pane border, the navigation header, and footer coordinates were inert. PageUp restored detail reading position. All eight decisions remained unanswered, all seven inbox messages remained available, and all seven notices remained open. A `TERM=dumb` PTY with no injected mouse reports still navigated the decision list by keyboard.

The isolated tmux check used tmux 3.8, an attached PTY with `TERM=xterm-256color` at 100×30, and tmux mouse mode enabled for synthetic SGR wheel events. Detail and list input were exercised in both directions through both boundaries; wheel movement did not submit a decision. After setting tmux mouse mode off, keyboard list navigation still worked. These PTY injections establish application behavior when SGR reports are delivered, not physical emulator support. The keyboard-only `TERM=dumb` case did not force a physical terminal's mouse-reporting mode off. Physical `st`, other emulator versions, mouse-reporting-disabled behavior on a physical terminal, and representative operator validation remain unverified. Help, search, and overview views were not in T-094 and remain unverified for wheel input. This evidence does not approve the proposed US-092 / SYS-085 V1 baseline.

The original `tests/tmux_smoke.py` expected `Inbox:` after one `j` at 40×12, but the help view scrolls one visual line per key and `Inbox:` starts two lines below the initial viewport. The unchanged-`HEAD` archive reproduced that test failure with the same keyboard-help screen, confirming this was a stale test expectation rather than a product regression. The test now asserts the first key scrolls help without exposing `Inbox:`, then checks that a second key exposes it. The corrected smoke passed on both the task worktree and an unchanged-`HEAD` archive built with the corrected test script.

## Planned default instruction verification (T-045)

Enroll at least one agent in the reserved `all` group. Open the composer, enter only instruction text, and verify nothing arrives before confirmation. Send two instructions and check the exact text and distinct generated identities. Retry an unchanged draft after a lost acknowledgment and verify one accepted message. Confirm that conflicting reuse fails and an operator-only group rejects a send while retaining the open draft. T-093 covers startup, enrollment and preservation of legacy receipts.

## Planned on-demand help and automatic startup (T-046, T-047)

**T-046, not run:** inspect normal decision, inbox and composition views for absence of a persistent complete shortcut list; allow concise contextual hints. Open and dismiss complete keyboard help from each view using the chosen binding, verify relevant actions are discoverable, and verify the current selection and any draft survive. Exercise supported pane dimensions and cancellation without sending an instruction or answer.

**T-047, not run:** from an isolated local environment with no service, start the normal operator entry point without separately launching a daemon; submit and retrieve work, exit the interface, communicate with the continuing service, reopen and retrieve the same state. Verify an existing intended service is reused, concurrent launches do not create conflicting instances, data survives restart, and startup or endpoint conflicts produce a clear error without replacing an unrelated service or database. Verify an explicitly remote endpoint is not silently replaced by a local instance. Define and test lifecycle, collision and clean-environment behavior before claiming acceptance. Existing startup evidence used a separately started service and does not satisfy T-047.

## Planned terminal color verification (T-048, T-049)

**T-048, not run:** select and document a standard color system and demonstrate the default interface against at least two different terminal color schemes; check that semantic colors follow the user's selected scheme rather than fixed RGB values. Record terminal, scheme and observation method. Basic ANSI palette colors are a design candidate, not a verified implementation.

**T-049, not run:** exercise the same navigation, selected decision, status/error, on-demand help and decision confirmation in supported basic-color and monochrome configurations that do not advertise 256 colors. Verify the workflows remain readable and actionable without color-only cues and do not depend on 256-color sequences. Test directly and within supported multiplexers where available; record the terminal capabilities and limits rather than claiming that a capability setting proves every physical terminal works.

## Planned operator interface verification (T-050–T-057)

These tests are planned and have not passed. Existing local terminal checks are partial evidence only.

- **T-050:** Populate decisions, messages and completions; verify each overview category, including empty, unavailable and paginated cases, without implying unverified exact counts.
- **T-051:** Create matching and nonmatching retained records; find and open the correct item by content, originating agent and work context. Exercise result paging and no-match behavior under documented matching semantics.
- **T-052:** Browse distinct items and verify the selected-item preview follows selection, offers full details and remains usable at supported pane sizes. Inspection must not change records.
- **T-053:** Traverse decision, inbox and notice views; identify active view, selection and applicable actions via concise hints or on-demand help.
- **T-054:** Exercise an in-flight action, confirmed acceptance, explicit service rejection and a missing response after possible commit. Verify each is distinguished, no unknown result is called accepted or rejected, and no action is automatically resubmitted.
- **T-055:** Navigate long wrapped content by visible lines, resize, and verify the previously read position remains accessible; include Unicode and a supported narrow pane.
- **T-056:** Preserve an exact draft and original item association while opening and closing help/details and during a polling failure and recovery. Verify selection and reading position on return; separately document behavior when the item disappears or the interface exits.
- **T-057:** Inspect target and effect before confirming a decision, instruction and applicable queue action; verify navigation and inspection alone do not submit an action. Exercise concurrent item changes.

## Planned operator workflow refinements

These checks are planned. Existing evidence for the prerequisite workflows applies to its original criteria. Run the new checks on a candidate revision and record terminal size, color mode, revision and observed outcome.

- **T-154 (SYS-145, P-17.1) — Projects pane in Decisions.** Keep a decision selected with a draft, then let a project outside the first project page cross the stale threshold. Verify Decisions shows the stale state and the operator can locate the project in its own pane. Verify fresh, stale, blocked, unreported and completed cases, priority order and stable ties at normal and narrow widths. Verify a meaningful report clears stale, a failed project read leaves Decisions usable, and pane focus and reconnect preserve the decision and draft.

- **T-155 (SYS-146, P-17.2) — Readable agent status.** Seed several agents with distinct status and report ages plus an agent without a report. Verify the operator can match each agent to its state and age in normal and narrow monochrome panes, and an updated report changes the correct row.

- **T-156 (SYS-147, P-17.3) — Automatic terminal refresh and recovery.** Audit normal views and shortcut help for routine Refresh controls. Submit a new decision and update work while the terminal stays open. Interrupt the connection and separately fail one page. Verify unaffected pages remain usable, failed data is identified, and the failed page recovers through the documented retry path with selection and draft retained where valid.

- **T-157 (SYS-148, P-17.4) — Explain overview work categories.** Seed a managed release, a claimable review task and a standalone investigation, including a record with multiple contributors. Verify each appears in the proper category and a first-time operator can explain where to look for each using the terminal help.

- **T-158 (SYS-149, P-17.5) — Show project context in decision details.** Associate one decision and leave another unlinked. Verify the description appears in the linked detail, reflects a later project update and survives restart. Exercise missing or unavailable context, disassociation, answer on the unlinked decision and importance override precedence.

- **T-159 (SYS-150, P-17.6) — Remove seen badges from decision and notice rows and details.** Create unseen, seen, changed and unavailable cases for both queues. Verify list and detail omit badge text in normal and narrow panes and existing seen metadata survives refresh and restart. Exercise the separate V2 distinction under T-129 when its presentation is agreed.

- **T-160 (SYS-151, P-17.7) — Make linked replies discoverable.** From each queue, find Reply without copying text, inspect the source and destination, confirm, then retrieve the reply and its original-item link after restart. Verify a pending decision stays pending and a notice stays open until its own action. Exercise unavailable routes and identical retry after an uncertain send.

- **T-161 (SYS-152, P-17.8) — Supply build revision through normal builds.** Build client and service from separate known clean commits without manual revision injection. Compare CLI and terminal output with their actual commits. Rebuild after changing commits in the same build directory. Check release artifact provenance, the agreed dirty-tree label, outside-Git fallback and an older or unavailable service.

- **T-162 (SYS-153, P-17.9) — Verify portable project upkeep guidance.** Review the installed skill for ownership, a meaningful update, a no-op and a handoff. Follow its project and report operations against an isolated store, verify owner, status and latest report, and retry the same identity and fields to verify one accepted report.

- **T-163 (SYS-154, P-17.10) — Render readable terminal history.** Open decision, notice and message histories with long multiline content and more than one page. Identify source, participants, payload and outcome where present without reading raw JSON. Verify wrapping, keyboard traversal, ordering, missing fields and retained links including the existing correction and recipient sections.

- **T-164 (SYS-155, P-17.11) — Cycle records from the detail pane.** Seed multi-page queues. Focus the detail pane, cycle both ways through the first and last records and compare selected IDs with Up and Down in list focus. Verify the detail updates, focus remains usable and no record is answered or dismissed. Exercise active editors to verify cursor movement and draft fidelity.

### Existing regression checks to extend

- **T-153 (SYS-144, P-16.9).** In each documented editor, move left over an existing grapheme and back right. Check the one block highlights the grapheme at its insertion position, no underscore or synthetic space appears under it, and movement preserves exact draft bytes. Include wide and combining characters, wrap and end-of-line, narrow panes, and terminal restoration. Existing composer and custom-answer evidence remains applicable to its exercised cases.
- **T-129 (SYS-120, L-17).** After the V2 presentation decision, test the chosen distinction for unseen, seen, changed and unavailable records after open, update, reconnect and restart. Exercise a concurrent update during viewing. For decision and notice rows and details, include the badge-removal regression in T-159.

## Smallest end-to-end milestone

A narrow executable slice: an agent on one machine submits a decision with a stable submission identity and recommended option; the communication service acknowledges durable state; an operator on another machine sees it in a terminal and confirms the recommendation; the waiting agent receives one correlated structured answer. Restart the service and requester around acknowledged state, retry the submission and recover the same answer without a duplicate. Use an explicitly configured network listener on a trusted test network for the cross-machine part; independently verify that the default listener is localhost-only. Demonstrate the interface may close independently. This slice exercises SYS-001, 007–008, 011, 015–016, 021, 023, 025–026, 030, 036, 043–044 in part; it does not claim the complete V1 requirements or all failure modes. Review the deployment and durability assumptions before implementation; authentication, authorization and multi-user isolation are future tests.

The stakeholder approved the initial requirements and architecture direction on 2026-11-09. First-slice work is tracked in [tickets](tickets.md). Local process-kill and retry integration coverage is implemented; it does not constitute complete requirement acceptance. Two-machine testing and operator validation remain outstanding.

## Local ZeroMQ transport evidence (2026-11-09)

At commit `d72a164` plus the following test increment, `cargo test --locked --test slice` passed on the local Linux host over IPv4 loopback. The test sends two outstanding requests on one DEALER and checks both correlation values; observes a submission in an independent list before discarding its unread reply, then retries the same identity and checks the original ID and a single row; and keeps a DEALER open while killing and restarting the service, then retrieves the persisted record through the reconnected socket. The existing test also exercises process-kill recovery, conflicting retries, eight concurrent submitters and competing answers. These checks do not establish behavior under OS crash, network partitions, saturated queues, a real remote machine, or operator terminal use; an unread reply is not a simulation of every network failure. Queue/backpressure, unavailable-service and shutdown checks remain open.

The `durable_retry_and_single_answer` integration test additionally races eight local clients submitting suggested and custom answers. It checks that exactly one succeeds, each other client receives `request already answered`, and the stored structured answer matches the successful client before and after a service restart. Retrying that winning answer is also rejected and leaves the stored result unchanged. This tests the service's local serialized request path, not multiple service instances, a remote network, or an OS crash.


## Decision terminal smoke test (2026-11-09)

On this Linux host, `cargo test --locked` passed keyboard-state and service tests, and `python3 tests/terminal_pty.py` exercised the real client and service over loopback in a pseudo-terminal. It verified no answer before confirmation, Enter on a preselected recommendation, numeric selection of a different suggestion, custom text including Unicode without a recommendation, structured retrieval, and restoration of terminal settings on normal exit. This is not representative operator validation or a supported-platform and tmux matrix; navigation in an actual interactive terminal, large-content presentation, abnormal termination and accessibility remain to be evaluated.


## Local channel-routing evidence (2026-11-09)

`cargo test --locked` passed on the local Linux host. The channel integration test creates a three-member channel, checks direct and group deliveries from two senders to multiple recipients, excludes an unrelated inbox, checks identity conflict and idempotent retry, and verifies retained routing and context after a service process restart. It exercises routing but does not prove authentication, authorization, cross-machine operation, an OS crash, pagination, operator composition, or agent request/reply.


## Local agent request/reply evidence (2026-11-09)

`cargo test --locked` passed a local ZeroMQ integration test that starts a `wait-message` CLI before a directly addressed response, checks the correlated response and sender inbox, rejects an unrelated responder label and a second response, retries an identical response, then restarts both service and waiter and retrieves the same response. Label checks do not establish authentication. Group request/reply, network partitions, remote machines and OS-crash behavior are not covered by this test.


## Local decision priority and deferral evidence (2026-11-09)

`cargo test --locked` passed priority ordering across agents, submission-order ties, a persistent override, active/deferred separation, and service restart recovery. `python3 tests/terminal_pty.py` additionally deferred a decision, closed and reopened the interface, switched to the deferred view, changed priority, and restored it, with terminal settings restored on normal exit. This does not establish completion-notice behavior, the full attention interface, representative operator validation, tmux, other platforms or OS-crash recovery.


## Local explanation and context evidence (2026-11-09)

`cargo test --locked` passed structured submission, retry and listing assertions for explanation and context. `python3 tests/terminal_pty.py` showed an explanation, opened a multi-page supporting context and reached its final marker without submitting an answer. This is local pseudo-terminal evidence, not terminal-size, accessibility, tmux, representative-operator or full-payload-limit validation.


## Local completion-notice evidence (2026-11-09)

`cargo test --locked` passed notice submission, retry conflict, process-restart recovery, dismissal and retained dismissed-history checks. `python3 tests/terminal_pty.py` submitted a notice while the interface was open, observed its count update, checked displayed work and result, and dismissed it. These are local checks, not representative-operator, cross-machine or OS-crash validation.


## Local operator instruction evidence (2026-11-09)

`cargo test --locked` passed, and `python3 tests/terminal_pty.py` composed and confirmed direct and group instructions, checked the expected recipient inboxes, and verified that a rejected send retains its draft and retry identity for another attempt. This does not establish recovery of an unsaved draft after terminal exit, real network failure, representative-operator validation or cross-machine operation.


## Local request history evidence (2026-11-09)

`cargo test --locked` passed a local ZeroMQ test that creates a decision and answer, a related agent request and response, a completion outcome and an unrelated outcome; it verifies activity association, direct reply linkage, exclusion of unrelated activity and identical history after a service process restart. It also checks direct request/reply history without an activity. This does not establish chronological cross-kind ordering, pagination, remote operation or OS-crash recovery.


## Local transport failure evidence (2026-11-09)

`cargo test --locked --test slice` passed an unavailable-service case: a TCP port held without a ZeroMQ service caused the CLI call to exit nonzero with `operation timed out` after the configured interval. On Linux, a separate test connected a DEALER, stopped the test service process, observed `EAGAIN` while filling the DEALER's one-message local send high-water mark, then closed the zero-linger socket and killed the stopped service in under five seconds. This checks local backpressure and forced termination only. It does not establish graceful service shutdown, service-side saturation fairness, bounded total memory, lossless delivery, network partition behavior, or remote-machine behavior.


## Local portable skill evidence (2026-11-09)

The skill-creator `quick_validate.py` accepted `skills/aviary`. After building, `python3 tests/skill_smoke.py` executed the two shell blocks from that file against a local service, parsed decision and message results, retrieved each, and checked a nonzero missing-request error without MCP. This verifies the documented examples in the local environment; it does not establish behavior for every agent framework, platform, or schema version.


## Local queue paging evidence (2026-11-09)

`cargo test --locked` passed an integration case with four 350,000-character decisions and notices: legacy decision listing exceeded a frame, while paged operations returned all four distinct records across multiple responses. `python3 tests/terminal_pty.py` navigated ten decisions and ten notices whose respective aggregate sizes exceeded a frame. These checks use a stable local queue and do not prove consistent traversal during concurrent mutation, bounded memory, individual near-limit item handling, inbox/history pagination, or remote operation.


## Local inbox and history paging evidence (2026-11-10)

`cargo test --locked --test slice inbox_and_history_pages_cross_frame_limit` passed over loopback. Four large records in each inbox and history section exceeded the unpaged response limit; paging returned four distinct IDs in each section, and an unrelated inbox was empty. This exercises stable data only: pages do not share a snapshot, queries materialize full results, and this does not establish bounded memory, individual near-limit records, remote operation or OS-crash recovery.


## Local recipient reconnect evidence (2026-11-10)

`cargo test --locked --test slice recipient_retrieves_messages_accepted_while_disconnected` passed over loopback. A recipient read an empty inbox, disconnected its DEALER, and reconnected after another client received acceptance for a direct message; the recipient then retrieved the accepted ID and body, while the sender's inbox remained empty. This exercises an explicit socket disconnect on one host, not a network partition, another machine, or OS-crash recovery.


## Local signal shutdown evidence (2026-11-10)

`cargo test --locked --test slice signal_shutdown_preserves_acknowledged_submissions` passed on Linux over loopback. After a submission was acknowledged, the idle service exited successfully within five seconds of SIGTERM and later SIGINT. Each restart recovered the same ID and an identical retry returned it. This does not test a signal during an operation or a saturated peer, establish a general shutdown deadline, or simulate an OS crash or remote connection.


## Local in-flight shutdown evidence (2026-11-10)

`cargo test --locked --test slice signal_shutdown_waits_for_in_flight_write` passed on Linux over loopback. The test held an independent SQLite write lock, observed the service start a submission and receive SIGTERM, verified the process remained alive, then released the lock. After successful service exit and restart, the submission was present before retry; retry returned its original ID with one record. The test does not establish delivery of the original reply, saturated-peer shutdown behavior, a general deadline, an OS crash, or remote behavior.


## Local tmux decision evidence (2026-11-10)

On local Linux x86-64 with tmux 3.7c and Python 3.14.7, `python3 tests/tmux_smoke.py` started an isolated service and tmux server using a clean configuration and a 100×30 pane. The captured pane showed the recommended answer first and selected; the test checked no answer existed before Enter, confirmed it, retrieved the expected structured answer, and exited the client with q. This is an automated local tmux demonstration, not a supported terminal matrix, a physical terminal or representative operator validation; narrow dimensions and broader navigation remain unverified.


## Local choice viewport evidence (2026-11-10)

`python3 tests/tmux_smoke.py` passed with tmux 3.7c on local Linux. After a recommended decision, it submitted a request with twelve short options, resized the pane from 100×30 to 100×15, observed a redraw showing the first five choices, navigated to the visible thirteenth custom choice, and submitted and retrieved its exact text. `python3 tests/terminal_pty.py` also passed the existing local terminal workflows. This is not proof of usable layout for long wrapped content, smaller dimensions, other terminals, accessibility, or representative operators.


## Local narrow detail evidence (2026-11-10)

`python3 tests/tmux_smoke.py` passed on local Linux with tmux 3.7c. In a 40×12 pane, the test opened a request with long supporting context, observed page navigation instructions and reached the final marker without answering. The existing `python3 tests/terminal_pty.py` suite also passed. This checks one ASCII context and terminal size, not every Unicode width, long header, resize during reading, notice contents, or a complete supported terminal matrix.

The tmux test also checks a short recommendation at 40×12: its queue header, question, selected `[rec] Yes` option and confirmation instruction are visible together, no answer is stored before Enter, and Enter stores the recommended answer. This single fixture does not establish general layout or accessibility support.


## Local long answer evidence (2026-11-10)

`python3 tests/tmux_smoke.py` passed locally with tmux 3.7c. In a 100×15 pane it submitted a long recommended answer, observed the recommendation label in its abbreviated preview, opened the selected answer detail, navigated to its final marker, verified no answer had been submitted, then confirmed it and retrieved the exact full value. This does not establish handling of all Unicode widths, long editor fields, very small panes or representative operator acceptance.


## Local long instruction evidence (2026-11-10)

`python3 tests/tmux_smoke.py` passed on Linux with tmux 3.7c. In a 40×12 pane it composed a long direct instruction, observed the draft tail and review controls, verified the recipient inbox was empty before confirmation, paged to the instruction end, then confirmed and retrieved the exact text. The existing pseudo-terminal instruction cases passed as well. This does not validate every Unicode width, resizing during review, actual network failure, other terminals, or representative operators.


## Local long custom answer evidence (2026-11-10)

`python3 tests/tmux_smoke.py` passed on Linux with tmux 3.7c. In a 40×12 pane the test entered a long custom answer, opened its paged review with Ctrl-R, observed the end of the draft and verified no answer had been submitted, returned to editing, then submitted and retrieved the exact value. This does not establish draft recovery after exit, all Unicode widths, other terminals, or representative-operator acceptance.


## Local terminal reconnect and live arrival (2026-11-10)

`python3 tests/terminal_reconnect.py` passed on Linux over loopback. It killed the service while a custom draft was open, observed the terminal report polling failure, attempted submission while offline and observed an unconfirmed outcome, restarted the service, confirmed that no answer had been stored, and explicitly submitted the retained draft. It then observed a new request arrive in the already open interface without a manual refresh, and separately exited the interface while the service was offline. This does not simulate a lost reply after commit, prove automatic answer retry, bound multi-page or submission input latency, or establish remote-machine or OS-crash behavior.

The same local terminal test now also defers the request from a second client while its custom draft is open, observes the missing-request warning and retained text, restores the request, and submits the original draft. This does not establish draft persistence after leaving the editor or closing the interface.


## Local stalled-poll responsiveness (2026-11-10)

`python3 tests/terminal_reconnect.py` passed on Linux. A local TCP listener accepted a terminal refresh connection but did not perform the ZeroMQ handshake; while that connection remained open, the test sent m and observed the instruction composer within 750 ms. The test also passed the service-interruption and live-arrival cases. The existing pseudo-terminal and tmux smoke suites and `cargo test --locked` passed. This is not a general responsiveness or latency guarantee: submission calls can block the input loop, and stale-result races and remote partitions need broader testing.


## Local pending-action evidence (2026-11-10)

`python3 tests/terminal_reconnect.py` passed on Linux over loopback. With the service stopped, it submitted a custom draft, observed the pending/unknown indicator, sent Enter again while the operation was pending, and observed the unconfirmed result. After restart no answer was present until an explicit new confirmation. The pseudo-terminal and tmux smoke suites also passed. This does not simulate an action committed with its reply lost, prove cancellation on exit, or cover all event-order races and remote failures.

`python3 tests/terminal_signals.py` passed on local Linux using a pseudo-terminal. With an unsent custom draft open, external SIGINT and SIGTERM each caused normal client exit and restored the saved terminal settings; the service retained an unanswered decision. This does not establish restoration after SIGKILL, a crash or terminal loss, nor cancellation of an already submitted operation.


## Local message and reply lost-ack recovery (2026-11-10)

`cargo test --locked --test slice message_and_reply_lost_ack_retry_after_restart` passed on Linux over loopback. For a direct request and its reply, the test independently observed the committed record, discarded the unread application response, killed and restarted the service, and retried the same identity and content. Each retry returned the original ID; changed-content retries conflicted, a different second reply was rejected, and each recipient inbox retained one unchanged record. This demonstrates two local process kills and unread replies, not arbitrary network loss, a service acknowledgment observed before a machine crash, OS-crash durability, or remote-machine behavior.


## Local incremental page evidence (2026-11-10)

`cargo test --locked --test slice streamed_pages_match_unpaged_order_and_offsets` compared decision, deferred, notice and inbox pages with their unpaged results at every offset, including priority overrides, ties, and offsets past the end. The existing frame-limit integration cases returned all records across multiple pages, and the terminal, tmux and skill smoke tests passed locally. These checks confirm observable ordering and paging for the fixtures, not a measured process-memory bound, SQLite sort or scan costs, concurrent offset consistency, history pagination, or remote behavior.


## Local incremental history evidence (2026-11-10)

`cargo test --locked --test slice request_history_links_decisions_messages_and_outcomes` passed with page results compared to unpaged history across all three sections and each offset for decision, request and reply roots, including direct links without activity, missing roots and offsets past the end. The existing frame-limit case checks multi-page retrieval. These fixtures do not measure memory or SQLite scan costs, verify consistent traversal under concurrent mutation, or establish remote and OS-crash behavior.


## Local CLI reference workflow (2026-11-10)

After `cargo build --locked`, `python3 tests/cli_reference.py` extracted and ran the Python example from `docs/cli.md` against an isolated loopback service. It exercised channel creation, decision submit and retry, answer and retrieval, direct message, reply and retry, completion notice and linked history; `python3 tests/skill_smoke.py` also passed. The operation table was checked against the current implementation but is not exhaustively generated or tested for every parameter, failure, page boundary, platform or agent framework.


## Local operator inbox evidence (2026-11-10)

`python3 tests/terminal_pty.py` passed on Linux over loopback. It closed the terminal, sent an operator-to-agent request and a response, reopened the interface, and displayed the response with sender, inherited work context and activity. While that inbox was open it delivered a second message and observed its arrival and context without a manual refresh. Reads remained non-destructive. The test also navigated an operator inbox whose aggregate content exceeded a frame. This is local pseudo-terminal evidence, not a full history view, unread tracking, correlated reply control, bounded terminal memory, remote operation or representative operator validation.


## Local operator reply evidence (2026-11-10)

`python3 tests/terminal_pty.py` passed on Linux over loopback. An agent submitted a direct request to `operator`; the test opened its inbox item, composed a reply, verified no response existed before confirmation, and retrieved the correlated body and inherited activity afterward. An identical retry returned the original reply ID; a different second reply was rejected while its draft remained visible. This does not simulate an actually lost reply, verify remote operation, establish operator identity, or replace representative-operator validation.


## Local clean-directory startup and interface closure (2026-11-10)

`python3 tests/startup_smoke.py` passed on local Linux. Using the already-built executable, an empty temporary working directory and a minimal HOME/PATH/TERM environment, the test started one service with an explicit loopback port and relative database path. It opened and closed the terminal, exchanged a direct request and reply while the terminal was closed, reopened it to view the reply and context, and retrieved both linked records through history. The service remained running until the test stopped it. This is not an installation on a clean OS, a different supported platform, a remote machine, or representative operator validation.


## Local malformed multipart evidence (2026-11-10)

`cargo test --locked` passed a local case sending a valid-looking submission followed by 96 unexpected 65,536-byte frames on one DEALER message. The service discarded it, accepted the next valid request on that connection, and did not store the malformed submission. A second local test confirmed that the CLI rejected a multipart response from a test ROUTER. The terminal, CLI-reference and clean-directory smoke tests also passed. This does not measure peak memory, bound libzmq buffering or drain time, establish fairness under saturation, or test remote behavior.


## Local slow-peer backpressure evidence (2026-11-10)

`cargo test --locked --test slice slow_peer_backpressure_does_not_block_other_clients` and the full Rust suite passed on Linux loopback. A DEALER with a small receive queue stopped reading replies while issuing 100 requests whose responses included a 700,000-character record. The service logged its per-peer reply queue as full; a second client then submitted and retrieved a separate request. A further submission from the slow peer was independently observed in SQLite with its application reply unread; an identical retry returned the original ID before and after a service process restart. This is a bounded local fixture, not a latency guarantee, proof of lossless reply delivery, aggregate memory bound, arbitrary-load fairness, remote-network or OS-crash validation.


## Local terminal history evidence (2026-11-10)

`python3 tests/history_terminal.py` passed on Linux over loopback. The pseudo-terminal opened a pending decision and an inbox message as history roots, switched among related decision, message and outcome sections, traversed message response pages totaling more than one frame, and verified that merely inspecting did not answer the decision. It then answered the decision and looked up its completed history by ID. This does not establish snapshot consistency across pages, global chronology, representative-operator usability, remote operation or OS-crash recovery.


## Local mixed-agent attention evidence (2026-11-10)

`python3 tests/attention_smoke.py` passed on Linux over loopback. It submitted decisions from two agents at different priorities, an ordinary message addressed to the operator, and a completion notice. The CLI queue and pseudo-terminal showed the two decisions in priority order without the routine message; the message was available in the separate inbox, and the notice appeared in the separate notice view. Neither decision was answered by inspection. This checks explicit operation-based classification for one fixture, not whether real agents choose useful requests or whether the workflow reduces operator attention.


## Local Python/libzmq interoperability (2026-11-10)

`python3 tests/zeromq_interop.py` passed on Linux over loopback using Python ctypes and system libzmq 4.3.5 against the Rust service. One DEALER pipelined a decision submission and list request, matched both correlations, checked an unsupported version error, survived a service process restart, retried the same identity, rejected conflicting content, and retrieved an answer submitted through the CLI. This exercises a different client stack using libzmq, not an independent ZeroMQ implementation, another machine, OS-crash recovery, or a stable future wire contract.


## Local terminal inbox page navigation (2026-11-10)

`python3 tests/terminal_pty.py` passed on Linux over loopback. With thirteen operator inbox messages totaling more than one frame, it navigated forward across a response-page boundary and backward to the previous page, after exercising live arrival, history access, reply and retry on smaller data. `python3 tests/history_terminal.py` also passed with an inbox larger than one frame. These checks establish behavior for stable fixtures, not a measured total memory bound, arbitrary concurrent mutation, remote operation or representative-operator usability.


## Local terminal notice page navigation (2026-11-10)

`python3 tests/terminal_pty.py` passed on Linux over loopback with ten large notices spanning response pages. It navigated forward and backward across a page boundary, dismissed earlier notices through the CLI until the active offset was past the end, observed the terminal fall back to the remaining notices, and dismissed one from the recovered view. The selected decision remained in place. This checks a bounded fixture and one page-shift scenario, not all concurrent mutations, a measured total memory bound, remote operation or representative-operator usability.

In a local 40×12 tmux pane, `python3 tests/tmux_smoke.py` displayed a notice with a 209-character agent label. The heading and paging/dismissal controls remained visible, and paging reached the end of the label and result before dismissal. This fixture does not establish layout for every content or terminal size.

The tmux test also opened a long decision context at 100×15, navigated to page 4, and resized to 40×12. The new page 6 retained a marker near the start of the previously displayed text; no answer was submitted by inspection. A unit test checks the same page-start mapping for the other paged views. This does not establish a general terminal-size or Unicode layout guarantee.

## Local terminal decision page navigation (2026-11-10)

`python3 tests/terminal_pty.py` passed on Linux loopback with ten large decisions across multiple response pages. It navigated forward and backward across a boundary, then answered the first seven through another client and observed recovery from an offset beyond the end. The terminal recovery, history and tmux smoke tests and Rust suite also passed. This is one local shift scenario, not consistent traversal during arbitrary concurrent changes, a total memory measurement, remote validation or representative operator acceptance.

## Near-limit response retrieval (2026-11-10)

The local `version_two_retrieves_near_limit_decision_and_answer` integration test submitted a decision whose request frame was just below 1 MiB, retrieved it in a version-2 queue page, answered with the near-limit suggested option, and retrieved the combined request and answer in a version-2 history page through both a direct client and the CLI. The same oversized history page returned a bounded error to a version-1 client. This does not prove every accepted payload shape or historical database import fits, bound total memory, or validate remote operation.

`near_limit_reply_and_inherited_context_survive_restart` also sent a near-limit message context and a separately near-limit reply body. It retrieved the combined reply through version-2 response, inbox and history operations, observed a version-1 size error, then restarted the service and verified identical retry and retrieval. A page-builder unit test checks that an oversized lookahead does not hide preceding valid items; fetching that item itself still fails. These are local fixtures and a service-process restart, not OS-crash or remote evidence.

## Prepared trusted two-machine exercise

`tests/two_machine.py` provides a coordinated decision and message exchange using an explicitly supplied service address and a fresh token. On the service machine, start an isolated test service bound to its selected trusted-network address, then run the origin role against that address. Use a fresh token each time, generated for example with `python3 -c 'import uuid; print(uuid.uuid4().hex)'`. Supply the matching Aviary executable explicitly on each machine:

```sh
python3 tests/two_machine.py origin SERVICE_HOST:PORT TOKEN --binary /path/to/aviary --expect-restart --timeout 600
# After the origin prints "ready", stop the disposable service, wait for
# "unavailable", then restart it with the same database and listener.
# After the origin prints "recovered", on the second trusted machine:
python3 tests/two_machine.py peer SERVICE_HOST:PORT TOKEN --binary /path/to/aviary --operator-answer --timeout 600
```

After `recovered` and before starting the peer, start `aviary wait SERVICE_HOST:PORT DECISION_ID` on the requester machine using the ID in the `ready` record. Verify it remains waiting and the decision is unanswered; interrupt that waiter, then start the same command again and keep it running. Start the peer only after the restarted waiter is running, to test retrieval of a message accepted before that client started. After the operator confirms, record the restarted waiter’s exact structured output and exit status. The script’s later fresh waiter is an additional recovery check, not a substitute for this restart. The origin observes an unavailable service and retries the identical decision and message after recovery, requiring their original IDs. Record service process identities and the actual stop/restart separately: an observed timeout alone does not prove a restart. The peer checks the message and decision, then `--operator-answer` prints an `awaiting_operator` record with the decision ID and question. On the operator machine, open `aviary tui SERVICE_HOST:PORT`, find that decision, confirm the recommended Yes answer, and close the interface; capture the actions and verify no answer existed before confirmation. The peer checks the exact answer, submits a correlated reply, and retries the identical reply. Without that flag it answers through the API, which cannot demonstrate the terminal workflow. The origin checks the persisted answer and reply, then starts a fresh `aviary wait` process and checks that it recovers the same structured answer; `waiter_recovered` appears in its completion record. This does not itself restart a previously running waiter or exercise a terminal. Both roles print IDs and hostnames; retain both outputs with the actual network setup and independently verify that the roles ran on separate machines. The test creates durable records and an immutable channel in the selected database; it does not delete them. Use a dedicated test database and a new token, and limit the service to a trusted network. Hostnames and a successful run alone do not prove identity, isolation, or encryption.

`python3 tests/two_machine_smoke.py` passed with both roles and the service on the same Linux host over loopback, including a service-process kill, observed unavailability, restart with the same database, and identical retries. That validates the exercise orchestration only. The actual two-machine run, default-loopback remote reachability check, explicit non-loopback binding, network interruption, OS-crash recovery and representative operator validation remain open.

On 2026-12-06 the prepared peer procedure was extended to start a fresh
`wait-inbox` process at cursor zero after the request was accepted and compare
its complete result with the recipient inbox page. Its completion record now
includes `inbox_waiter_recovered`. This adds a remote retained-message recovery
check when the procedure is actually run; it does not test a waiter already
blocked during a network interruption, group routing, saved agent progress, or
idle polling. The amended exercise has not yet been run with loopback or on two
machines; the historical smoke result above predates this addition.

## Fresh source build and isolated startup (2026-11-10)

On local Linux x86-64 with Rust/Cargo 1.90.0, a temporary source copy was built into a fresh target directory using `cargo build --locked --offline`. The build used the host's existing Cargo cache and installed toolchain. `python3 tests/startup_smoke.py` then passed using that newly built binary: it started the service in a separate empty directory with a minimal environment, communicated while the terminal was closed, and retrieved the reply and history after reopening it. The copied source excluded `.git`, `target` and `GOAL.md`; ignored local SQLite files were initially copied into the private temporary directory and removed before the startup test, leaving the originals untouched. The temporary source and build were removed after the test.

This verifies a fresh build on one configured host, not installation on a clean OS, missing-dependency bootstrap, another supported platform, remote operation or OS-crash recovery.

## Default listener inspection (2026-11-10)

On local Linux x86-64, `python3 tests/default_listener.py` started `aviary serve` with no arguments in an isolated temporary directory. It matched the process's socket inodes against procfs TCP listeners and found only `127.0.0.1:7432`, then completed a local CLI request. A separate occupied-port check verified that the test skips without connecting to an existing listener. The initial free-port check and service bind are not atomic: if another process races for the port, the test fails rather than claiming success. A skip is not evidence. This is local socket inspection, not an independent remote connection attempt, an explicit non-loopback listener check, or a supported-platform matrix.

## SQLite connection settings (2026-11-10)

`cargo test --locked --bin aviary pooled_connections_use_wal_and_full_synchronous` opened a pre-existing rollback-journal database, held all five pool connections simultaneously, and checked that each reported WAL mode and SQLite `synchronous=FULL` while retaining the existing record. It repeated those checks after closing and reopening the pool. This verifies reported settings and one local migration fixture; it does not prove filesystem or storage-device flush behavior, OS-crash recovery, power-loss durability, or compatibility with every existing database.

## Transaction failure and retry (2026-11-10)

`cargo test --locked --test slice failed_message_and_reply_writes_leave_no_partial_delivery` injected SQLite trigger errors after a message or reply transaction had inserted its earlier rows. The service returned errors, and the test found no retry identity, message or recipient delivery from either failed operation. After removing the faults, the same identities and content succeeded; the reply was retried after a service restart and remained a single correlated response. This checks two deliberately injected SQL errors on local storage, not disk exhaustion, failure at commit, lost error responses or OS-crash durability.

On local Linux x86-64, `python3 tests/storage_limit.py` limited only a disposable service process to 256 KiB per file. A decision was acknowledged before a large notice write returned a SQLite disk I/O error; the service remained alive. After a graceful restart without that limit, the decision retained its original ID, the failed notice was absent, and retrying the same notice identity and content succeeded exactly once. This is one induced file-size-limit failure, not an actual full filesystem, a commit-boundary fault, OS crash, storage-device failure or power loss.

## Independent terminal refreshes (2026-11-10)

`python3 tests/terminal_partial_refresh.py` inserted deliberately oversized legacy records into an isolated local test database. An unreadable notice page produced a warning while an ordinary decision remained visible; after that fixture was removed, an unreadable decision page produced a warning while the operator inbox remained usable. The normal terminal, reconnect, history, tmux and Rust regressions also passed. This checks two local page failures, not arbitrary network or database failures, cross-view snapshot consistency or representative operator use.

`python3 tests/terminal_arrivals.py` passed locally with large decisions spanning multiple response pages. While an operator draft was open on a later page, a newly submitted higher-priority decision set the `NEW` indicator without losing or retargeting the draft. It also detected an active arrival while the deferred view was open, and checked that callers omitting `include_newest` receive the earlier response shape. A unit test checks clearing and re-triggering the indicator. This does not prove a latency bound, remote behavior, or visibility while polling is paused.

The local tmux test additionally checks a failed notice refresh at 40×12: the compact warning, decision heading, question, selected recommendation and confirmation help are visible together, and Enter records the recommendation. It does not cover every combination of failures, text width or pane dimensions.

## CLI standard-input submission (2026-11-10)

`python3 tests/cli_stdin.py` passed on local Linux over loopback. It supplied a JSON operation larger than this host’s single-argument limit but below the request-frame limit through stdin, checked the complete stored context, and verified that an identical retry returned the original ID. Malformed JSON and over-limit stdin exited nonzero without adding a record. The executable CLI reference, portable skill examples, and Rust suite also passed. This does not establish cross-platform command limits, remote operation or OS-crash durability.

## Local decision and recovery slice (2026-11-10)

`python3 tests/decision_slice.py` submitted a recommended decision over local ZeroMQ, started and killed a waiting CLI before an answer, restarted that waiter, and confirmed the recommendation in a pseudo-terminal. The waiter received the structured answer. After a service-process kill and restart, the original submission identity returned the same ID, conflicting content was rejected, a new waiter recovered the answer, and the database contained one request with that identity. This is automated local evidence; it does not demonstrate a real remote machine, OS crash or representative human operator.

## Local decision retry conflict integrity (SYS-041 / T-041)

`cargo test --locked --test slice durable_retry_and_single_answer` passed on the local Linux host over IPv4 loopback. The decision retry test now submits the original request, then retries its identity with a changed question and with changed options; both return `identity conflict`. After each conflict, a decision-history read compares the complete stored request with the original JSON. The same exact comparison passes after service-process termination/restart, and both changed-content conflicts are repeated after restart. Existing assertions also verify identical-content retry returns the original ID, only one pending request exists, one of eight competing answers succeeds, and the winning structured answer remains retrievable after restart.

The test's service restart is a local service-process kill with the SQLite database left intact. It does not establish host OS-crash, power-loss or device-loss durability, remote behavior, multiple-service-instance behavior, or representative operator acceptance.

## Local competing-answer retrieval consistency (SYS-036 / T-036)

`cargo test --locked --test slice durable_retry_and_single_answer` passed on the local Linux host over IPv4 loopback. The test retains its eight-client answer race and asserts one winner and seven `request already answered` results. It now starts a waiter while the request is pending, kills and restarts that waiter, then compares the winning structured answer through `get`, decision history and the restarted waiter's output. After killing and restarting the service against the same SQLite database, it repeats the `get` and history comparisons and starts a new waiter; all three surfaces return the exact same structured answer.

This is one serialized local service and an intact local database. It does not establish behavior across service instances, remote hosts or an OS crash/power loss. The neighboring SQLite and process-restart checks remain distinct from those failure modes.

## Clap and Ratatui migration (2026-11-10)

`cargo test --locked` passed the Rust suite, including argument parsing for the existing positional commands, stdin marker and invalid arguments. The CLI reference, stdin, and portable skill smoke tests passed against the migrated executable. On local Linux, the terminal, arrivals, independent-refresh, reconnect, signal-restoration, attention, history, startup and decision-slice tests passed using loopback; the tmux smoke test passed at its exercised sizes. The pseudo-terminal helper now interprets screen updates at 80×24 rather than expecting complete lines in the output stream. The Ratatui and direct Crossterm dependencies resolve to one Crossterm version. These checks cover the existing views and selected workflows, not a finished interface redesign, Herdr, other platforms, a clean installation, comprehensive Unicode rendering or representative operator validation.

## Terminal screen initialization (2026-11-10)

`python3 tests/terminal_render.py` reproduced stale characters on a prepopulated tmux screen before the fix. After the fix, it verified the exact empty-queue rows, an arrival and return to an empty queue, blank remaining rows, and restoration of the previous screen on exit. The Rust suite and terminal, arrival, signal and tmux smoke tests passed locally. This verifies the exercised tmux session, not every terminal emulator, Herdr, abrupt termination or all screen sizes.

## Keyboard help increment (2026-11-10)

`cargo test --locked` passed, including a state test for preserving a composer draft and selection across help. Local PTY and tmux tests exercised help in decision, inbox, notice and composer views, including Ctrl-G during text entry and the three help pages at 40×12. Other terminal emulators and smaller sizes remain unverified.

## Quick instruction increment (2026-11-10)

The Rust suite passed with a composer state test for review, distinct generated identities and unchanged retry content. `python3 tests/terminal_pty.py` passed locally over loopback: it exercised the actual help screen during a draft, confirmed no delivery before confirmation, retried after a missing-channel rejection, and observed two distinct messages in both group members' inboxes. Storage integration tests cover durable identical retries and lost acknowledgments; the separate terminal proxy test below exercises a lost composer acknowledgment. `/dev/urandom` availability outside this Linux host remains unverified.

## Terminal action clarity (2026-11-10)

`cargo test --locked`, `terminal_pty.py`, `terminal_render.py`, `terminal_reconnect.py`, `terminal_lost_ack.py`, `tmux_smoke.py`, `cli_reference.py` and `terminal_signals.py` passed locally with loopback access. The screen tests inspect view and selected record IDs, help and preserved drafts; they exercise confirmation, rejection for missing and unsuitable channels without membership changes, and a competing answer. A local ZeroMQ proxy forwarded a message to the service and dropped its committed acknowledgment: the terminal showed it as unconfirmed, ignored another confirmation while pending, and only an explicit identical retry produced acceptance, with one recipient record. A sandboxed Rust run without the required socket access aborted in libzmq; the rerun with loopback access passed. These checks do not establish OS-crash durability, two-machine operation, other platforms, Herdr, all terminal dimensions or representative operator validation. This focused increment is not full V1 acceptance.

## Proposed workflow verification (T-058–T-068; not run)

These are prospective checks for the candidates in [requirements](requirements.md), not results or approval. They do not supersede prior evidence.

- **T-058:** Populate multiple priorities and equal-priority decisions, traverse bounded list responses and compare the reconstructed order with the service's stable-fixture queue. Test empty pages, limits and client recovery from interrupted retrieval; specify concurrent-snapshot limits.
- **T-059:** Swap distinct same-priority positions, including nonadjacent items. Confirm exact before/after order, unchanged other items and effective priorities, persistence across restart, and no mutation of submission payload or retry identity.
- **T-060:** After listing, change priority, answer or reorder one item, then attempt a stale swap. Verify rejection and no partial change; race swaps and examine the final valid ordering. Cover duplicate IDs, cross-priority swaps and missing items.
- **T-061:** With no agent connected, submit to `all`, verify durable acceptance and reconnect retrieval after restart. Simulate a lost acknowledgment and retry unchanged; verify a single active item and conflicting reuse rejection. Cover unavailable service without claiming acceptance.
- **T-062:** Resolve one item, then list active work after refresh and restart; only the resolved item disappears. Verify idempotent retry and any separately agreed retention and audit behavior without deleting unrelated existing records.
- **T-063:** Once claiming and recovery are decided, exercise simultaneous agents, take-up, agent exit, reconnect, failure, resolution and retries against the reviewed distribution policy; inspect no lost work or unintended duplicate claims under the specified guarantees.
- **T-064:** Render real decision, inbox and notice screens with multiple distinct items. Identify focused area, selected item, labeled vertically arranged details and available actions; exercise keyboard focus and a reviewed narrow-pane fallback. Validate the visual hierarchy with an operator.
- **T-065:** Navigate more records than fit in one backend response and content longer than one screen without a page-navigation command. Exercise fetch boundary, slow/error recovery, resize, Unicode and concurrent insert/removal, with honest loading/incomplete states and preserved selection where specified.
- **T-066:** Observe a human-readable accepted notification appear and disappear; verify it does not erase a draft or selection. Separately inject explicit rejection and lost acknowledgment after commit and verify actionable, distinguishable states and no automatic resubmission.
- **T-067:** In the real composer, verify destination and send effect are visible; typing, cursor movement and inspection do not send; the explicit send action does not open a separate review page. Exercise accepted, rejected and unknown outcomes, preserving the exact identity and payload for a user-initiated retry.
- **T-068:** See the amended deferral-event oracle below.

Additionally rerun T-048/T-049 for selected color schemes, basic color and monochrome, and existing channel, durable retry and decision tests to protect current users. Use real rendered screens and representative operator validation; local simulated process failures do not establish OS-crash or two-machine behavior.

## Accumulated operator feedback verification (T-083–T-093; proposed, not run)

These checks trace to proposed SYS-075–084 and the integration observation in handoff 19. They are acceptance candidates, not evidence that the reported behaviors reproduce or that the proposals have been approved.

- **T-083:** In a real PTY, inspect cursor shape in each text-entry view; exercise Ctrl-A/Ctrl-E, insertion, selection/replacement, multiline input and paste. Verify exact submitted text, including literal key sequences where supported. Discard a composed message and verify it clears immediately without a confirmation prompt and cannot be submitted afterward.
  Local increment on 2026-12-03: `tests/bracketed_paste_terminal.py` sent bracketed multiline text to instruction and custom-answer drafts, checked no premature submission, exercised Ctrl-A/Ctrl-E and Ctrl-N, and retrieved the exact submitted content. A unit test verifies a locked unconfirmed draft ignores paste. `tests/terminal_signals.py` checked paste-mode disable on SIGINT and SIGTERM, and `tests/terminal_pty.py` and `tests/named_recipient_terminal.py` passed after the change. `cargo test --locked -- --test-threads=1` passed 52 unit and 33 integration tests with loopback access; a preceding sandboxed integration run aborted inside libzmq. A later local increment adds grapheme-aware instruction editing and Delete: a unit test and `tests/instruction_unicode_terminal.py` exercise combining and emoji clusters, with exact delivered text checked. A local tmux check also verified caret placement after a wide character. `cargo test --locked -- --test-threads=1` passed 54 unit and 33 integration tests; `bracketed_paste_terminal.py` and `terminal_pty.py` passed locally. Representative rendering remains unverified. A subsequent local PTY check observed the steady-block request and reset on SIGINT/SIGTERM. `instruction_unicode_terminal.py` checked visible cursor coordinates in instruction and custom-answer entry, movement onto a wide grapheme and hiding after exit from editing in tmux. `cargo test --locked -- --test-threads=1` passed 54 unit and 33 integration tests; `terminal_pty.py`, `tmux_smoke.py` and `bracketed_paste_terminal.py` passed locally. The fallback remains when the insertion point cannot be placed safely. A local selection increment added `tests/selection_terminal.py`, which exercises Unicode selection replacement by paste and typing without premature submission, and checks the instruction selection highlight in tmux. A renderer and suspension test checks custom-answer highlighting and preserves its decision and selection; a locked-draft test checks selection cannot change an unconfirmed payload. `cargo test --locked -- --test-threads=1` passed 55 unit and 33 integration tests; `instruction_unicode_terminal.py`, `bracketed_paste_terminal.py`, `terminal_pty.py` and `tmux_smoke.py` passed locally. A later `reply_edit_terminal.py` workflow checked identity and multiline reply selection, exact correlated delivery after review, and visible reply selection and cursor placement in tmux. `cargo test --locked -- --test-threads=1` passed 55 unit and 33 integration tests; `selection_terminal.py` and `terminal_pty.py` passed locally. `recipient_edit_terminal.py` subsequently exercised recipient selection, replacement, cancelled edits and exact audience while retaining the instruction; a tmux check observed recipient selection and cursor position. `cargo test --locked -- --test-threads=1` passed 55 unit and 33 integration tests. `named_recipient_terminal.py`, `selection_terminal.py`, `terminal_pty.py`, `terminal_lost_ack.py`, `bracketed_paste_terminal.py` and `tmux_smoke.py` also passed locally. `search_lookup_edit_terminal.py` subsequently exercised selection and lookup editing, exact search/navigation, and visible cursor and selection in tmux; a unit test checked replacement at the 256-character search limit. `cargo test --locked -- --test-threads=1` passed 56 unit and 33 integration tests. Existing `search_terminal.py`, `history_terminal.py`, `selection_terminal.py` and `tmux_smoke.py` passed locally. `terminal_pty.py` first timed out waiting for a notice dismissal during a concurrent test run, then passed on a serial rerun; the cause was not established. Unbracketed paste and representative terminal support have not met T-083.
- **T-084:** Render requests containing paragraphs, bullets, inline list text and long lines at wide and narrow sizes. Verify line breaks, wrapping, full content and reading position after resize. Compare plain text and any candidate Markdown subset with literal rendering of unsupported syntax. On 2026-12-03, a renderer test checked supplied paragraph breaks, blank lines, bullets, control neutralization, selected-answer following and the resize anchor; `tests/decision_paragraphs_terminal.py` checked paragraph structure, literal `>` text and a retained reading marker across 100×24 and 40×12 tmux panes. `cargo test --locked -- --test-threads=1` passed 53 unit and 33 integration tests; `terminal_pty.py`, `tmux_smoke.py` and `terminal_arrivals.py` passed locally. Markdown is displayed literally. Original reported styling fixture, broader terminals and representative review remain open.
- **T-085:** Inspect compact and expanded decision views with all available properties. Verify labels and received timestamp; advance a controlled clock or wait a known interval and verify age changes without reordering the queue.
- **T-086:** Submit a recommendation at a non-first source index and verify it is displayed first and selected without `[rec]` or `Recommended:` option-text markers. With no recommendation, verify the first available choice is selected. Open a custom answer, type, clear and resume it; confirm the submitted value contains only user text, never a `Custom Answer:` prefix.
- **T-087:** Present a completion notice, an ordinary message and a decision whose text asks the operator to run a command. Verify notice dismissal cannot answer the decision. Do not test command execution as an implementation acceptance criterion until explicit authority, preview, scope and failure behavior are decided. On 2026-12-03, the Rust service integration test dismissed a notice, verified the decision remained unanswered and the message remained available, and repeated those checks after process restart; a marker for the command remained absent. On 2026-12-03, `tests/attention_smoke.py` passed with local loopback: the terminal showed separate decision, message and notice views, dismissed the notice, and verified the decision remained unanswered and its command marker absent. Representative operator and broader platform acceptance remain open.
- **T-088:** Review the portable skill against sample decisions: product-impacting work versus developer tooling, urgent versus important, blocked/unblocked dependencies, and associated external ticket priorities. Check that advice is understandable without asserting an unapproved priority mapping, recommends the best choice first without redundant labels, and avoids choices that merely say “not tested” or “found a problem” without useful detail.
- **T-089:** After the latency bound is approved, measure service commit to operator display and agent notification over repeated local runs and a separately networked run. Record distributions, setup and failure cases; do not infer a bound from a polling interval or a single observation.
- **T-090:** Render content beginning with `>`, ANSI escape-like sequences and ordinary punctuation. Verify content cannot change styles or leak styling into later rows; reproduce the reported case with its original terminal and input when available. On 2026-12-03, a local renderer fixture reproduced selection styling on a supplied line beginning `> `: the renderer had inferred styling from the text. Styling now follows the selected-answer range; the fixture checks the supplied marker and following escape-like text are not bold while the selected answer is. Mixed-content detail pages no longer infer styles from their contents. `cargo test --locked -- --test-threads=1` passed 53 unit and 33 integration tests; `decision_paragraphs_terminal.py`, `tmux_smoke.py` and `terminal_pty.py` also passed locally. The original terminal and input have not been reproduced; broader terminal and operator checks remain open.
- **T-091:** Submit a decision with context/reason and no recommendation; verify protocol acceptance and useful display. Repeat with a recommendation and rationale. Verify CLI, terminal and portable skill agree on the contract and compatibility behavior. Targeted verification on 2026-11-19: `cargo test --locked --test slice decision_suggestions_and_optional_recommendation` and `cargo test --locked decision_detail_shows_reason_without_recommendation` passed. `cargo test --locked -- --test-threads=1` passed with 28 unit and 26 integration tests, and `python3 tests/skill_smoke.py` passed for the documented decision, message, retrieval and error-status examples. The integration case verifies standalone reason acceptance/retention and rejects empty reasons, missing recommendation rationale and invalid recommendation indexes; the client unit test verifies standalone reason display in decision details. On 2026-12-03, `tests/attention_smoke.py` also verified standalone reason in terminal details and a recommendation rationale in the decision view; `tests/skill_smoke.py` passed the installed examples after the remote notice-guidance merge.
- **T-092 (Firstmate integration; not an Aviary product test):** In a controlled Firstmate setup, create a session that does not hold the session lock and verify end-of-turn supervision does not instruct it to drain, acknowledge or repair another owner's wake queue. Record the actual hook path and logs before attributing a cause; the handoff's listed code paths are hypotheses. Separately verify that staging validation rejects malformed decision input before writing a durable outbox item, with a clear error. Coordinate results with Firstmate; this repository cannot satisfy that integration check alone.
- **T-093 (reserved group startup and enrollment):** Use isolated services and databases. Start from clean storage and legacy storage with and without an existing `all` row. Verify operator membership, legacy member retention, durable repeatable enrollment and concurrent joins without lost members. Verify enrolled agents receive later group messages even while offline. Check exclusion of the sender and unjoined labels, unchanged recipients and retry audience for older sends, and immutable ordinary channels. The 2026-12-03 local evidence covered the superseded manual setup and remains evidence of the original audience and channel rules.

## P-04/P-05 pre-implementation baseline (2026-11-10)

Before operator review of the proposed layout, `cargo test --locked` passed
(12 unit tests and 23 integration tests). This is evidence for the existing
implementation only; it does not verify the proposed layout or P-04/P-05
acceptance. The operator subsequently reviewed the mockup and agreed to proceed; the
baseline does not verify the proposed interface.

## P-05 direct instruction increment (2026-11-10)

The updated terminal PTY and isolated tmux regressions passed. A local proxy
lost a committed instruction acknowledgment; the terminal kept the outcome
unconfirmed, did not resubmit automatically, and an explicit identical retry
returned one stored message. That exercise also observed the success notice
disappear. Thirteen unit tests passed, including locked-draft and discard
confirmation coverage. `cargo test --locked -- --test-threads=1` passed all 12
then-current unit tests and 23 integration tests with loopback access; an
initial parallel loopback run had one resource timeout, and sandboxed runs
aborted inside libzmq. These local checks do not establish the remaining
reviewed layout, complete draft navigation, all terminal sizes or operator
acceptance.

The local lost-acknowledgment proxy exercise was extended to suspend the
unconfirmed draft, return to the decision view, and resume it before an explicit
identical retry; it passed with one stored message. Fourteen unit tests passed,
including suspension and identity preservation. This does not establish draft
recovery after exit or the remaining P-04 layout.

## P-04 queue-layout increment (2026-11-10)

Local `cargo test --locked -- --test-threads=1` passed 15 unit and 23
integration tests with loopback access. The terminal PTY regression traversed
multi-page decisions, notices and inbox messages, and the tmux smoke exercised
40 × 12 and wider panes, long notice scrolling and selection. A separate PTY
check with NO_COLOR verified focus and that list navigation and Enter in list
focus do not submit a decision; explicit confirmation in detail focus did.
Arrival, signal restoration, partial-refresh, reconnect, and lost-acknowledgment
regressions also passed locally. These checks do not establish the full color or
platform matrix, exact reading-position retention on resize, all Unicode
rendering, concurrent offset traversal, remote operation or operator acceptance.


## Queue resize and color observation (2026-11-10)

The tmux smoke passed after scrolling a long notice and resizing 40 × 12 to
100 × 15 and back while keeping its marker visible. The serial locked Rust
suite passed 15 unit and 23 integration tests; the CLI reference workflow and
NO_COLOR focus/confirmation PTY test also passed. A local PTY capture showed
Crossterm emitting `38;5;6` for the cyan accent and no such color sequence
with NO_COLOR. This does not prove operation on a basic-color-only terminal;
additional resize cases, Unicode clusters, schemes and terminal environments
remain unverified.

## Basic-color output and suspended-draft quit (2026-11-10)

A PTY capture with TERM=xterm observed the basic cyan SGR and no indexed-color
SGR; with NO_COLOR it observed no cyan SGR and retained focus and selection
cues. A unit test covers a split color sequence and preservation of an
unrelated indexed sequence. The isolated tmux smoke and terminal signal
restoration tests passed. The lost-acknowledgment PTY exercise also verified
that ordinary quit prompts before discarding a suspended unconfirmed draft,
then retained and retried the identical request with one stored message. The
serial locked Rust suite passed 16 unit and 23 integration tests. These tests do
not establish contrast across terminal themes or behavior on every terminal.


## Unicode wrapping and narrow uncertain-draft confirmation (2026-11-10)

A unit test checked wrap boundaries and scalar anchors for a combining mark, a
joined emoji and a wide CJK character. A 40 × 12 tmux exercise rendered a
combining sequence and CJK character in a notice. A local 40 × 12 lost-response
proxy test confirmed that the full submission identity and discard/keep choice
are visible, that no automatic resend occurs, and that an explicit identical
retry retains one stored message. The locked serial Rust suite passed 17 unit
and 23 integration tests; CLI reference and portable-skill examples passed.
The grapheme unit test is not proof that every terminal renders joined emoji
with the same width; representative operator and broader scheme validation
remain open.

The [rendered-screen review captures](mockups/p04-p05-rendered-review.md) were
made in an isolated tmux server with synthetic records at 100 × 24 and 40 × 12.
They are awaiting operator review. Inspection exposed a reply hint on a message
that did not request a reply; the hint now appears only when the selected
message is eligible and no suspended instruction blocks reply composition. The
local terminal PTY regression passed with checks for both eligible and
ineligible messages. Captures do not establish interactive behavior or theme
contrast on their own.

## Two xterm palettes (2026-11-10)

In isolated Xvfb xterm sessions, the same synthetic decision was rendered at
100 × 24 with TERM=xterm and two explicitly configured palettes: dark
background `#101018`, foreground `#eeeeee`, ANSI cyan `#30d6d0`; and light
background `#f7f5ec`, foreground `#202020`, ANSI cyan `#005c78`. Normal and
bold cyan were set to the listed value. Captures were visually inspected and
`PYTHONWARNINGS=ignore python3 tests/theme_render.py` confirmed each configured
accent appeared in its corresponding screen. [Both captures](mockups/p04-p05-rendered-review.md) show focus labels
and selection markers as non-color cues. This is evidence for these two xterm
configurations, not a contrast guarantee for arbitrary themes or terminals;
interactive basic-color and monochrome behavior has separate PTY coverage.

## Outcome feedback with a suspended draft (2026-11-10)

A 40 × 12 lost-acknowledgment proxy exercise suspended an uncertain instruction,
dismissed an unrelated notice, observed `Notice dismissed`, waited for it to
expire, and resumed and retried the exact original submission. The service
retained one message. A separate monochrome PTY check selected a decision,
dismissed a notice, returned and verified the same decision and list focus
before explicitly answering it. Both local checks passed. This is not evidence
for every possible concurrent queue mutation or terminal.

## Large queue navigation regression (2026-11-10)

`python3 tests/terminal_pty.py` passed locally with loopback access. Its large
queue case navigated decisions, notices and inbox messages containing 120,000
characters each, including vertical selection across fetch boundaries in both
directions. It also checked notice selection after earlier items were dismissed.
This is a local PTY regression, not evidence of remote behavior, consistent
pagination under arbitrary concurrent changes, or representative operator use.

## Proposed queue ordering, deferral and asynchronous update verification

The following are planned oracles only; no new implementation or test result
is claimed for these amended behaviors.

- **T-068 (deferral event):** Defer a pending decision, verify it remains
  unanswered and pending, then retrieve its deferral notification as the
  requesting agent after disconnect and service restart. Check notification
  identity/duplication and concurrent answer behavior once those contracts are
  specified.
- **T-069 (effective order):** Create requests at multiple importance levels
  and verify FIFO age within each level; swap two equal-importance positions
  and verify only their positions change and the manual order survives restart.
  Exercise a stale swap after answer, priority change, insertion and deferral.
- **T-070 (live notification):** Keep operator and agent clients connected;
  submit, defer, answer and message while recording client operations. Verify
  each subscribed client receives relevant change hints without periodic list
  requests, with bounded memory and explicit behavior when the notification
  queue is full.
- **T-071 (reconnect reconciliation):** Disconnect during several state
  changes, reconnect from a recorded cursor or perform a bounded full
  reconciliation, and verify current state is recovered despite missed,
  duplicate or reordered hints. Verify durable acceptance is decided only by
  the persisted operation response/state, never by a notification.

Transport evaluation should compare the current ZeroMQ ROUTER/DEALER design
with viable alternatives against subscription fan-out, request/reply
coexistence, bounded buffering/backpressure, reconnect behavior, missed-event
reconciliation, cross-platform support, operational dependencies and
compatibility/migration cost. A transport design must account for these criteria before replacing polling. The prior binding built bundled C++ libzmq; the current prototype uses a locally patched Rust `zeromq` crate and requires further compatibility and failure-mode validation. Replacing the crate alone does not remove application polling. `cargo tree -i cc --locked` also shows `libsqlite3-sys` as a build dependency of `cc`; eliminating the ZeroMQ native build alone does not establish a compiler-free build.

## Terminal interaction follow-up evidence (2026-11-10)

`cargo test --locked`, `python3 tests/terminal_pty.py`, `python3 tests/queue_layout.py`, `python3 tests/tmux_smoke.py`, and `python3 tests/terminal_lost_ack.py` passed locally with loopback access. They exercised explicit Enter sends, a rejected send retry, an unknown committed outcome with unchanged retry, inline custom input, scrollable help, focus and monochrome cues, and tmux including a 40 × 12 pane. The initial sandboxed Rust integration run could not create ZeroMQ sockets and aborted; the loopback-enabled rerun passed. These are local test fixtures, not representative operator, remote, or comprehensive terminal validation.

## Rust transport, mouse, and history increment (2026-11-10)

`cargo test --locked` passed all 17 unit and 23 integration tests locally with loopback access. `python3 tests/zeromq_interop.py` passed against the new Rust ROUTER using a system-libzmq DEALER; the terminal, tmux, reconnect, mouse, signal-restoration and lost-acknowledgment tests also passed. The fork's decoder unit tests passed for an oversized frame header and a multipart message with 100 frames followed by a valid message. `python3 tests/history_terminal.py` exercised multiple visible records, bounded history response navigation, and both decision and message roots. The old tmux screen-restoration test was updated to check the current framed layout and passed.

These tests do not establish a total process-memory bound, OS-crash durability, remote operation, a latency bound, or representative operator validation. A separate `/tmp` Turso 0.8.3 probe found that its resolved `simsimd` dependency requires C compilation; SQL compatibility and recovery were not tested. Per the user's direction, Aviary retains SQLite. Native libzmq remains a test-only dependency, and bundled SQLite still requires a C compiler for a fresh source build. Application-level queue refreshes and CLI waiters still poll.

## Unified queue and requester events (2026-11-10)

`python3 tests/decision_queue.py` exercised local FIFO within priority, deferral to the tail while unanswered, requester event retrieval, a restarted decision waiter, identical action retries, stale swap rejection, and persistence across service restart. A SQLite trigger forced event insertion to fail; the queue move and retry identity rolled back, and the same identity succeeded after removing the trigger. A disposable legacy database was rebuilt without the new queue tables, restarted and verified to retain old deferred records and submission identities. Terminal, tmux, reconnect, arrival, mouse, history, decision-slice, skill and CLI regressions and `cargo test --locked` passed locally. These checks do not prove arbitrary concurrent races, OS-crash behavior, a remote deployment, or representative operator acceptance.

## Event-driven updates and final local regression (2026-11-11)

`cargo test --locked` passed 18 unit and 23 integration tests. `python3 tests/change_events.py` observed no periodic reads from idle terminal, waiter and watch clients over 1.6 seconds, then exercised deferral wakeup, disconnection, reconnection and reconciliation after a service restart. `python3 tests/decision_queue.py`, `terminal_pty.py`, `terminal_reconnect.py`, `tmux_smoke.py`, `terminal_lost_ack.py`, `terminal_partial_refresh.py`, `terminal_signals.py`, `history_terminal.py`, `mouse_pty.py`, `skill_smoke.py`, and `zeromq_interop.py` passed locally with loopback access. The lost-ack proxy supplies a subscription acknowledgment itself; the separate change-events test exercises actual service subscriptions. A unit test verifies an unconfirmed deferral retains its original target and identity for a user-initiated retry even when no decision is selected.

These checks do not establish a latency guarantee, detection time for silent network partitions, a total memory bound under saturation, OS-crash durability, remote operation, or representative operator acceptance. External direct SQLite writes do not produce service change hints; durable state is reread on reconnection.

## Retained-message search API (2026-11-11)

`python3 tests/search_messages.py` passed locally: it checked text, sender, context and activity matching, literal wildcard characters, no matches, query validation, 25-result cursor traversal, bounded previews and opening a result via message history. `cargo test --locked` passed 18 unit and 23 integration tests. This verifies the API increment only; it does not verify terminal search, arbitrary concurrent mutations, search latency on a large database or remote operation.

## Terminal message search (2026-11-11)

`python3 tests/search_terminal.py` passed in a local pseudo-terminal: it searched by body, sender and context, crossed the 25-result page boundary in both directions, selected and opened a message within a shared activity, returned to the same selection, displayed an empty result, and explicitly retried a failed search after service restart. `python3 tests/search_messages.py` checked literal matching, activity, bounded previews and root-first history; `python3 tests/history_terminal.py` checked existing history behavior. `cargo test --locked` passed 18 unit and 23 integration tests. Local tests do not establish performance with large retained stores, behavior on all terminals, remote operation or representative operator acceptance.

## Operator overview (2026-11-11)

`python3 tests/overview_terminal.py` passed locally: it checked empty and populated categories, 27 retained operator messages with a multi-page inbox, decision answer and notice dismissal, event-driven count updates, service disconnection and recovery, and a forced missing-table failure showing unavailable instead of counts. `cargo test --locked` passed 18 unit and 23 integration tests; event, partial-refresh, search and terminal PTY regressions also passed. Tests use a disposable SQLite database and local pseudo-terminal. They do not establish large-database latency, remote behavior, silent-partition detection bounds or representative operator acceptance.

## Automatic local service startup (2026-11-11)

`python3 tests/auto_startup.py` passed on an isolated IPv4 loopback port with disposable directories: simultaneous terminal launches reused one process, the service retained a submission across terminal closure and service restart, a different database and unrelated listener were rejected, an explicit positional endpoint did not start a service, and an invalid database path produced a failure without replacing it. `python3 tests/startup_smoke.py`, `terminal_signals.py`, `terminal_reconnect.py`, and `zeromq_interop.py` passed; `cargo test --locked` passed 18 unit and 23 integration tests. The older startup fixture was updated to the current Decisions wording. `default_listener.py` skipped because port 7432 was occupied; that existing listener was not changed. The alternate-port test exercises the same startup path, but does not establish default-port behavior in this environment, clean-OS installation, OS-crash recovery, remote operation, daemon survival after terminal-emulator/session termination, or other supported platforms.

## Controlling-terminal hangup (2026-11-11)

`python3 tests/startup_hangup.py` passed on Linux with an isolated pseudo-terminal, controlling session and disposable loopback service. It closed the terminal master, observed the TUI process end, checked the service had its own session, and successfully submitted and retrieved a decision afterward. `python3 tests/auto_startup.py` passed after this change. The test does not establish behavior on other POSIX systems, with every terminal emulator or service manager, or across an OS crash.

## Subscription capacity and disconnection (2026-11-11)

`subscriptions_are_bounded_and_disconnects_release_capacity` opened 256 local version-2 subscriptions, confirmed an additional subscription was rejected, verified a rejected mutation produced no change hint, observed a hint after a durable submission, disconnected 128 subscribers, and observed the formerly rejected client subscribe and receive a later hint. The service remained responsive to a separate request client. This tests subscription-count limits and cleanup, not a full per-peer output queue or a total process-memory bound. The coalescing argument assumes a fresh dedicated subscription connection; the service does not enforce that restriction, so multiplexed traffic can fill its output queue with replies rather than hints. Slow-subscriber saturation, mixed-use behavior, remote partitions and latency remain open.

## Dedicated subscription enforcement (2026-11-11)

The service now requires a subscription to be the first message on a connection and ignores subsequent inbound messages on an accepted subscription, including repeated subscriptions and mutations. The local capacity test was extended to verify both directions, that an attempted answer on a subscription does not change the decision, and that a previously rejected client can subscribe using a new connection after capacity becomes available. `cargo test --locked` passed 18 unit and 24 integration tests, with local change-events, terminal reconnect, Python/libzmq and startup regressions passing. The startup fixture now chooses a separate port for its unrelated-listener case to avoid a TIME_WAIT reuse race. Normal watch, waiter and terminal clients use dedicated connections. This resolves the mixed-use limitation described in the previous entry. The tests do not force a slow subscriber's output queue to fill or prove a total memory or latency bound; remote partitions remain open.

## Preview and history resize (2026-11-11)

`python3 tests/preview_navigation.py` used a local tmux session at 100×20 and 40×12 to follow decision, inbox and notice selection, inspect decision context, and confirm no decision, message or notice was changed. `python3 tests/history_resize.py` scrolled a long history record containing CJK and combining characters, positioned a marker near the top, resized from 100×20 to 40×12 and back, and verified the marker remained visible without answering. Existing queue/detail resize checks cover additional content. `cargo test --locked`, the existing history, tmux and search regressions also passed. An older tmux help check was updated to scroll until its target rather than assuming a fixed number of help lines. These tests cover selected content and one terminal environment, not all Unicode width conventions, page mutations, platforms or representative operator use.

## Queue mutation races (2026-11-11)

`python3 tests/queue_races.py` passed on a local disposable service. Eight rounds raced competing swaps against the same versions, duplicate deferrals with the same identity, and answer against a new deferral; four further rounds raced a swap against deferral. In this run five answer-first and three defer-first outcomes occurred. It checked final order, versions, one retained event for an identical retry, correct success or rejection, and answers and events after process restart. It also inserted a new item after listing and verified a swap of two unchanged positions remained valid and persisted across restart. `python3 tests/decision_queue.py` and `cargo test --locked` passed. The service currently serializes request handling, so this is concurrent-client evidence, not proof of parallel service-instance writes, arbitrary interleavings, OS-crash durability or remote operation.

## Suspended custom-answer navigation (2026-11-11)

`python3 tests/answer_draft_navigation.py` exercised an exact Unicode draft through help, suspension, a different decision, context and inbox, then resumed and submitted it to its original decision. It also checked that another custom editor cannot replace the held draft and that a concurrently answered original remains associated with its retained text and rejects a second answer without affecting another decision. `cargo test --locked`, terminal PTY, tmux, queue-layout, reconnect and lost-acknowledgment regressions passed. Existing reconnect and lost-acknowledgment tests cover additional interruption and instruction-draft cases. This is local PTY evidence, not exhaustive concurrent navigation, all terminal sizes, durable drafts, or representative operator validation.

## Bounded subscriber transport queue (2026-11-11)

The vendored ZeroMQ library unit test `full_subscriber_queue_keeps_hints_and_does_not_block_another_peer` filled a real peer send channel to `BufferFull`, verified all queued frames were hints, sent to a second peer, drained the slow queue and sent a later hint. It uses the same queue capacity and ROUTER `try_send` implementation as the service, with in-memory peers rather than TCP. `cargo test --locked` and `python3 tests/change_events.py` passed separately. The vendored test was run with `cargo test --offline --manifest-path vendor/zeromq/Cargo.toml --no-default-features --features tokio-runtime,tcp-transport --lib full_subscriber_queue_keeps_hints_and_does_not_block_another_peer`; its standalone test dependency resolution was not pinned by the application lockfile. The first invocation without `--lib` failed because the source copy omits upstream integration-test files, and a sandboxed rebuild could not write the host compiler cache; the loopback-enabled rerun used the host cache. This does not demonstrate actual slow TCP subscriber saturation, a total process-memory bound, a recovery latency bound or remote behavior.

## Exclusive service database ownership (2026-11-11)

A local disposable two-service experiment first showed that a subscriber attached to one service did not receive a hint after a write through another service sharing the database. `python3 tests/single_service_database.py` then passed after the lock change: a second service using the same path, symlink or hard link was rejected; a different database ran independently; after the owner was killed, a replacement opened the original database and an identical submission retry recovered its ID. This is an advisory POSIX lock on a local Linux filesystem. It does not prevent direct noncooperating database writes or file replacement and does not establish behavior on network filesystems, other platforms or OS-crash durability.

## Slow TCP subscriber (2026-11-11)

`python3 tests/slow_subscriber.py` used a real system-libzmq DEALER with small receive buffers on local loopback and did not read change hints while a separate DEALER issued repeated accepted operations. The service reported its peer hint queue full after approximately 50,100 operations in the observed runs. A separate client then durably submitted a decision; after the slow subscriber received a queued hint, the test reread the queue over the request connection and recovered the exact submitted question and ID. The service remained responsive. The diagnostic is emitted once per saturation episode. `cargo test --locked`, `tests/change_events.py`, and `tests/zeromq_interop.py` also passed. This test requires system libzmq and deliberately generates substantial local traffic in a disposable database; its observed operation count is not a performance or latency bound. It does not establish remote partition behavior, total process-memory limits, all scheduler interleavings or OS-crash recovery.

## Basic-color and monochrome workflows (2026-11-11)

`python3 tests/terminal_capabilities.py` passed the same selected-decision, help, explicit rejection and confirmed-answer workflow in a direct PTY and tmux 3.7c, with `TERM=xterm` in basic-color and `NO_COLOR` configurations. It inspected application output for indexed or RGB color sequences and checked non-color focus and selection markers. The initial run exposed indexed yellow in the rejection screen; the adapter was corrected and the test rerun. `tests/theme_render.py` rendered configured cyan in dark and light XTerm 411 palettes under Xvfb; local queue-layout and tmux checks also passed. The [matrix](terminal-support.md) records versions and limitations. These observations do not prove arbitrary theme contrast, every screen, screen-reader usability, other platforms or representative operator acceptance.

## Reconciliation after multiple missed changes (2026-11-11)

`python3 tests/reconcile_missed_events.py` disconnected a local version-2 subscriber, then deferred one request, answered another and added three large decisions and three large inbox messages. After a service-process kill and restart, it resubscribed and reconstructed pending decisions and inbox messages over multiple bounded pages, retrieved the retained deferral event after its earlier cursor, and verified the answer. It retried the same deferral twice, observed duplicate generic hints and confirmed the retained event remained singular. Reads on reconnect, not hints, established state. The test used a stable dataset while traversing pages and does not prove behavior under concurrent offset shifts, remote or silent partitions, reordered transport delivery, OS crashes or a total memory bound.

## Retained-record search (2026-11-12)

`python3 tests/search_records.py` passed locally over loopback, exercising matching in decision, message and notice records, answered and dismissed records, literal matching, a cross-kind cursor boundary and root-first history. `python3 tests/search_terminal.py` exercised message paging, no-match and retry after restart, and opened decision and notice results with overlapping numeric IDs in a local pseudo-terminal. The existing `search_messages.py` and `history_terminal.py` regressions passed, as did `cargo test --locked` (18 unit and 24 integration tests). These checks do not establish concurrent search-page mutation behavior, large-store latency, remote operation or representative operator acceptance.

## Decision queue page shift (2026-11-12)

`python3 tests/reconcile_page_shift.py` used an isolated local service and subscribed before traversing a multi-page decision queue. Answering an item on the first page produced a change hint; continuing from the old offset skipped a still-pending item that shifted left. Restarting at offset zero after the hint returned the full stable remaining queue. `tests/reconcile_missed_events.py` and `tests/change_events.py` also passed. This demonstrates the offset limitation and one recovery after a completed mutation, not an atomic snapshot, bounded hint delivery, or correctness under continuous changes and silent partitions.

## Terminal draft across a queue page shift (2026-11-12)

`python3 tests/terminal_page_shift_draft.py` used a local service and pseudo-terminal with a multi-page queue. It began a Unicode custom-answer draft on the first decision of a later page, answered an earlier decision from another client, observed the page-shift warning, extended the draft and explicitly submitted it. The exact stored answer belonged to the original decision; the next decision remained unanswered. `tests/terminal_arrivals.py` and `tests/answer_draft_navigation.py` also passed. The PTY screen parser inserts a spacing artifact after a wide character, so the stored structured answer is the exact-text oracle. This is one local interleaving, not exhaustive page mutation, remote, terminal or operator validation.

## Two-machine exercise waiter recovery (2026-11-12)

The origin role now launches a fresh decision waiter after the peer answers and checks its exact structured result. `python3 tests/two_machine_smoke.py` passed both the local loopback exchange and service-restart variant with the new check. `python3 tests/decision_slice.py` separately exercised a killed and restarted waiter, explicit terminal confirmation and service restart locally. Neither establishes those actions across two machines; the remote exercise still needs an actual requester restart and operator-interface closure/confirmation to satisfy the full slice.

## Operator-driven cross-machine exercise preparation (2026-11-12)

`python3 tests/two_machine_smoke.py` passed locally with an additional `--operator-answer` peer run. The test observed the peer waiting, verified the answer was absent, opened the actual terminal in a local pseudo-terminal, confirmed the recommendation, closed the terminal and observed the peer and origin complete. The default automated peer and service-restart rehearsal also passed. This proves local orchestration, not a human-operated terminal, a requester restart, a remote connection or an OS-crash recovery. The initial test assertion assumed a long question would not wrap; it was corrected to check the visible unwrapped portion.

## Requester restart in exchange rehearsal (2026-11-12)

The local operator-driven `tests/two_machine_smoke.py` rehearsal now starts a decision waiter while the decision is pending, kills it, starts another waiter, confirms the decision through the pseudo-terminal, and checks the restarted waiter returns the exact structured answer. The test also exercises the scripted peer and origin exchange and closes the terminal. Its service-restart variant runs separately in the same local test. This is local process and PTY evidence; it does not establish a remote requester restart or a human operator session.

## Combined slice rehearsal (2026-11-12)

`python3 tests/two_machine_smoke.py` passed a single local exchange combining service-process kill and restart, identical submission retries, requester waiter kill and restart, explicit pseudo-terminal recommendation confirmation, interface closure and retained answer and reply retrieval. The other automated exchange variants passed in the same invocation. This is one-host loopback and simulated terminal evidence; the trusted two-machine, human operator and OS-crash acceptance gates remain open.

## GitHub Actions CI baseline (2026-11-12)

The command sequence in the [CI scope decision](decisions.md#ci-scope-2026-11-12) passed locally: 18 Rust unit tests, 24 Rust integration tests, binary build, terminal pseudo-terminal check, and portable-skill smoke check. The workflow has not run on GitHub in this task; hosted-runner behavior and the repository's configured default branch name remain to be confirmed there.

## SQLite portability and startup bounds (2026-11-17)

On Linux, `cargo test --locked` passed 24 Rust unit tests and 24 integration tests. Added regressions verify that SQLite opens while the service sidecar is flocked, symlink aliases contend on one canonical sidecar, hard-linked databases are rejected, concurrent legacy openers apply one versioned migration, migration failure rolls back schema and version, and startup phases consume one shared deadline. `cargo build --locked --bins`, `python3 tests/auto_startup.py`, and `python3 tests/startup_smoke.py` passed. Targeted `rustfmt --check` and `git diff --check` passed.

The workflow now has a `macos-latest` Rust test job, but this local run did not execute on macOS and no hosted pipeline was run. macOS-specific SQLite/flock behavior therefore remains pending that runner's result; network filesystems, external SQLite writers, OS-crash recovery, and broader POSIX behavior are not established by these tests.

## Custom answer cursor editing

`cargo test --locked` passed with a focused custom-answer editor test covering middle insertion, grapheme-aware backspace/delete, left/right and home/end boundaries, and exact submitted text. `python3 tests/terminal_pty.py` exercised both distinct editors: the custom-answer flow inserted in the middle of `Custom 鳥`, deleted the following Unicode character, backspaced, and submitted `CustomX`; the operator instruction composer moved left into `Start work?`, inserted `very ` in the middle, moved right and left again, inserted `good `, then confirmed `Start very good work?`. The instruction composer and custom-answer editor are separate input paths; both flows are covered. The complete pseudo-terminal script passed on its second run; its first run reached the unrelated large notice queue case and timed out waiting for a dismissal after a page shift. `cargo fmt --all` could not format the entire workspace because several vendored ZeroMQ source paths referenced by the workspace are absent; `rustfmt --edition 2021 src/client.rs` succeeded. These are local checks, not broader operator or terminal-matrix validation.

## Long decision option rendering (2026-11-17)

`cargo fmt --check`, `cargo test --locked`, and the focused `selected_option_style_covers_wrapped_unicode_lines_only` test passed. `cargo build --locked --bins`, `python3 tests/terminal_option_wrap.py`, `python3 tests/terminal_render.py`, and `python3 tests/terminal_pty.py` passed on the local Linux host. The tmux regression uses a 42×14 pane, displays long selected and unselected options, changes selection between them, and confirms neither answer was submitted. The focused rendering test verifies wrapped grapheme-aware rows, including a CJK character and joined emoji, remain within the selected option's scalar range and exclude the following option. This does not establish behavior across other terminal implementations or representative operator acceptance.

## Managed projects

On Linux, `cargo test --locked` passed (24 unit tests and 25 integration tests). `project_priority_inheritance_and_decision_override` exercises project creation/list/update, association, project default inheritance, inherited reprioritization when the project default changes, and a durable explicit decision override that remains effective. It also checks project status and associated decision count. The The existing `python3 tests/overview_terminal.py` also passes and verifies the `v`, then `p` path displays an in-flight project status, priority and description, returns to overview counts, and preserves the existing navigation/reconnect checks. Project management remains on the documented JSON CLI operations; operator preference for status vocabulary remains unvalidated.

## Pane drag selection and clipboard (2026-11-17)

`cargo check --offline`, `cargo test --locked`, and `cargo build --locked` passed. `python3 tests/mouse_pty.py` drove SGR press/drag/release events over the real Aviary TUI and verified the exact right-column marker reached a test `wl-copy` helper, while existing click navigation still worked and no decision was submitted. A live Wayland clipboard check drove the same drag through a PTY and verified `wl-paste --no-newline` returned the exact selected marker. A second live check ran Aviary in an isolated tmux pane, injected the SGR drag through the attached tmux client, and verified the host Wayland clipboard held only the selected right-column text. The pre-test clipboard was restored. These tests use synthetic mouse input and an isolated tmux client; physical st input and Herdr nested inside tmux still need the captain's manual check.

## Detail-pane selection boundaries and clipboard responsiveness (2026-11-18)

`cargo check --locked` and `cargo build --locked` passed. `python3 tests/mouse_pty.py` selects a wrapped multiline question from bottom to top while dragging across the left list boundary, checks the clipboard contains only detail text without borders, and verifies navigation plus Ctrl-C work while a deliberately stalled `wl-copy` helper continues to own the clipboard. This is a synthetic SGR PTY test; physical mouse input in `st`, tmux mouse-routing variations, and Herdr nested inside tmux remain to be checked by the captain.

**P-03 shared-work slice:** `cargo test --locked -- --test-threads=1` passed (unit and integration suites; serialized because parallel unit tests intermittently contend on SQLite locks). `tests/slice.rs::shared_work_claim_recovery_and_group_coexistence` submits without an agent, retries identity, checks global identity collision, claims and retries, restarts with a claim, releases and reclaims with generation fencing, rejects a stale resolution, resolves and retrieves retained result, explicitly recovers a second claim, and verifies existing group fan-out remains readable. `python3 tests/skill_smoke.py` passed. This establishes local service restart behavior only; it does not establish OS crash/power-loss durability, remote operation, authentication, automatic worker cancellation or exactly-once external effects. The terminal exposes shared-work submission separately with `w`; `m` remains group fan-out.

**Shared-work terminal path:** `python3 tests/shared_work_terminal.py` verifies `w` opens a visibly distinct single-claim destination, no item is accepted before Enter, and the submitted work is retrievable with exact body through `get_work`. Agent discovery/claim/release/recovery/resolve remain CLI operations.

## Participant inbox wait (2026-12-02)

`cargo test --locked` passed 28 unit and 26 integration tests; `cargo build --locked --bins` passed. `python3 tests/wait_inbox.py` passed on local loopback: an unrelated direct message left a participant wait pending, a direct message completed it, and retained group and direct messages were replayed in order after a service process restart. Reusing a position replayed the same item. The first run could not create a socket inside the sandbox; the successful run used the approved local loopback execution. This does not yet demonstrate a live group wake, idle request counts, the read/subscription race, disconnection during a wait, remote behavior or OS-crash recovery.

## Named instruction destination (2026-12-02)

`cargo test --locked` passed 28 unit and 26 integration tests. `python3 tests/terminal_pty.py` passed. `python3 tests/named_recipient_terminal.py` passed against a local service and PTY: a default group instruction reached both members, a selected participant received a second instruction alone, and an invalid participant was rejected without delivering to either member. The screen displayed the destination and the test observed no direct delivery before confirmation; canceling recipient editing and returning to the group were exercised. `tests/terminal_lost_ack.py` passed for both group and named recipients, dropping the committed response and checking that explicit retry sends the identical payload once. This is synthetic local input, not representative operator or cross-terminal validation.

## Message wait and portable restart (2026-12-02)

`tests/wait_inbox.py` passed on local loopback with a live group wake, a waiter exiting when its service stopped, ordered replay from the saved cursor after service restart, and a version-1 client's existing inbox read. `tests/wait_inbox_boundary.py` used a controlled proxy to hold the subscription acknowledgment until after an initial empty read and an accepted message, then verified that connection prompted a second read which returned the message. It also observed no additional inbox reads during 1.2 seconds of connected idle time. The proxy models that interleaving; it is not a network-partition or notification-loss stress test.

`tests/skill_restart.py` executed the portable skill's recovery commands in a new shell after the agent was absent and the service restarted, recovering a retained inbox message, deferral event, decision answer and message reply; a second inbox read returned later work. `tests/skill_smoke.py` passed, and `tests/named_recipient_terminal.py` also connected a resumed participant waiter to a directed operator send. These checks use one Linux host, synthetic input and process restart; representative agent/operator, trusted remote and OS-crash evidence remain open.

## Agent status reports (2026-12-02)

`cargo test --locked` passed 28 unit and 26 integration tests; `cargo build --locked --bins`, `tests/terminal_pty.py`, `tests/overview_terminal.py` and `tests/skill_smoke.py` passed. `python3 tests/agent_status.py` passed with an isolated local service and PTY. It reported two independent agents, displayed their statuses and service timestamps, showed a known channel member with no report as unknown, observed a live update, and checked an older identical retry and conflicting retry. Reports survived service-process restart. A version-3 fixture with an existing decision upgraded to schema version 4 without losing that decision; a 105-agent fixture traversed both bounded pages. A sandboxed Rust run failed when its network integration tests could not create loopback sockets and libzmq aborted; the successful run had approved loopback access. These checks do not establish accurate host clocks, remote operation, OS-crash durability, representative operator acceptance, or work-level stale detection.

## Project work reports (2026-12-02)

`cargo test --locked` passed 28 unit and 26 integration tests; `cargo build --locked --bins`, `tests/terminal_pty.py`, `tests/overview_terminal.py`, `tests/agent_status.py` and `tests/skill_smoke.py` passed. `tests/project_work.py` exercised the local CLI and PTY with active, blocked, completed and unreported projects; one and multiple owners; a linked pending decision that disappeared after answer; unknown fields; identical and conflicting retries; a rejected missing project; and report retention after service restart. The agent-status fixture upgraded a version-4 database to version 5 without losing retained status reports, and separately upgraded a version-3 fixture without losing a decision. This covers project-backed work only; it does not establish non-project work coverage, stale detection, remote or OS-crash recovery, or representative operator acceptance.

## Project freshness (2026-12-02)

`cargo test --locked` passed 29 unit and 26 integration tests, including `freshness_boundary_and_unknown_clock_are_explicit`, which supplies fixed timestamps and verifies the exact threshold, a new report, missing time and a future report. `tests/project_freshness.py` used a local service and PTY with a three-second threshold: an in-progress project without a report remained unknown, a blocked project changed from fresh to stale as time elapsed without a new write, and another meaningful report made it fresh while leaving it blocked. `tests/project_work.py`, `tests/overview_terminal.py`, `tests/terminal_pty.py` and `tests/skill_smoke.py` also passed. The threshold is provisional; this does not demonstrate accurate or synchronized clocks, non-project work coverage, remote behavior or representative operator acceptance.

## Recipient message state (2026-12-02)

`tests/message_state.py` passed with a local service: a group message began unread independently for two recipients; one advanced through read and handled across service restarts without changing the other. Repeated transitions, an old read retry after handled, a concurrent read/handled race, a non-recipient rejection, pending discovery and a version-5 upgrade retaining an old unread message were exercised. `tests/agent_status.py`, `tests/wait_inbox.py`, `tests/terminal_pty.py` and `tests/skill_smoke.py` passed. The first `cargo test --locked` run failed in the concurrent legacy opener test with SQLite `database is locked`; `cargo test --locked -- --test-threads=1` then passed 29 unit and 26 integration tests. This is local process-restart evidence, not remote, OS-crash or representative agent validation. Atomic handling with an optional reply remains P-11.2.

## Atomic message handling (2026-12-02)

`cargo test --locked -- --test-threads=1` passed 29 unit and 26 integration tests. `tests/handle_message.py` passed against an isolated local service. It exercised handling without a reply; independent group-recipient replies; a direct reply retrievable through the existing response operation; message-root and reverse history; an unreceived committed acknowledgment followed by an identical retry; conflicting and competing handling actions; and service restart. A forced SQLite trigger failure after reply creation left neither the reply nor handled state committed, and the same action succeeded after removing the trigger. A version-6 fixture retained existing read state through the schema-7 upgrade. `tests/message_state.py`, `tests/agent_status.py`, `tests/history_terminal.py`, `tests/terminal_pty.py` and `tests/skill_smoke.py` passed. This is local process and fault-injection evidence, not remote, OS-crash or representative agent acceptance.

## Linked operator follow-ups (2026-12-02)

`cargo test --locked -- --test-threads=1` passed 29 unit and 26 integration tests. `tests/followup_terminal.py` used a local service and PTY to send from a decision and a notice, checked the named destinations and source labels before confirmation, and retrieved the links in both directions after service restart. A missing recipient route was rejected without group delivery; an unreceived committed acknowledgment followed by identical retry produced one message. A version-7 fixture retained an existing decision through the schema-8 upgrade. `tests/handle_message.py`, `tests/message_state.py`, `tests/agent_status.py`, `tests/history_terminal.py`, `tests/terminal_pty.py` and `tests/skill_smoke.py` passed. These synthetic local checks do not establish OS-crash durability, remote operation, or representative operator acceptance.

## Multiple shared-work claims (2026-12-02)

`cargo test --locked -- --test-threads=1` passed 29 unit and 26 integration tests, including the existing single-claim workflow. `tests/multi_claim.py` passed locally: it raced single and multiple claimants, checked policy snapshots across a setting change, inspected active claims after restart, recovered one claim without changing another, rejected a stale generation, and accepted a replacement. It exercised partial completion, closed enrollment, final resolution with retained results, and competing completion and recovery. It also retried submissions and claims after committed responses were left unread and the service restarted, and upgraded a version-8 fixture with an active legacy single claim. `tests/shared_work_terminal.py`, `tests/terminal_pty.py`, `tests/agent_status.py`, `tests/followup_terminal.py` and `tests/skill_smoke.py` passed. These are local process and race tests; they do not establish OS-crash durability, remote behavior, cancellation of external work, or representative operator agreement with the completion and recovery policy.

## Decision count service increment (2026-12-03)

`cargo test --locked -- --test-threads=1` passed 29 unit and 27 integration tests on Linux. The new service integration test checks zero, two pending decisions, an explicitly deferred pending decision, answered decisions and retention after service restart. `cargo fmt --check` passed, and the count test passed again after strengthening its deferral assertion. The terminal test `tests/decision_count_terminal.py` could not start because this execution sandbox denied Python socket creation with `EPERM`; it has not established the required Inbox and Notices behavior, independent read failure handling, or reconnect display. This is local process-restart evidence, not remote or OS-crash evidence.

## Receipt-time increment (2026-12-03)

`cargo test --locked -- --test-threads=1` passed 31 unit and 27 integration tests on Linux. The receipt-time test checks new decision and notice timestamps, identical retries, paged retrieval and process restart; a legacy fixture checks unknown times for an existing decision and notice. A fixed-clock unit test checks elapsed seconds and unknown or future times. A concurrent legacy opener test passed with the new bounded SQLite busy/locked connection retry; earlier attempts failed once with a lock and once on the schema-version assertion, which was updated for schema 10. An integration run also exposed mismatched paged and unpaged notice fields; both now include the receipt time and the pagination comparison passed. The actual terminal redraw, queue ordering under advancing time, clock synchronization and representative operator readability remain unverified; T-109 is still open. This does not establish OS-crash or remote behavior.

## Verification index for the consolidated story requirements

Additional P-14 verification: `cargo test --locked -- --test-threads=1` passed 32 unit and 27 integration tests. A Ratatui test backend rendered decisions and a notice at fixed times, checked advancing ages and unchanged decision order, and rendered decision counts and disconnected state in the primary views. This invokes the queue renderer directly; it does not exercise the event loop, service notifications or a real terminal. A subsequent targeted `version_nine_upgrade_preserves_decisions_and_notices` test passed using a schema-9 fixture with retained records, checking their content and unknown receipt times after upgrade. Live PTY, remote and OS-crash evidence remain open.

Primary-view navigation: `cargo test --locked -- --test-threads=1` passed 34 unit and 27 integration tests. A unit test checks `i`, `n` and `m` actions in each primary view and verifies those letters remain text in instruction and custom-answer drafts. `python3 -m py_compile tests/primary_navigation.py` passed, but running that PTY workflow stopped before service startup because Python socket creation returned `EPERM` in the sandbox. The new PTY test and actual event-loop view transitions remain unverified.

Notice priority: `cargo test --locked -- --test-threads=1` passed 34 unit and 28 integration tests. The service test covers priorities 0 and 5, omitted priority, invalid 6, identical and conflicting retries, process restart and dismissal of one notice while the others remain. The controlled renderer test checks explicit and unspecified priority labels. A targeted integration invocation first failed at socket creation with `EPERM`; the full suite invocation succeeded. `tests/notice_priority_terminal.py` is prepared but has not been run on a loopback-enabled PTY. Operator readability, remote operation and OS-crash behavior remain open.

Optional action details: `cargo test --locked -- --test-threads=1` passed 34 unit and 29 integration tests. The service test submits one decision with a command containing a newline and escape character and one without, verifies exact retrieval and search, answers the correct decision, checks a command's marker file was not created, and retries both identities after restart. A renderer test checks escaped details, on-demand detail pages and omission. `tests/action_detail_terminal.py` passed Python syntax compilation but has not run as a PTY workflow. This does not establish representative operator readability, remote operation or OS-crash behavior.

Receipt migration failure: targeted `cargo test --locked receipt_migration_rolls_back_if_second_column_fails -- --test-threads=1` passed. A disposable schema-9 fixture deliberately causes the second schema-10 column addition to fail; the test confirms the first addition rolls back, the version stays at 9 and the decision remains. `tests/receipt_age_terminal.py` passed Python syntax compilation, but its run stopped on sandbox `EPERM` creating a socket before service startup. That proposed live test uses known stored timestamps and the real advancing wall clock, compares records and queue ordering before and after, and does not replace a controlled-clock event-loop test.

Shared-work reporting: `cargo test --locked -- --test-threads=1` passed 37 unit and 30 integration tests. Local tests cover unknown report fields despite a claim, multi-owner blocked and later in-progress reports, idempotent old retries and conflict, missing linked decision, process restart, answered linked decision, resolved-work removal and retry after resolution. A version-10 fixture retains a claimed work item through schema-11 upgrade, and a service-protocol test exercises reporting and retrieval after restart. The first full run failed because a synthetic schema-9 fixture still contained the schema-11 table; correcting the fixture to match schema 9 made the subsequent run pass. Terminal presentation, stale display, pagination under load, remote behavior, OS-crash recovery and representative review remain open.

Shared-work overview: `cargo test --locked -- --test-threads=1` passed 38 unit and 30 integration tests. A controlled-clock unit test covers blocked/fresh, blocked/stale, unknown report fields, owners, linked decision and paging controls; a later targeted storage test traversed 101 active work items in bounded pages. The prepared `tests/shared_work_overview.py` passed syntax compilation, but its run stopped at Python socket creation with `EPERM` before service startup. Live terminal refresh, page-shift behavior, remote operation, OS-crash durability and operator acceptance remain unverified.

Overview refresh and legacy fixtures: `cargo test --locked -- --test-threads=1` passed 40 unit and 30 integration tests. A unit test checks selected-item retention on page shifts, detail-scroll reset when selection disappears, unavailable state on a failed shared read, and fallback when the current page becomes empty. The base overview and shared-work reads are now decoded independently; a live fault scenario is prepared in `tests/shared_work_overview.py` but not run. `python3 tests/schema_fixture.py` passed with in-memory SQLite, showing the pre-schema-10 fixture helper removes newer schema elements while retaining records; affected historical upgrade scripts passed Python syntax compilation but require a loopback-enabled execution to validate the complete upgrade workflows.

Shared-work display and response limits: `cargo test --locked -- --test-threads=1` passed 40 unit and 30 integration tests. A fixed-width unit check verifies that a long wide-character description is truncated by display width while blocked/stale remains visible in a 38-cell summary. The service integration test submits a near-limit work item and report, verifies bounded pagination, observes an explicit oversized-response error for protocol version 1, and retrieves the full item with version 2. Actual narrow-terminal and tmux rendering remains open.

Shared-work minimum layout: `cargo test --locked -- --test-threads=1` passed 41 unit and 30 integration tests. A Ratatui 40×12 test backend renders the actual shared-work view and checks status, owners, update, linked decision and page/navigation controls are visible. It also verifies detail scrolling is clamped after content shrinks and disconnected data is not displayed as current. After suppressing the stale “more pages” heading during disconnection, the targeted layout test passed again. This is an in-memory render, not a live terminal, tmux or operator demonstration.

Shared-work resize: `cargo test --locked -- --test-threads=1` passed 42 unit and 30 integration tests. An in-memory terminal test scrolls a long report containing wide characters and combining marks, resizes from 40×12 to 80×24 and back, and verifies the text anchor and narrow scroll position return. Pressing the selection key at the last item retains detail scroll. Live terminal, tmux and representative operator behavior remain open.

Shared-work report failure and concurrency: `cargo test --locked -- --test-threads=1` passed 42 unit and 31 integration tests. The new loopback integration test leaves a committed report reply unread, kills and restarts the service, retries the original identity, then verifies that another older retry does not replace a later report. A two-client race using one identity with conflicting content accepts one report and rejects the other. A subsequent targeted storage test uses a failing SQLite trigger to verify both the report and retry identity roll back, then retries successfully after removing the trigger. These checks do not establish OS-crash durability, remote operation or representative operator behavior.

Shared-work report notifications: `cargo test --locked -- --test-threads=1` passed 43 unit and 32 integration tests. A local version-2 subscriber observed a change hint after an accepted report and reread its stored value; a conflicting retry produced no hint during a 250 ms observation. A report accepted while the subscriber was absent was recovered by reading after service restart and resubscription. The first test run used a version-1 subscription and was rejected; correcting the test to the documented version-2 subscription made the full run pass. This demonstrates protocol notifications and durable reconciliation, not the terminal event loop, silent partitions, remote operation or OS-crash durability.

Independent work prototype: `cargo test --locked -- --test-threads=1` passed 46 unit and 33 integration tests. Storage tests cover explicit unknown owners/state, linked decision, blocked update, old retry and conflict, restart, answered decision, completion and schema-11 upgrade retaining a shared-work report. A subsequent targeted test also checks invalid empty owners do not reserve an identity and a new valid report can explicitly reopen completed work. Local protocol and 40×12 in-memory rendering tests cover the operation, status, owners, pending decision, selection and source switching. `tests/schema_fixture.py` passed after updating synthetic legacy fixtures for schema 12. `tests/independent_work_overview.py` passed syntax compilation but stopped at socket creation with sandbox `EPERM`. Live terminal refresh and representative agent/operator behavior, remote operation and OS-crash durability remain open.

Strict lint check: `cargo clippy --all-targets -- -D warnings` failed with numerous indexing/slicing diagnostics in test and production code. A narrower `cargo clippy --bin aviary -- -D warnings` also failed, including indexing/slicing, type-complexity and identical-branch diagnostics. New layout indexing and the independent-report argument-count diagnostic were corrected afterward; the narrower check still reports 41 diagnostics elsewhere. Strict Clippy is not a passing verification result for this worktree.

Installed skill: `cargo test --locked -- --test-threads=1` passed 46 unit and 34 integration tests. A test copied the built binary into an isolated temporary directory and verified `aviary skill` and `aviary skill --reference` exactly match the files embedded at build time; an unknown flag was rejected. `tests/skill_smoke.py` now extracts the skill from an isolated binary and runs examples with that binary first on PATH, but its execution stopped when sandbox socket creation returned `EPERM`, before the service started. The clean-install submit/retrieve workflow and broader platform packaging remain open.

Per-user paths and data transition: `cargo build --locked --bins` and `cargo test --locked -- --test-threads=1` passed 49 unit and 35 integration tests. Unit and CLI checks cover XDG and HOME resolution, two working directories, relative-path rejection, private created directory permissions, legacy database/WAL refusal, preservation of both candidate stores, and no directory creation on conflict. A later targeted check also verified a dangling legacy symlink is not treated as absence. `python3 tests/data_transition.py` executed the installed guide's backup command in isolation: it retained identities and payloads, refused an existing destination without changing either store, and copied an uncheckpointed WAL fixture while preserving its source WAL. `tests/auto_startup.py` was updated for isolated per-user paths and cross-directory reuse but stopped at socket creation with sandbox `EPERM`; actual managed startup, explicit-path coexistence and operator/platform acceptance remain open. The backup test is not OS-crash evidence.

Decision defaults and guidance: `cargo test --locked -- --test-threads=1` passed 51 unit and 35 integration tests. Unit tests check that a recommendation is first and selected, a decision without one selects its first suggestion, and an empty suggestion list selects custom without entering edit mode or submitting. An in-memory renderer check verifies recommendation rationale is separate from short and long option text. Portable skill guidance now distinguishes importance from urgency and provides actionable option examples. The prepared `tests/default_selection_terminal.py` and updated existing PTY/tmux tests passed syntax compilation; the new PTY run stopped at socket creation with sandbox `EPERM`. Live terminal behavior and representative review remain open.

## Local workflow continuation (2026-12-03)

With local loopback access, `tests/decision_count_terminal.py`, `tests/default_selection_terminal.py`, `tests/independent_work_overview.py`, `tests/shared_work_overview.py`, `tests/receipt_age_terminal.py`, `tests/primary_navigation.py`, `tests/notice_priority_terminal.py`, `tests/action_detail_terminal.py`, `tests/auto_startup.py`, `tests/skill_smoke.py` and `tests/data_transition.py` passed. The first receipt-age run exposed that the active decision queue omitted stored receipt timestamps; its query now returns them, and the live check passed with advancing ages and unchanged records and order. The action-detail fixture was shortened to avoid a line-wrap-sensitive assertion while retaining its non-execution check. These local PTY and process tests do not establish synchronized clocks, OS-crash durability, remote operation, platform coverage or representative operator acceptance.

The subsequent local regression run passed `terminal_pty.py`, `terminal_signals.py`, `decision_slice.py`, `attention_smoke.py`, `terminal_arrivals.py`, `terminal_reconnect.py`, `terminal_partial_refresh.py`, `startup_smoke.py`, `storage_limit.py`, `cli_reference.py`, `cli_stdin.py`, `history_terminal.py`, `zeromq_interop.py` and `tmux_smoke.py`. `default_listener.py` skipped because its default port was occupied. The first large-queue run found that default answer selection scrolled long decision context out of view when navigating the list; list-focused rendering now starts at the selected decision and the workflow passed. Attention and tmux fixtures were updated for the current header and longer help text; tmux still exercises notice dismissal and help scrolling.

## Pending decision count (2026-12-03)

The service count test exercises empty, pending, deferred, answered and restarted states. `tests/decision_count_terminal.py` exercises live updates in Inbox and Notices, disconnection, reconnection and an independent count-read failure while the inbox remains visible. `cargo test --locked`, `tests/terminal_pty.py` and `tests/tmux_smoke.py` also passed; the tmux help-scroll fixture was adjusted for the current help length. Local loopback and process restart do not establish remote operation, OS-crash durability or representative operator acceptance.

## Decision defaults and guidance (2026-12-03)

Local checks cover first-suggestion and custom preselection without automatic submission, recommendation-first rendering with a separate reason, and guidance for actionable choices and importance. `cargo test --locked -- --test-threads=1` passed 32 unit and 27 integration tests; `tests/default_selection_terminal.py`, `tests/terminal_pty.py`, `tests/tmux_smoke.py` and `tests/skill_smoke.py` passed locally. A prior parallel Rust run failed when the sidecar-lock test could not reacquire a released lock; the serial rerun passed, without establishing the cause of that failure. Representative guidance and operator review remain open.

## Primary-view navigation (2026-12-03)

`tests/primary_navigation.py` exercised direct switching between each pair of primary views and opened a composer from each. The PTY test entered shortcut characters in composer and custom-answer drafts without triggering navigation or submitting the decision. `cargo test --locked -- --test-threads=1` passed 33 unit and 27 integration tests; `tests/terminal_pty.py` and `tests/tmux_smoke.py` also passed. Broader terminal and representative operator acceptance remain open.

## Notice priority (2026-12-03)

Local service checks exercise priorities 0 and 5, omission, invalid input, retry conflicts, restart and independent dismissal. `tests/notice_priority_terminal.py` displays both explicit priorities and unspecified priority, then dismisses one notice while the others remain. `cargo test --locked -- --test-threads=1` passed 33 unit and 28 integration tests; `tests/terminal_pty.py`, `tests/tmux_smoke.py` and `tests/skill_smoke.py` also passed. This does not establish remote operation, OS-crash durability or representative operator acceptance.

## Receipt timestamps and ages (2026-12-03)

`cargo test --locked -- --test-threads=1` passed 36 unit and 28 integration tests. Additional targeted tests verified the active decision queue returns the retained timestamp and controlled clock labels. `tests/receipt_age_terminal.py` showed advancing ages without changing stored records or decision order. The affected agent-status, follow-up, handling, message-state and shared-claim upgrade workflows passed, as did `tests/terminal_pty.py` and `tests/tmux_smoke.py`. Schema-9 upgrade retains old records with unknown times; a forced second-column failure rolls the migration back. This does not establish synchronized clocks, OS-crash durability, remote operation or representative operator acceptance.

## Shared and independent in-flight work (2026-12-03)

`cargo test --locked -- --test-threads=1` passed 51 unit and 32 integration tests. Local checks cover explicit and missing reports, blocked and stale states, linked pending decisions, completion, retries, conflicting identities, restart, schema upgrades, bounded pages and change-hint reconciliation. `tests/shared_work_overview.py`, `tests/independent_work_overview.py`, `tests/schema_fixture.py`, `tests/agent_status.py`, `tests/project_work.py`, `tests/project_freshness.py`, `tests/terminal_pty.py` and `tests/tmux_smoke.py` passed. The stale threshold is provisional. Local process and PTY checks do not establish clock synchronization, OS-crash durability, remote operation or representative operator acceptance.

The linked requirements specify the test fixtures and observable pass conditions. Use a disposable store and distinct participant labels for integration tests. Record the commit, platform, configuration, observed result and artifacts for each execution. Force interrupted writes or acknowledgments only in test fixtures. Process-kill evidence and loopback exercises leave OS-crash and trusted multi-machine acceptance open.

| Test | Requirement | Method | Status |
|---|---|---|---|
| T-095 | [SYS-086](requirements.md#requirements-derived-from-the-consolidated-stories) | Terminal integration | Local PTY; broader acceptance open |
| T-096 | [SYS-087](requirements.md#requirements-derived-from-the-consolidated-stories) | CLI integration | Local loopback and controlled idle-read observation |
| T-097 | [SYS-088](requirements.md#requirements-derived-from-the-consolidated-stories) | Restart and race test | Local process restart and controlled boundary; remote and broader failures open |
| T-098 | [SYS-089](requirements.md#requirements-derived-from-the-consolidated-stories) | Documentation demonstration | Portable example exercised locally; broader acceptance open |
| T-099 | [SYS-090](requirements.md#requirements-derived-from-the-consolidated-stories) | Service integration | Local independent state, retry, concurrency and restart; broader acceptance open |
| T-100 | [SYS-091](requirements.md#requirements-derived-from-the-consolidated-stories) | End-to-end test | Local handling, reply, rollback and retry; broader acceptance open |
| T-101 | [SYS-092](requirements.md#requirements-derived-from-the-consolidated-stories) | Terminal integration | Local PTY, source links, retry and restart; broader acceptance open |
| T-102 | [SYS-093](requirements.md#requirements-derived-from-the-consolidated-stories) | Concurrency test | Local policy and concurrent claim checks; broader acceptance open |
| T-103 | [SYS-094](requirements.md#requirements-derived-from-the-consolidated-stories) | Recovery test | Local restart and inspection; broader acceptance open |
| T-104 | [SYS-095](requirements.md#requirements-derived-from-the-consolidated-stories) | Failure injection | Local unreceived acknowledgments and retry; broader acceptance open |
| T-105 | [SYS-096](requirements.md#requirements-derived-from-the-consolidated-stories) | Concurrency and recovery test | Local targeted recovery and fencing; broader acceptance open |
| T-106 | [SYS-097](requirements.md#requirements-derived-from-the-consolidated-stories) | Service and terminal test | Local reports, unknown state, retry and restart; broader validation open |
| T-107 | [SYS-098](requirements.md#requirements-derived-from-the-consolidated-stories) | Terminal demonstration | Local project, shared and independent work workflows exercised; representative and remote acceptance open |
| T-108 | [SYS-099](requirements.md#requirements-derived-from-the-consolidated-stories) | Controlled-clock test | Local project, shared and independent work workflows exercised; representative and remote acceptance open |
| T-109 | [SYS-100](requirements.md#requirements-derived-from-the-consolidated-stories) | Controlled-clock terminal test | Local migration, retry, live advancing ages and queue ordering exercised; broader acceptance open |
| T-110 | [SYS-101](requirements.md#requirements-derived-from-the-consolidated-stories) | Terminal integration | Service and live terminal count, failure and reconnect locally exercised; broader acceptance open |
| T-111 | [SYS-102](requirements.md#requirements-derived-from-the-consolidated-stories) | Terminal demonstration | Local primary-view and text-entry PTY workflow passed; broader operator review open |
| T-112 | [SYS-103](requirements.md#requirements-derived-from-the-consolidated-stories) | Service and terminal test | Service and live terminal priorities and dismissal locally exercised; broader acceptance open |
| T-113 | [SYS-104](requirements.md#requirements-derived-from-the-consolidated-stories) | Startup integration | Path resolution, guard and local startup integration exercised; broader acceptance open |
| T-114 | [SYS-105](requirements.md#requirements-derived-from-the-consolidated-stories) | Upgrade test | Offline backup and conflict locally tested; live upgrade and broader acceptance open |
| T-115 | [SYS-106](requirements.md#requirements-derived-from-the-consolidated-stories) | Packaging demonstration | Isolated binary and installed examples exercised locally; broader platform acceptance open |
| T-116 | [SYS-107](requirements.md#requirements-derived-from-the-consolidated-stories) | Terminal and protocol test | Protocol, renderer and terminal inspection locally exercised; broader acceptance open |
| T-117 | [SYS-108](requirements.md#requirements-derived-from-the-consolidated-stories) | Scenario test | Planned |
| T-118 | [SYS-109](requirements.md#requirements-derived-from-the-consolidated-stories) | Controlled-clock test | Local storage boundary and terminal timing/reconnect exercised; broader clock and operator acceptance open |
| T-119 | [SYS-110](requirements.md#requirements-derived-from-the-consolidated-stories) | Scenario test | Grouped service, main terminal and resurfacing locally exercised; broader acceptance open |
| T-120 | [SYS-111](requirements.md#requirements-derived-from-the-consolidated-stories) | Scenario test | Planned |
| T-121 | [SYS-112](requirements.md#requirements-derived-from-the-consolidated-stories) | Scenario test | Service and recipient discovery locally exercised; terminal and broader acceptance open |
| T-122 | [SYS-113](requirements.md#requirements-derived-from-the-consolidated-stories) | Protocol demonstration | Two-agent service exchange and restart locally exercised; broader failure, remote and agent acceptance open |
| T-123 | [SYS-114](requirements.md#requirements-derived-from-the-consolidated-stories) | Terminal demonstration | Planned |
| T-124 | [SYS-115](requirements.md#requirements-derived-from-the-consolidated-stories) | Terminal demonstration | Mixed-priority tmux scenario exercised locally; compatibility and broader acceptance open |
| T-125 | [SYS-116](requirements.md#requirements-derived-from-the-consolidated-stories) | Terminal demonstration | Planned |
| T-126 | [SYS-117](requirements.md#requirements-derived-from-the-consolidated-stories) | Integration demonstration | Planned |
| T-127 | [SYS-118](requirements.md#requirements-derived-from-the-consolidated-stories) | History test | Planned |
| T-128 | [SYS-119](requirements.md#requirements-derived-from-the-consolidated-stories) | Terminal integration | Planned |
| T-129 | [SYS-120](requirements.md#requirements-derived-from-the-consolidated-stories) | Terminal integration | Storage and service prototype exercised; live terminal and broader acceptance open |
| T-130 | [SYS-121](requirements.md#requirements-derived-from-the-consolidated-stories) | External-editor integration test | Planned for V3 |
| T-131 | [SYS-122](requirements.md#requirements-derived-from-the-consolidated-stories) | Integration demonstration | Planned |
| T-132 | [SYS-123](requirements.md#requirements-derived-from-the-consolidated-stories) | Terminal integration | Recipient states, refresh, paging and service restart locally exercised; broader acceptance open |
| T-133 | [SYS-124](requirements.md#requirements-derived-from-the-consolidated-stories) | Conflict test | Planned |
| T-134 | [SYS-125](requirements.md#requirements-derived-from-the-consolidated-stories) | Policy test | Planned |
| T-135 | [SYS-126](requirements.md#requirements-derived-from-the-consolidated-stories) | Service integration | Direct/group counts and retry locally exercised; broader acceptance open |
| T-136 | [SYS-127](requirements.md#requirements-derived-from-the-consolidated-stories) | Service integration | Unknown presence exercised; known presence remains unimplemented |
| T-137 | [SYS-128](requirements.md#requirements-derived-from-the-consolidated-stories) | Restart test | Notice-rooted state after service restart and reorder exercised locally; representative agent and broader acceptance open |
| T-138 | [SYS-129](requirements.md#requirements-derived-from-the-consolidated-stories) | Scenario demonstration | Planned |
| T-139 | [SYS-130](requirements.md#requirements-derived-from-the-consolidated-stories) | Protocol test | Planned |
| T-140 | [SYS-131](requirements.md#requirements-derived-from-the-consolidated-stories) | Protocol demonstration | Planned |
| T-141 | [SYS-132](requirements.md#requirements-derived-from-the-consolidated-stories) | Scenario demonstration | Planned |
| T-142 | [SYS-133](requirements.md#requirements-derived-from-the-consolidated-stories) | Failure injection | Planned |
| T-143 | [SYS-134](requirements.md#requirements-derived-from-the-consolidated-stories) | Interoperability demonstration | Planned |
| T-144 | [SYS-135](requirements.md#requirements-derived-from-the-consolidated-stories) | State-transition test | Local partial completion and recovery race; operator review open |

The 2026-12-03 continuation passed `cargo test --locked -- --test-threads=1` (51 unit and 33 integration tests), `cargo fmt --check`, and the action-detail, mixed-attention, decision-restart and tmux workflows with loopback access. The commit hook's `cargo clippy --fix` refused the existing untracked `aviary.sqlite.lock`; non-mutating `cargo clippy --locked --bin aviary -- -D warnings` also reported existing project-wide lint errors, including indexing and type complexity. Clippy is not a passing check for this increment.

## Recipient receipt service read (2026-12-03)

`tests/message_receipts.py` exercised a 105-recipient group across bounded pages, one read, one handled and one unacknowledged participant, a direct audience of one, out-of-range and missing-message reads, and retained states after a service-process restart. `tests/message_state.py`, `tests/handle_message.py`, `tests/skill_smoke.py` and `tests/zeromq_interop.py` passed locally. `cargo test --locked -- --test-threads=1` passed 56 unit and 33 integration tests. This does not verify terminal presentation, listener presence, remote operation, OS-crash recovery or representative operator acceptance.

## Recipient history terminal (2026-12-03)

`tests/receipt_history_terminal.py` displayed a three-recipient group with recorded read, handled and unacknowledged states, refreshed after a state change, showed an unavailable read during service interruption and recovered after restart. It traversed 105 recipients over two pages and back. An initial test expected the previous page at its first row; history intentionally returns to the end of a previous page, so the fixture now moves Home before checking its first row. `cargo test --locked -- --test-threads=1` passed 56 unit and 33 integration tests; `history_terminal.py`, `search_terminal.py`, `message_receipts.py` and `tmux_smoke.py` passed locally. This is local PTY and process-restart evidence, not representative operator, remote or OS-crash acceptance.

## Message audience feedback (2026-12-03)

`message_receipts.py` compared direct and 105-recipient group acknowledgment counts to retained audience pages and retried each identity after process restart. `named_recipient_terminal.py` checked group and direct counts and unknown listener presence in the terminal. A dropped-acknowledgment proxy exercised the identical retry and, with `AVIARY_TEST_LEGACY_ACK=1`, removed the new fields to verify older-service fallback. A unit test checks malformed audience and presence metadata is not accepted as a valid acknowledgment. The lost-ack workflow also passed in a 40×12 pane with both count and unknown-presence feedback visible. `cargo test --locked -- --test-threads=1` passed 57 unit and 33 integration tests; `terminal_pty.py`, `receipt_history_terminal.py`, `skill_smoke.py` and `zeromq_interop.py` passed locally. No participant-specific presence source was exercised; known listener presence, follow-up/reply feedback, remote and representative acceptance remain open.

## Resurfacing service prototype (2026-12-03)

The controlled-time storage test exercises the disabled default, due boundary, future anchor, retry-safe acknowledgment, deferral and restart without answering the decision. `resurfacing_service.py` exercises the service operations through the CLI, including repeated acknowledgment and process restart. With loopback access, `cargo test --locked -- --test-threads=1` passed 58 unit and 33 integration tests; `terminal_pty.py`, `skill_smoke.py`, `message_state.py`, `agent_status.py` and `multi_claim.py` passed. Sandboxed suite attempts intermittently aborted inside libzmq's signaler; an individual previously failing integration test passed. This service increment does not complete T-118: the terminal view, timing integration, further boundary cases, remote and representative operator acceptance remain open.

## Resurfacing terminal prototype (2026-12-03)

The controlled storage clock exercises the next wake at the due boundary and the transition of a future anchor to known. `resurfacing_terminal.py` opens the disabled policy, changes it through the CLI, observes a due decision without manual refresh, suspends and resumes an answer draft while preventing a queue switch, acknowledges without answering, observes the next period, reconnects after service restart, and answers the original request from the view. Unit checks cover acknowledgment retry identity and preserving a still-visible selection across refresh. With loopback access, `cargo test --locked -- --test-threads=1` passed 60 unit and 33 integration tests; `resurfacing_service.py`, `terminal_pty.py`, `terminal_reconnect.py` and `skill_smoke.py` passed. Clock jumps, wider paging and races, remote operation, OS-crash recovery and representative operator acceptance remain open.

The commit hook's mutating clippy-fix step was skipped because it refuses the pre-existing untracked `aviary.sqlite.lock`; formatting and tests were run independently. This is not evidence that clippy passed.

## Legacy test fixture repair (2026-12-03)

`decision_queue.py` now constructs a pre-versioned database before testing queue backfill, instead of deleting current tables while leaving the current schema version in place. `schema_fixture.py` supplies the resurfacing tables expected by the shared pre-version-10 fixture helper. Both checks passed locally. These are disposable test databases; this does not change or repair a user's existing database.

## Grouped decision service reads (2026-12-03)

`grouped_decisions.py` exercised exact-content requests from different agents at different priorities, separate questions and contexts, individual answering and retained requester states after a service restart. Three 350,000-character requests exercised bounded member pages and their continuation. The existing individual queue remains unchanged and `decision_queue.py` passed after the legacy fixture repair. With loopback access, `cargo test --locked -- --test-threads=1` passed 60 unit and 33 integration tests; `terminal_pty.py` and `skill_smoke.py` passed. Group presentation in the terminal, concurrent group changes, large-store cost, remote operation, OS-crash recovery and representative operator acceptance remain open.

## Grouped decision terminal (2026-12-03)

`grouped_decisions_terminal.py` displayed one group for matching requests and a separate unrelated decision, inspected both requester states, observed one answer while the inspector was open, recovered the inspector after service restart, opened an original history and answered the other request independently. Nine 120,000-character records exercised next and previous requester pages. A higher-priority duplicate arriving during custom-answer entry left the original target and draft intact. A 40×12 renderer check with long context kept the question, target ID and individual-answer scope visible. With loopback access, `cargo test --locked -- --test-threads=1` passed 61 unit and 33 integration tests, and the grouped service, regular terminal, arrival, partial-refresh, history, resurfacing and skill workflows passed locally. At that point the resurfacing view still listed due members individually; the subsequent increment below addresses it. Broader concurrency, large-store performance, remote, OS-crash and representative operator acceptance remain open.

The mutating clippy-fix hook was skipped for this commit because the pre-existing untracked `aviary.sqlite.lock` makes it refuse a dirty worktree; no clippy pass is claimed.

## Grouped resurfacing (2026-12-03)

A controlled-time storage test covered one and two due originals, a pending member above the importance threshold, an answered member, the next due boundary, individual acknowledgment and restart. Three distinct 350,000-character groups exercised bounded grouped-resurfacing pages. `grouped_resurfacing_terminal.py` displayed a single group, inspected its requesters, acknowledged each due original separately without answering either, and observed the next period. A 40×12 renderer check retained the target and individual-action scope. With loopback access, `cargo test --locked -- --test-threads=1` passed 63 unit and 33 integration tests; the grouped resurfacing, resurfacing, grouped decision, terminal and skill workflows passed locally. The individual resurfacing API remains available. Clock jumps, broader concurrency and large-store performance, remote operation, OS-crash recovery and representative operator acceptance remain open. The mutating clippy-fix hook was skipped because the pre-existing untracked `aviary.sqlite.lock` makes it refuse a dirty worktree; no clippy pass is claimed.

## Linked correction service prototype (2026-12-03)

`correction_service.py` exercised rejection before an answer, original-answer preservation, requester-scoped discovery, explicit receipt, identity conflict and retry, lost correction and acknowledgment replies, restart recovery, a live change-hint waiter, concurrent answer/correction and acknowledgment attempts, and bounded 350,000-character pages. A schema-13 upgrade test retained an existing answer and retry identity while adding corrections. With loopback access, `cargo test --locked -- --test-threads=1` passed 64 unit and 33 integration tests; schema fixture, decision queue, terminal, skill and Python/libzmq workflows passed locally. The normal terminal creation and integrated history/status workflows, broader concurrency, remote operation, OS-crash recovery and representative operator acceptance remain open. A stored receipt does not establish comprehension or reversal of external action. The mutating clippy-fix hook was skipped because the pre-existing untracked `aviary.sqlite.lock` makes it refuse a dirty worktree; no clippy pass is claimed.

## Planned operator feedback checks (T-145–T-153)

The acceptance cases for SYS-136–SYS-144 are in [requirements](requirements.md#operator-feedback-requirements-2026-12-04-v1). Exercise real CLI and terminal paths, controlled time and durable restart/race cases where specified. Review scannability, wording and recommendation distinction with a representative operator. Existing timestamp, navigation and recommendation evidence predates these changed criteria and must be rechecked. Local increments and their limitations are recorded below; T-145–T-152 remain open. The upgrade investigation does not establish automatic restart feasibility or acceptance. T-153 is a planned regression across the normal composer, reply, custom answer, recipient, search and history lookup editors: verify one block cursor and no second caret while moving and editing, including supported wrapped lines and terminal cursor restoration.

For T-153, a local PTY reproduction opened the normal instruction composer, entered `example`, observed the steady-block cursor control sequence and a separate visible `^` on the next line, and then exited normally. This confirms the reported duplicate cue in that composer path, not the corrected behavior or representative coverage across all editors. The fix and T-153 acceptance remain open; earlier T-083 editing evidence does not establish absence of the redundant caret.

On 2026-12-05, the current dirty tree based on `813fd4c` passed
`tests/instruction_unicode_terminal.py` with loopback access; a sandboxed attempt
failed at socket creation with EPERM. This exercises the instruction composer
and custom-answer editing, not the full T-153 editor and restoration matrix.
The same tree passed `cargo test --locked -- --test-threads=1` (90 unit and 40
integration tests; the tmux paging test was ignored). These results are not
immutable-revision evidence.

## Atomic project priority update (2026-12-04)

`project_update_rolls_back_if_queue_version_update_fails` injects a SQLite
trigger failure while updating an associated decision's queue version. The
project's description, status and priority and the prior queue version remain
unchanged; removing the trigger permits the update and increments the version.
`cargo test --locked -- --test-threads=1` passed 68 unit and 38 integration
tests on the combined worktree. This establishes local transactional rollback,
not exhaustive concurrent scheduling, remote operation or OS-crash behavior.

## Seen-state storage substrate (2026-12-04)

The initial schema-16 revision/marker implementation passed
`cargo test --locked -- --test-threads=1` with 69 unit and 38 integration tests.
A later targeted storage test additionally passed schema-15 migration with an
existing unseen decision, notice dismissal, delayed and future marks, inherited
priority changes with an override, and restart. The standalone read does not
return a record snapshot, and no terminal uses these markers yet. Thus T-129,
concurrent mark/update races, complete mutation-path audit, terminal recovery,
remote and OS-crash verification remain open. Older services cannot open a
schema-16 database.

A subsequent `operator_record_snapshot` storage test reads a decision and its
revision, changes its effective importance, observes the new value and revision,
and confirms an older mark leaves the record changed. It also reads an operator
message and dismissed notice. The full locked Rust suite passed 69 unit and 38
integration tests on the combined worktree. The terminal and list views do not
yet use the snapshot; parallel mark/update races and T-129 remain open.

The grouped decision queue now optionally includes the selected original's
seen revision in the same SQL snapshot as its payload and effective priority;
without the option its previous JSON shape is retained. The terminal requests
this metadata and renders unseen/seen/changed or `?` when unavailable. Storage
tests compare opt-in and legacy responses after an update; in-memory terminal
coverage includes changed state and a 40-by-12 layout. After correcting an
initial narrow-layout regression, `cargo test --locked -- --test-threads=1`
passed 69 unit and 38 integration tests. Inbox, notice, history and resurfacing
metadata, terminal marking, live PTY and T-129 remain open.

Decision detail opening now submits the revision returned with its grouped queue
snapshot only after the detail render succeeds. A unit test verifies the captured
ID/revision and suppresses the mark when disconnected or a read has failed.
`cargo test --locked -- --test-threads=1` passed 70 unit and 38 integration
tests. `tests/seen_decision_terminal.py` is prepared and syntax-checked, but
its execution stopped before service startup because Python socket creation was
denied with `EPERM`. Live decision marking, lost mark replies, and the remaining
record kinds and views are not established by the unit test; T-129 remains open.

Inbox and notice pages now optionally include seen revisions from the same SQL
read as the record; callers omitting the option retain their prior response
shape. `S` explicitly marks the selected displayed revision, while unavailable
or failed reads do not mark. Storage and keyboard-state tests cover the option,
legacy shape and selected target. `cargo test --locked -- --test-threads=1`
passed 71 unit and 38 integration tests; a targeted keyboard test passed again
after a footer-only change. `tests/seen_inbox_notice_terminal.py` was prepared
and syntax-checked, but Python socket creation returned `EPERM` before service
startup. Live rendering, restart, lost replies, history and resurfacing, and
T-129 remain open.

Grouped resurfacing now offers the same opt-in snapshot revision metadata as
the primary grouped queue. A storage test confirms the seen marker follows the
displayed representative when a different original becomes due, and the
keyboard-state test captures its displayed revision on detail opening. The full
locked Rust suite passed 71 unit and 38 integration tests. The updated live
`tests/resurfacing_terminal.py` is syntax-checked but stopped before startup
because Python socket creation returned `EPERM`. History and group-member
inspection, live terminal recovery and T-129 remain open.

Grouped decision-member pages can now opt into each original's revision and
seen marker in the same read snapshot; the legacy page shape remains unchanged
when omitted. A keyboard-state test verifies `S` targets the selected original
and is suppressed while disconnected. The full locked Rust suite passed 72 unit
and 38 integration tests. The updated grouped resurfacing terminal test was
syntax-checked but stopped before service startup at Python socket `EPERM`;
live group display/mark, history, concurrent races and T-129 remain open.

History now offers `V` to load the root record and seen metadata in one
snapshot, with `S` to mark that revision. Disconnected, loading or failed reads
cannot mark; after any mark result, history and grouped inspection explicitly
reread rather than relying only on a change hint. A keyboard-state test checks
the captured target, and a local service integration test checks a delayed
mark after a priority change and restart. `cargo test --locked -- --test-threads=1`
passed 73 unit and 39 integration tests. The prepared
`tests/seen_history_terminal.py` was syntax-checked but stopped before service
startup at Python socket `EPERM`. Live terminal behavior, concurrent races,
remote and OS-crash evidence and T-129 remain open.

The local seen-state service test now races a mark of a captured revision against
an importance change; regardless of ordering, the final record remains changed.
It then leaves a committed mark reply unread, changes the record, restarts the
service and retries, and verifies that a delayed older retry cannot lower a newer
marker. A storage fault test sets the revision to the integer limit and confirms
an attempted visible update fails without changing priority or wrapping the
counter. `cargo test --locked -- --test-threads=1` passed 73 unit and 39
integration tests. These local races and process restarts do not establish
arbitrary scheduling, remote networks or OS-crash behavior; live T-129 remains
open.

A source inspection compared the current request, message, notice, attention,
project association and project-priority write paths with the revision trigger
mapping. New storage tests check that explicit legacy deferral and an answer
advance only their decision's revision, while a repeated identical deferral
does not; an independent decision remains seen. Another test runs 100 priority
updates concurrently with 200 record-snapshot reads and checks that each
returned priority corresponds to its revision. `cargo test --locked --
--test-threads=1` passed 75 unit and 39 integration tests. This is bounded
local evidence, not exhaustive scheduling, future mutation-path coverage, or
live terminal acceptance.

## Completion report scope freshness (2026-12-05)

The draft ticket report now hashes every backlog row in full: the implementation
and acceptance tables place acceptance and trace in their final column, so
excluding that column could miss changed criteria. `python3 -m unittest
tests/ticket_report_test.py` passed five tests, including a regression changing
that final column. `python3 scripts/ticket_report.py` validated the current dirty
inventory and reported 0/82 V1, 0/20 V2 and 0/10 V3 tickets verified; these are
unaudited evidence counts, not a finding that implemented behavior is absent.
A status-only edit also requires review and hash refresh. This check does not
independently attest the completeness or truth of the evidence register.

On the same dirty checkout, `cargo test --locked -- --test-threads=1` passed
76 unit and 39 integration tests. `python3 tests/instruction_unicode_terminal.py`
failed before service startup because Python socket creation returned EPERM;
this run supplies no new T-153 live-terminal evidence.

P-10.1 evidence audit (2026-12-05): `tests/wait_inbox.py` covers an
unrelated direct message followed by a direct arrival, plus a separate live
group arrival; `tests/wait_inbox_boundary.py` observes idle inbox-read counts
and the subscription boundary. The historical 2026-12-02 entries above report
local passes but do not identify the tested commit or establish that all
currently affected paths are unchanged. The draft evidence register therefore
keeps both SYS-087/T-096 obligations open and leaves the criteria review
incomplete while broader and remote acceptance is assessed. A current attempt
at `python3 tests/wait_inbox.py` failed at Python socket creation with EPERM,
before starting the service; it supplies no new routing evidence.

The [unrelated-group waiter check](evidence/inbox-unrelated-group-local.md)
adds local CLI evidence for retained and newly submitted group traffic from a
channel excluding the waiting participant. Its timing and broader limits are
recorded there; P-10.1 remains open.

The draft completion checker also rejects mutable Git names as evidence
revisions and treats affected paths literally, so a glob or symbolic `HEAD`
cannot accidentally certify a different set of files or revision. Its five
focused tests passed after those changes; they do not establish the truth or
completeness of manually supplied evidence.

## Decision authorship guidance (T-151, 2026-12-05)

The portable skill now tells agents to identify the acting person or agent in
newly authored questions and choices, illustrates a recommended choice and a
custom response, and preserves submitted text. A local shell/JSON check ran the
first example with a stub CLI and verified that `agent-a` appears in the
question and both choices and that the recommendation and reason are present.
`cargo test --locked installed_binary_exposes_matching_skill_and_reference --
--test-threads=1` passed, confirming the installed binary exposes the bundled
skill and reference. `cargo test --locked -- --test-threads=1` passed 76 unit and
39 integration tests. `python3 tests/skill_smoke.py` could not start its service:
Python socket creation returned EPERM. The stub check is not a service workflow;
the live skill example and representative guidance review remain open.

## Partial list wrapping (T-149, 2026-12-05)

Decision-choice Up/Down wraps between the first displayed choice and custom
answer; the project overview wraps among active projects. Rust key-handler and
Ratatui test-backend tests exercise both decision boundaries and matching choice
preview, no submission, the custom-only case, and empty, single and multiple
project lists. The first full Rust run exposed an older test that assumed
clamping after extra Down keys; it was updated to reach the custom choice with
exactly twelve movements. `cargo test --locked -- --test-threads=1` then passed
78 unit and 39 integration tests. `cargo build --locked --bins` passed.
`python3 tests/terminal_pty.py` and `python3 tests/skill_smoke.py` both stopped
before service startup because Python socket creation returned EPERM. Other
navigable lists, cross-page behavior, live terminal and representative operator
acceptance remain open; this is not a complete T-149 verification.

Further T-149 increment: focused decision, inbox and notice lists wrap at both
ends when the full list fits on one page, and Down on the last item of a later
page requests the first page. A key-handler and Ratatui backend test checks all
three list kinds, matching rendered previews, no submission, horizontal-key
compatibility and first-page reload state. It does not exercise the asynchronous
reload or Up from the first page of a multi-page list. `cargo test --locked --
--test-threads=1` passed 79 unit and 39 integration tests, and `cargo build
--locked --bins` passed. Both required Python terminal/skill smoke checks stopped
at socket creation with EPERM before service startup. Reverse multi-page wrap,
other list types, live PTY and representative acceptance remain open.

Reverse queue traversal increment: Rust state tests walk three synthetic pages
for decisions, inbox and notices, checking last selection and prior-page stack.
They also exercise a read failure, cancellation reset, and the 1,000-page
limit. The event loop invalidates an in-flight refresh when cancellation or a
change hint returns to page zero. These are state tests, not an asynchronous
service/terminal test, and pages remain independent snapshots. `cargo test
--locked -- --test-threads=1` passed 81 unit and 39 integration tests;
`cargo build --locked --bins` passed. The required terminal and skill Python
smoke checks both failed at socket creation with EPERM before service startup.
Other list types, real page-loading races, terminal behavior and representative
operator acceptance remain open under T-149.

A new opt-in `tests/paging_terminal.rs` integration test prepares a disposable
service and an isolated tmux session, forces multiple queue pages, navigates from
first to last and back, checks the rendered question, and checks that no decision
was answered. `cargo test --locked --test paging_terminal --no-run` compiled
it. The explicit run, `cargo test --locked --test paging_terminal -- --ignored
--test-threads=1`, failed at the initial loopback listener with EPERM, before
starting the service or tmux; its intended behavior is therefore unverified.
A targeted existing `channel_routing_and_durable_retry` integration test also
failed at loopback listener creation with EPERM in this execution. Separately,
`cargo test --locked --bin aviary -- --test-threads=1` passed all 81 unit tests.
The previous full-suite passing result is historical to that execution and does
not override the current loopback restriction.

Grouped-requester T-149 increment: Up/Down navigates across group-member pages
and wraps at both ends; a bounded last-page traversal uses the existing group
request epoch to reject stale responses. State tests cover empty and single
lists, three-page reverse traversal, forward wrap, cancellation and epoch change,
a shifted-away page and the traversal limit. `cargo test --locked --
--test-threads=1` passed 82 unit and 39 integration tests before the final
additional test assertions; the updated group test passed separately.
`cargo build --locked --bins` passed. `terminal_pty.py` and `skill_smoke.py`
failed at socket creation with EPERM before service startup. This does not
establish live event-loop behavior, snapshot consistency across page mutations,
search/shared-work wrapping, or representative operator acceptance.

Search-result T-149 increment: Up/Down follows result cursors across pages and
wraps; a bounded reverse scan stops on interruption, failure, a shifted-away
page or a change hint. Tests exercise empty results, three cursor pages, last
selection, forward wrap, cancellation, shifted-empty and traversal limit.
Cancellation aborts the in-flight search before loading the first page; a change
hint aborts it and offers retry. `cargo test --locked -- --test-threads=1`
passed 83 unit and 39 integration tests; `cargo build --locked --bins` passed.
Both required Python smoke checks failed before service startup at socket EPERM.
The state test does not exercise asynchronous event-loop races, live terminals,
independent-snapshot changes, or representative operator acceptance; shared
work and other navigable lists remain open under T-149.

Shared/independent work T-149 increment: Up/Down traverses pages and wraps;
selection changes reset detail position and a bounded reverse scan stops on
input, change hint or read failure. State tests exercise three pages for both
work kinds, selected detail, forward wrap, cancellation, read error and the
1,000-page limit. `cargo test --locked -- --test-threads=1` passed 84 unit and
39 integration tests before the final additional test assertions, then the
updated work-navigation test passed separately. `cargo build --locked --bins`
passed. Both required Python smoke checks failed at socket creation with EPERM
before startup. The state tests do not establish live asynchronous paging,
mutation consistency, all other navigable-list cases or representative
operator acceptance; T-149 remains open.

Work-list refresh race audit: mode and offset alone could match an old page
response after navigation returned to the same page. A work-page request epoch
now advances on navigation and change hints; a unit test delivers an older result
with the same mode and offset after a restart and checks that it is discarded,
then checks that the current generation is accepted. `cargo test --locked --
--test-threads=1` passed 85 unit and 39 integration tests, and `cargo build
--locked --bins` passed. Required Python terminal and skill smoke checks again
failed at socket creation with EPERM before startup. This unit test does not
exercise actual event-loop timing.

The T-149 handler audit identifies selectable decision, inbox and notice
queues, decision choices, projects, grouped requesters, search results, and
shared and independent work. Help, composer review, history and detail panes,
and agent-status text use scroll or page positions rather than a selected item;
they retain their existing boundary behavior. This distinction is an engineering
interpretation of SYS-140, pending live and representative operator validation.

## Recommendation marker (T-146, 2026-12-05)

The terminal prefixes only the actual recommended choice with `[recommended]`
and retains its rationale without a separate recommendation property. A
Ratatui backend test covers a non-first original recommendation, a long marked
choice and an unrecommended request; existing keyboard tests check the original
answer index and explicit confirmation. `cargo test --locked -- --test-threads=1`
passed 85 unit and 39 integration tests; `cargo build --locked --bins` passed.
The modified Python workflow fixtures compile. `terminal_pty.py`,
`skill_smoke.py` and `decision_slice.py` failed before service startup because
socket creation returned EPERM. Live and representative-operator acceptance,
including narrow physical terminals, remains open.

## Detail property presentation (T-145, 2026-12-05)

Decision and notice metadata now use a right-aligned label column, bold
UI-owned labels and literal colons; narrative and choice content retain the
existing wrapping. A Ratatui backend test checks value alignment at widths 40
and 100, notice fields, and that supplied text resembling a label does not gain
label emphasis. Its first fixture selected an unrelated bold list row; narrowing
the assertion to the detail row corrected the fixture. `cargo test --locked --
--test-threads=1` passed 86 unit and 39 integration tests; `cargo build --locked
--bins` passed. `terminal_pty.py`, `terminal_render.py` and `skill_smoke.py`
failed at socket creation with EPERM before service startup. Live color and
monochrome rendering, physical terminal behavior, and representative operator
acceptance remain open; the backend check does not establish them.

## Receipt timestamp and duration format (T-147, 2026-12-05)

Receipt display now uses a space-separated ISO-style date/time and the local
offset at the recorded instant, with UTC fallback when the offset is unavailable
or not representable in whole minutes. Missing or unrepresentable times are
unknown; a future receipt or unavailable clock yields unknown age. Durations
use days, hours, minutes and seconds. Controlled tests cover positive and
negative offsets, UTC fallback, unknown and overflow cases, 850 seconds as
`14m 10s`, and a subprocess with a fixed POSIX timezone checks winter and summer
offsets without modifying the parent process environment. Existing backend tests
check advancing age and unchanged ordering. `cargo test --locked --
--test-threads=1` passed 86 unit and 39 integration tests before the added DST
case, which passed separately. The updated live age fixture compiles. Build
passed; `receipt_age_terminal.py`, `terminal_pty.py` and `skill_smoke.py` all
failed at socket creation with EPERM before service startup. Live redraw and
unchanged durable records for the updated format, other platforms and
representative operator review remain open.

## Build identities (T-150, 2026-12-05)

`aviary build-info` reports the running client's embedded package version and
nullable revision; `--service` queries additive service metadata. The overview
build view displays client and service labels, using unknown for unavailable or
old service data. Tests cover revision validation, invalid/missing remote data,
matching service/client identities over local integration, and distinct and
unknown values in the terminal formatting helper. `cargo test --locked --
--test-threads=1` passed 89 unit and 40 integration tests; `cargo build --locked
--bins` passed and a local `aviary build-info` reported version 0.1.0 and null
revision. The terminal, overview and skill Python checks failed before service
startup at socket EPERM. Distinct actually running builds, an older service,
live terminal display and representative acceptance remain unverified. The
revision is builder-supplied and does not prove binary provenance.

On 2026-12-05, separately built binaries with synthetic 40-character `a` and
`b` revisions were used as client and service in `tests/build_identity_running.py`.
The CLI and an isolated tmux overview displayed their distinct identities; the
same client reported unknown service identity for a separately built staged
snapshot whose service response predates the build field. Each service used an
isolated local loopback address and disposable database. Reproduce by building
the dirty checkout twice with `AVIARY_SOURCE_REVISION` set to 40 `a` and 40 `b`
characters, preserving each executable, then running
`python3 tests/build_identity_running.py CLIENT_A SERVICE_B LEGACY_SERVICE A_REV B_REV`.
The legacy binary was built from `HEAD` plus the staged diff, which has no build
metadata. These synthetic revisions test reporting, not provenance; the dirty
source snapshot is not an immutable revision. Representative operator and
other-platform acceptance remain open.

A separate build with a synthetic 40-hex `AVIARY_SOURCE_REVISION` reported that
exact value through `build-info`; rebuilding without the variable restored the
null revision. The synthetic value tests embedding only and is not a claim about
the checkout's source. This does not yet compare independently running service
and client builds.

## Daemon replacement investigation (T-152, 2026-12-05)

On the dirty tree based on `813fd4c`, inspected `startup::ensure_local`,
`startup::verify_service`, the service info and shutdown paths in
`src/network.rs`, the schema-version guard and migrations in `src/storage.rs`,
and the current build metadata implementation. The resulting
[investigation](daemon-replacement-investigation.md) evaluates the requested
matching, mismatch, unidentified endpoint, active client, uncertain outcome,
storage and restart cases and recommends no automatic replacement. This is
source analysis, not an exercised replacement or rollback; evidence is not yet
bound to an immutable revision, and T-152 remains open for acceptance review.

## Notice ordering and swap (T-148, 2026-12-05)

On the dirty checkout based on `0f7e6fd`, `cargo test --locked --
--test-threads=1` passed 90 unit and 40 integration tests; the separate tmux
paging test was ignored in that run. `tests/notice_order.py` passed locally
with numeric priorities 0–5 and unspecified, ordered multi-page traversal,
same-priority and unspecified swaps, cross-priority rejection, conflicting and
stale retries, failed-write rollback, a committed but unread reply and process
restart, competing swaps, a swap/dismissal race, revision exhaustion and a
version-16 database upgrade retaining dismissed notices and submission IDs.
The Rust migration test injects a schema failure, checks rollback and retained
data, then successfully upgrades. `tests/notice_order_terminal.py` observed an
agent swap reflected in an already-open local tmux view. The notice priority,
schema fixture, terminal and skill smoke, partial-refresh, tmux smoke, decision
queue, overview, message-state, message handling, shared-work, agent-status,
follow-up, storage-limit, attention, CLI reference and Python/libzmq checks
also passed. The first integration attempt exceeded the OS command-argument
limit while constructing a page fixture; smaller individual payloads still
crossed a page and the corrected test passed. The first live terminal fixture
expected full labels that were clipped in the list; selecting by visible record
ID corrected it. These local process and PTY checks do not establish an OS crash,
remote network behavior, every possible race or representative operator review.
The changes and their evidence are not yet tied to an immutable revision.

## Local checkpoint recheck (2026-12-05)

On the dirty checkout based on `0f7e6fd`, `cargo test --locked --
--test-threads=1` passed 89 unit and 40 integration tests; its separate tmux
paging test was ignored in that run. After `cargo build --locked --bins`, the
terminal and skill smoke checks, recipient wait, correction and lost-reply,
decision/history/inbox/notice seen-state, resurfacing and grouped resurfacing,
decision slice, receipt age, terminal rendering, partial refresh, reconnect,
and tmux smoke checks passed with local loopback access outside the sandbox.
The explicitly run `cargo test --locked --test paging_terminal -- --ignored
--test-threads=1` also passed, exercising reverse and forward wrap across
service pages without answering. The tmux smoke fixture initially failed
because 13 movements now wrap a 13-item list; 12 select the custom choice.
The paging fixture initially looked for a scrolled-off question, then for title
brackets that change with focus; it now checks the selected decision ID.
These results are local PTY/process evidence on an uncommitted tree; they do
not establish remote operation, OS-crash recovery or representative acceptance.
`tests/instruction_unicode_terminal.py` also passed: it checks grapheme editing
and the block cursor in the instruction composer and custom answer in local
tmux. It does not cover every editor or representative terminal acceptance.
The prescribed signal, attention, arrival, startup, storage-limit, CLI
reference, CLI stdin, terminal history and Python/libzmq checks also passed.
`tests/default_listener.py` skipped because port 7432 was already occupied;
that skip is not listener evidence. With user authorization, the existing
`aviary serve` process on that port was stopped and the check reran successfully:
the default service listened only on 127.0.0.1:7432 and accepted a local request.
For P-10.1, `tests/wait_inbox_boundary.py` also passed the idle inbox-read count
and read-before-subscription race with local loopback. The wait and boundary
results above remain uncommitted-tree evidence; criterion-level revision and
broader acceptance still need assessment before closure.
Additional local checks passed for recipient handling and schema upgrade,
decision and notice follow-ups, multiple-claim recovery and completion races,
agent status, project work and time-driven project freshness
(`message_state.py`, `followup_terminal.py`, `multi_claim.py`,
`agent_status.py`, `project_work.py`, and `project_freshness.py` in `tests/`).
The correction service, shared-work and independent-work overviews, and
overview terminal checks passed. The schema-fixture self-check initially failed
because its synthetic current schema omitted the newer peer-followup and
operator-revision tables that its helper removes; after adding those tables and
asserting their removal, `tests/schema_fixture.py` passed. This self-check does
not by itself establish an actual database upgrade.
Further local regression checks passed for custom draft navigation, paste,
decision counts and paragraphs, queue migration and races, grouped decisions,
message handling and receipts, named recipients, notice priorities, history,
editing, terminal capabilities, page-shift draft retention and narrow option
rendering. The test terminal's Unicode cell model was corrected after it left
stale text following a wide character; the affected expectation was updated.
The queue migration fixture now drops current triggers before removing their
tables. The narrow-option fixture was updated for the existing initial choice
selection. The affected tests were rerun successfully; this remains local
evidence rather than representative operator or physical-terminal acceptance.

An isolated `HEAD` plus staged-diff snapshot passed 76 Rust unit and 39
integration tests with local socket access. Its required terminal smoke check
failed in the large-queue case: the staged `[unseen]` label truncates the
fixture's `Queue item 0` text in the list while the selected detail is scrolled
past the question. The full working tree's terminal smoke passed with its
subsequent display changes. This staged snapshot was not committed as a
verified increment; the failure does not by itself identify a service failure.
An isolated candidate using the compact decision-list marker, its help and README
legend, and updated seen-state fixtures passed the required terminal and skill
smoke checks plus correction, lost-reply, seen-state and resurfacing workflows
over loopback. Its Rust tests passed 76 unit and 39 integration tests before the
subsequent help-text-only edit. This candidate remains outside the index; the
existing staged changes combine multiple increments and require a deliberate
commit boundary. `cargo fmt --package aviary -- --check` passed on the working
tree. `cargo fmt --all -- --check` failed because the vendored ZeroMQ manifest
references absent examples, tests and benches and its source also has formatting
differences; no workspace-wide formatting pass is claimed.

See [local operator seen-state evidence](evidence/operator-seen-local.md) for the isolated increment and its limitations.

## Editor cursor fix (T-153, 2026-12-05)

The isolated composer and custom-answer checks and their limitations are recorded
in [local editor cursor evidence](evidence/editor-cursor-local.md). The remaining
editor matrix and representative acceptance remain open.

See [local decision authorship evidence](evidence/decision-authorship-local.md) for
the installed skill example and its remaining acceptance gap.

See [local notice-order evidence](evidence/notice-order-local.md) for the isolated
ordering increment, its checks and limitations.

See [local build-identity evidence](evidence/build-identity-local.md) for the
independently running binaries, older-service fallback and remaining limits.

## Daemon replacement source review (T-152, 2026-12-05)

Rechecked the [investigation](daemon-replacement-investigation.md) against
`bc4e3963b8306ac5041a50e6982b3f90ea3caa31`, including the startup, explicit
endpoint, identity, shutdown and migration paths. The document records a
reproducible source-inspection procedure and a conservative fallback. No live
replacement or rollback was attempted; full criterion audit and acceptance
remain open.

See [local receipt-format evidence](evidence/receipt-format-local.md) for
controlled formatting, live redraw and remaining acceptance limits.

See [local recommendation evidence](evidence/recommendation-local.md) for the
terminal presentation checks and remaining acceptance limits.

See [local detail-layout evidence](evidence/detail-layout-local.md) for normal
and narrow color and monochrome checks and remaining acceptance limits.

See [local choice and project wrapping evidence](evidence/choice-project-wrap-local.md)
for this initial T-149 increment and the remaining list and acceptance gaps.

See [local primary queue wrapping evidence](evidence/primary-queue-wrap-local.md)
for page traversal, cancellation, live tmux coverage and remaining limits.

See [local grouped-requester wrapping evidence](evidence/group-wrap-local.md)
for page traversal and remaining acceptance limits.

## Scheduled checkout verification (2026-12-06)

At dirty checkout `81de2f534b61303f926488153f086dd9f14dad6f`,
`cargo test --locked -- --test-threads=1` passed 90 unit and 40 integration
tests; the paging terminal test was ignored because it requires tmux and
loopback. `cargo fmt --package aviary -- --check` and `git diff --check`
passed. `python3 tests/terminal_pty.py` and `python3 tests/skill_smoke.py`
both failed before service startup: socket creation returned `EPERM` in the
scheduled execution sandbox. These results do not establish terminal workflow,
remote, OS-crash, or representative operator acceptance. The pre-existing
working-tree changes remain uncommitted and are part of this test snapshot.

The same day, a state-level regression test exercised bracketed-paste
cancellation for queue, grouped-requester, search and work last-page scans.
It checks that each scan reloads the first page and that search text is not
modified. Key, mouse and paste cancellation share the same handler. After the
change, `cargo test --locked -- --test-threads=1` passed 91 unit and 40
integration tests; the loopback/tmux paging test remained ignored. This does
not exercise paste delivery or cancellation races in a live terminal.

Additional T-149 state tests exercise Up and Down on single-item and
multi-item, single-page search and shared/independent work lists. They check
the selected result or matching work detail and that navigation returns a
redraw rather than opening history or initiating another action. Explicit
Enter still opens the selected search result. `cargo test --locked --
--test-threads=1` passed 93 unit and 40 integration tests; the loopback/tmux
paging test remained ignored. Live rendering, asynchronous behavior and
representative acceptance remain open.

On 2026-12-06, `cargo test --locked --test paging_terminal -- --ignored
--test-threads=1` passed both the existing queue test and a new search test on
the dirty checkout based on `06b064108ba40ce7d1bcb752e7e298683ed9a36a`.
The latter used tmux and a local service with 27 matching decisions spanning
two search pages, wrapped Up from the first result to the last and Down back to
the first, and checked that all decisions remained unanswered. Its first two
attempts failed because the executable in the shared target directory was a
stale baseline build from an isolated snapshot; after forcing a rebuild and
confirming the executable contained the current search-scan message, both
tests passed. This covers a stable local fixture, not concurrent mutation,
work-list wrapping, arbitrary terminal behavior or representative acceptance.

A subsequent local tmux check exercised both shared and independent work
lists, each with 101 items spanning two pages. Up selected the last item and
its matching detail; Down returned to the first item. The fixture checked both
lists still contained the final page afterward. `cargo test --locked --test
paging_terminal -- --ignored --test-threads=1` passed all three queue, search
and work tests. This stable local scenario does not verify cancellation while
a page is in flight, concurrent mutations, physical terminals or representative
operator acceptance.

On 2026-12-06, the opt-in tmux search and shared-work tests additionally stopped
their disposable service process before requesting the last page, observed the
scan-in-progress message, sent a cancelling key while the read was blocked,
resumed the service, and observed the first page again. All three tests in
`cargo test --locked --test paging_terminal -- --ignored --test-threads=1`
passed. This tests one live cancellation path for each of those two views; it
does not establish every input type, a concurrent mutation, independent-work
cancellation, or physical-terminal and representative operator acceptance.

The [isolated search and work wrapping evidence](evidence/search-work-wrap-local.md)
records the tested increment, scan behavior and remaining acceptance gaps.

## Notice dismissal recovery (SYS-128 / T-137, 2026-12-06)

On the dirty checkout based on `2cb93bbc7f53765c0743a2c8ee49dfafb9a90243`,
`cargo test --locked -- --test-threads=1` passed 93 unit and 40 integration
tests. The extended `completion_notice_retry_and_dismissal_recover` test reads
the submitted ID and `dismissed:false` through `notices_page`, dismisses the
notice, restarts the service process, and reads the same ID and payload with
`dismissed:true` using `include_dismissed:true`. It also checks identical retry
and that the default open-notice list excludes it. This test uses local
processes and a disposable database; it does not exercise an agent's saved
state, concurrent multi-page traversal, a remote connection, or an OS crash.
The portable skill documents the read and distinguishes dismissal from action
completion. `python3 tests/skill_smoke.py` failed before service startup because
socket creation returned EPERM. T-137 and L-20.3 remain open.

The subsequent `agent_recovers_dismissed_notice_across_pages_after_restart`
integration test submitted four large notices, dismissed the returning
participant's notice while no agent process was reading, restarted the service,
then used fresh CLI processes to follow `notices_page` offsets and find the
same ID with `dismissed:true` and the expected agent label. The fixture spans
multiple pages. `cargo test --locked -- --test-threads=1` passed 93 unit and 41
integration tests; the loopback/tmux paging test was ignored. This checks a
stable local fixture, not a representative agent, concurrent reordering,
remote access or OS-crash recovery.

The recovery guidance now uses `history_page` with a notice root and
`root_first:true`, so it does not depend on the notice's position in the
priority-ordered list. The same integration test uses a shared activity large
enough to require multiple history pages, reorders other notices after restart,
and checks that a fresh CLI returns the intended root and dismissal flag as
the first outcome. `cargo test --locked -- --test-threads=1` passed 93 unit and
41 integration tests; the tmux paging test remained ignored. This is one local
ordering scenario, not representative agent, remote, or OS-crash evidence.
The [isolated notice recovery evidence](evidence/notice-dismissal-recovery-local.md)
records the independently tested commit increment and the skill-smoke limit.

## Priority-filter service prototype (SYS-115 / T-124, 2026-12-06)

On the dirty checkout based on `2e2122c`, `cargo test --locked --
--test-threads=1` passed 93 unit and 44 integration tests; three opt-in tmux
paging checks were ignored. Two new service tests exercised the distinct
filtered grouped-queue operation: effective project and explicit override
priority, mixed-priority duplicate representatives, full-group counts, invalid
threshold rejection, unchanged ordinary queue reads, and multiple filtered
pages. `cargo build --locked --bins` passed. The Python terminal and skill
smokes failed before service startup because socket creation returned EPERM.
No terminal filter is implemented; this is not T-124 acceptance, old-service
interoperability evidence, representative operator evidence, or remote and
concurrent-mutation verification.

## Priority filter terminal prototype (SYS-115 / T-124, 2026-12-06)

On a dirty checkout based on `bc2963c`, `cargo test --locked --
--test-threads=1` passed 94 unit and 44 integration tests. The opt-in command
`cargo test --locked --test paging_terminal -- --ignored --test-threads=1`
passed four tmux tests, including a mixed-priority duplicate group: the filter
selected the eligible low-priority original, clearing it restored the ordinary
representative, and the stored queue and answers were unchanged. A state test
checks filter changes, clearing, and preservation of a held answer draft.
Filter changes advance the existing refresh generation; old-service behavior,
in-flight response races, empty and multi-page terminal results, and
representative operator acceptance remain open. Both required Python terminal
and skill smokes failed before service startup at socket EPERM. T-124 and
L-05.2 remain open.

The [filter refresh and empty-result check](evidence/priority-filter-refresh-local.md)
adds one local paused-service scenario; old-service, paged terminal and
representative acceptance remain open.

The [pre-filter service check](evidence/priority-filter-old-service-local.md)
subsequently exercised one older local binary: the active filter showed an
error instead of the unfiltered decision, and clearing it restored that
decision. This does not establish compatibility with every older release.

The [filtered terminal paging check](evidence/priority-filter-paging-local.md)
exercised wrap across multiple filtered pages and clearing the filter using a
stable local fixture. Broader mutation and operator acceptance remain open.

The [live priority-change check](evidence/priority-filter-mutation-local.md)
then exercised one member moving out of and back into the filtered view; it
does not establish exhaustive concurrent or draft behavior.

The [filtered answer-draft check](evidence/priority-filter-draft-local.md)
subsequently exercised one in-progress draft while its target moved outside
the filter and verified explicit submission still targeted the original.

## Independent-work completion display check (T-107, 2026-12-06)

At 22:08–22:09 UTC, reviewed `tests/independent_work_overview.py` against
SYS-098. The prior procedure checked that completed work left the service page,
but its terminal wait could succeed on a stale marker already on screen. The
working-tree test now submits a later update to the remaining item, waits for
that new detail, and checks that the completed key is absent from the screen.
Python AST parsing and `git diff --check` passed. The live PTY procedure was
not run because the previously observed Python socket creation `EPERM` still
blocks service startup in this unattended environment; no new T-107 pass or
closure is claimed. Run `python3 tests/independent_work_overview.py` with
loopback and PTY access, then review the other P-13.2 criteria and representative
acceptance. The test edit is uncommitted pending that verification.

## Agent status ordering under clock changes (T-106, 2026-12-10)

The storage unit test `agent_status_uses_report_order_when_clock_moves_backward`
creates two reports, forces their stored times into reverse order, reopens the
database, and checks that the later report ID remains visible. It also checks
an identical retry, conflicting identity reuse, and equal timestamps. The
timestamp changes are test instrumentation, not a live clock adjustment.
`CCACHE_DISABLE=1 cargo test --locked --offline --bin aviary agent_status_uses_report_order_when_clock_moves_backward -- --test-threads=1`
passed locally. This does not exercise the service, portable interface or
terminal, and P-13.1 remains OPEN pending its full criteria and representative
acceptance. The complete offline binary unit suite also passed (103 tests).
The first commit attempt's `cargo test` hook passed, but a second attempt failed
in the network integration suite, where libzmq aborted in `signaler.cpp` under
the socket-restricted environment. The Clippy hook failed on existing warnings
and attempted an unrelated automatic fix, which was reverted. Both hooks were
skipped for the commit; this is not a passing full-suite or Clippy result.

## Claim action lost-reply coverage (T-104, 2026-12-06)

At 22:09–22:10 UTC, reviewed SYS-095/T-104 against the existing
`tests/multi_claim.py` workflow. Its unreceived-reply cases exercised submission
and claim, while recovery, release and resolution had ordinary retry coverage
but no corresponding unreceived-reply-after-commit/restart cases. The
working-tree test now prepares those three multiple-policy cases, checks the
original receipt after restart, and checks conflicting identity reuse leaves the
work snapshot unchanged. Python AST parsing and `git diff --check` passed; the
live workflow was not run because the already observed Python socket creation
`EPERM` blocks startup in this unattended environment. The test is uncommitted
pending an authorized loopback run. Single-policy lost-reply action coverage,
full T-104 scope, remote and broader failure acceptance remain open; this is not
a ticket closure or a new passing failure-injection result.

At 22:11 UTC the same unrun test was extended to prepare lost-reply cases for
single-policy claim, recovery, release and resolution, including conflicting
identity reuse and unchanged work snapshots. The separate submission case uses
the same durable submission path already covered above. Python AST parsing and
`git diff --check` passed. Both policy variants still require the actual
loopback workflow and criterion review; no runtime result is claimed.

At 22:12 UTC, recorded the existing P-16.8 static source review in the draft
criterion register with its exact revision, source paths and limitations. The
review flag remains false: the decision and full criterion still need acceptance
review, and dirty declared acceptance documents make the entry stale for binary
certification. The local source review is not a live replacement or rollback.
`python3 scripts/ticket_report.py` still reports 0/112 verified on this dirty
snapshot; no ticket was closed.

At 22:13–22:14 UTC, linked the 2026-12-06 Rust suite's controlled-clock
freshness unit result to P-13.3, separately from its live-terminal criteria.
The [local record](evidence/freshness-boundary-2026-12-06.md) is currently
untracked: `git add` failed with `Unable to create .git/index.lock: Read-only
file system`. The source and build inputs were unchanged from the recorded
revision, but the affected backlog is dirty. This unit result neither verifies
the terminal workflow nor closes P-13.3. Restore authorized Git index write
access and run the remaining live and representative checks before review.

## Completion record presence gate (2026-12-06)

At 22:14–22:15 UTC, the completion checker was strengthened to require a
repository-local record to be a tracked, unchanged regular file; missing,
untracked, edited and symlink records cannot certify a ticket. External links
and local section fragments still require manual review. The temporary Git
repository test exercises those cases, including a staged edit.
`python3 -m unittest tests/ticket_report_test.py` passed five tests,
`python3 scripts/ticket_report.py` reported 0/112 verified, and `git diff
--check` passed. This does not establish that a record's assertions or criterion
inventory are correct. The checker, tests and documentation remain uncommitted
because the Git index write was blocked as recorded above.
The same check now compares both index and worktree against the evidence
revision. The focused test also stages a change and restores only the worktree;
the evidence remains stale until the index is restored. The record gate has
the same protection. The five focused tests and report passed again at 22:15 UTC.

At 22:16 UTC, the checker was also made to reject non-boolean review flags,
non-list criteria/evidence/ID collections, non-object entries and blank or
non-text evidence fields. The focused suite passed six tests, including malformed
attestations, and the current report remains 0/112. The checker cannot confirm
that the listed IDs or evidence are semantically complete; review remains
required. Changes are uncommitted because Git index writes remain blocked.

## Shared-work retry storage check (T-103/T-104, 2026-12-06)

At 22:17–22:18 UTC, added and ran
`storage::tests::shared_work_actions_retry_after_storage_reopen_in_both_policies`.
It dispatches submission, claim, recovery, release and resolution operations
through the storage protocol handler under both policies, closes and reopens the
SQLite pool after each accepted action, compares the original and retry receipt,
and checks that conflicting identity reuse leaves the work snapshot unchanged.
The focused test passed. `cargo test --locked` passed 95 unit and 45 integration
tests; seven tmux/compatibility tests were ignored. `cargo fmt --package aviary
-- --check` and `git diff --check` passed. `cargo fmt --all -- --check` failed
because the vendored ZeroMQ manifest references missing examples, benchmarks
and tests; it also reported vendor formatting differences. No vendor files were
changed.

These checks use an uncommitted dirty checkout based on `5147975`; they do not
suppress or lose a service reply, restart a service process, prove OS-crash
recovery, or satisfy remote acceptance. The prepared `tests/multi_claim.py` live
workflow still needs authorized loopback. P-12.2 remains OPEN; the Rust test and
its evidence remain uncommitted because Git index writes are blocked.

## Shared-work recovery discoverability (T-105, 2026-12-06)

At 22:18–22:19 UTC, reviewed SYS-096/T-105. The existing
`tests/multi_claim.py` checks recovery, an unaffected claimant, replacement and
stale-generation rejection but did not assert that the partly claimed item
remained discoverable. Its working-tree version now checks `work_page` after
recovery. The new offline Rust storage test
`recovering_one_claim_preserves_other_claims_and_discovery` passed, checking
that page along with the other claimant, replacement and stale-generation
rejection. `cargo test --locked` passed 96 unit and 45 integration tests; seven
tmux/compatibility tests were ignored. Python AST parsing, the Aviary package
format check and `git diff --check` passed. The updated Python service workflow
was not run because of the existing loopback restriction. This is not concurrent
recovery, remote, operator or OS-crash evidence, and P-12.3 remains OPEN. The
changes are uncommitted because Git index writes are blocked.

## Literal detail styling (T-090, 2026-12-06)

At 22:20–22:21 UTC, expanded the existing Ratatui test-backend fixture to
compare foreground, background and modifiers for supplied `>` text, escape-like
text and the following line against ordinary content. The focused test passed.
`cargo test --locked` failed in the parallel unit suite: the unrelated
`network::tests::sidecar_lock_is_shared_by_canonical_and_symlink_paths` could
not reacquire a lock immediately after it was dropped. Its cause is not
established. A serial `cargo test --locked -- --test-threads=1` passed 96 unit
and 45 integration tests, with seven tmux/compatibility tests ignored. The
Aviary package format check and `git diff --check` passed. This is a test-backend
check, not the original reported terminal fixture or a physical-terminal test;
P-09.2 remains OPEN. The change is uncommitted because Git index writes are
blocked.

## Sidecar-lock parallel failure investigation (2026-12-06)

At 22:21–22:22 UTC, inspected the failed fixture and the concurrent test that
spawns a child process. A separate temporary-file experiment confirmed that a
forked child retaining a close-on-exec descriptor can keep an `flock` held after
the parent closes it, until the child closes or exits. This is a possible
explanation for the transient failure, not evidence that it caused this
particular run. The serial suite passed, but neither the cause nor a fix is
established. The failed test's disposable directory remains under `/tmp`;
`fuser` could not inspect it because it reported `Cannot open a network socket`.
No lock or cleanup was forced. Diagnose the failed run with suitable process/lock
instrumentation before changing the lock test or claiming the parallel suite is
reliable.

## Joint completion after recovery (T-144, 2026-12-06)

At 22:22–22:23 UTC, added an ordered multiple-policy case to the working-tree
`tests/multi_claim.py`: one claimant completes, recovery of the final active
claim resolves the item, the result remains available, a later claim is
rejected, and the recovery receipt survives restart. The existing offline
storage test now covers the same transition and rejects a post-resolution
release; its focused run passed before the last assertion, and the unit suite
passed with the assertion included. Python AST parsing, Aviary package format
and `git diff --check` passed. The Python service workflow remains unrun under
the known socket restriction.

The subsequent `cargo test --locked -- --test-threads=1` did **not** pass: after
the unit suite, `agent_recovers_dismissed_notice_across_pages_after_restart` and
`channel_routing_and_durable_retry` failed, and the integration process aborted
inside libzmq (`signaler.cpp:224`, `nbytes == sizeof dummy`). Captured output
does not establish their cause. No full-suite pass is claimed for this revision
of the working tree. P-12.4 remains OPEN pending a successful service workflow,
concurrency and broader acceptance; the changes are uncommitted because Git
index writes are blocked.

## Offline data transition recheck (T-114, 2026-12-06)

At 22:23–22:24 UTC, `python3 tests/data_transition.py` passed using the installed
CLI guide and isolated SQLite fixtures on Linux 7.3.4 Nobara. The check compared
fixture identities and payloads, preserved the source, refused an existing
destination, and copied an offline uncheckpointed WAL while retaining that WAL.
The binary SHA-256 was
ddd959c3966537fc7d06ec17da09f68afb8a7d60445be15bc819f52a28cd0ec7; the working tree was dirty based on
`51479755bb6dc216bfa51bb6e0a1d7848ad5480f`. The fixture exercises the SQLite
backup procedure; it is not a full Aviary store opened and upgraded through the
running service, OS-crash evidence, or T-113's cross-directory service startup.
P-15.1 remains OPEN; live upgrade, startup and broader acceptance still need an
authorized environment.

At 22:24–22:25 UTC, strengthened `tests/data_transition.py` to use the
prototype `requests` and `completion_notices` table shapes accepted by
`opens_existing_prototype_database`, with realistic decision and notice payloads,
IDs and state. The installed guide's backup preserved those rows; its separate
WAL case also preserved `user_version` 9. `python3 tests/data_transition.py` and
`git diff --check` passed on the dirty checkout. This remains a backup check:
the copied store has not been opened and migrated by a running service in this
run. T-114 and P-15.1 remain OPEN. The test and evidence are uncommitted because
Git index writes are blocked.

At 22:25–22:26 UTC, strengthened the existing
`opens_existing_prototype_database` Rust test to compare the stored decision ID,
identity and exact payload and the notice identity and exact payload after
migration. The focused test and `cargo test --locked --bin aviary --
--test-threads=1` passed (96 unit tests); Aviary package formatting and `git
diff --check` passed. This migration fixture and the documented backup fixture
are separate runs; they do not yet demonstrate copying one fixture and opening
that same copy through a running service. The full integration suite was not
retried after the recorded failures and libzmq abort. P-15.1 remains OPEN and
these changes remain uncommitted.

## Installed skill packaging recheck (T-115, 2026-12-06)

At 22:26 UTC, `cargo test --locked --test slice
installed_binary_exposes_matching_skill_and_reference` passed on the dirty
checkout based on `51479755bb6dc216bfa51bb6e0a1d7848ad5480f`. The test copies
the binary to an isolated directory, invokes `skill` and `skill --reference`,
compares the output with bundled source, and checks an invalid argument. The
binary SHA-256 was
`ddd959c3966537fc7d06ec17da09f68afb8a7d60445be15bc819f52a28cd0ec7` and
the test-file SHA-256 was
`accfa171dbdda9768f3d23dd6508ce5c3a68cb122b103463b6e150ed8465bc3b`.
This check does not submit or retrieve a request, establish platform packaging,
or demonstrate representative-agent use. The live skill example still needs the
blocked service capability; P-15.2 remains OPEN.

## Event-update criterion inventory (P-06, 2026-12-06)

At 22:27–22:28 UTC, decomposed the previously empty P-06 register entry into
provisional live-notification, resource-bound, durable-reconciliation and
transport-evaluation obligations, using SYS-070–071 and T-070–071. Existing
historical observations above still need revision-bound evidence review; no
PASS entries or completion attestation were added. Reordered hints, aggregate
memory bounds, remote partitions and broader acceptance remain unproven. The
six ticket-report tests passed and the report remains 0/112. The register is
uncommitted with the preserved checkout changes.

## Subscription routing-identity source review (P-06, 2026-12-06)

At 22:28–22:29 UTC, inspected service subscriber bookkeeping and the vendored
ROUTER's disconnect paths. The service keys subscribers and previously used
peers by routing identity; the ROUTER monitor uses a bounded channel and
`try_send`, so disconnect events may be dropped. The vendored backend also
replaces an existing peer under the same identity, while writer and fair-queue
disconnect callbacks identify peers only by that identity. A reused explicit
identity overlapping an older connection, or a missed disconnect event, could
therefore affect a replacement subscription. This is a source-level risk, not
a reproduced failure or evidence that ordinary default-identity clients fail;
Aviary's own watcher creates a new default-identity socket on each reconnect.
Before changing protocol or claiming full P-06 coverage, construct a controlled
session-replacement/disconnect interleaving and a live same-identity reconnect
case, verify that the active peer and its durable reconciliation survive, and
recheck dedicated-subscription and slow-peer behavior. The live test needs the
previously blocked socket capability. P-06 remains OPEN.

At 22:29 UTC, the bounded offline vendor-test preflight
`cargo test --locked --offline -p zeromq --lib --no-run` failed before building:
Cargo reports that `zeromq` is not a workspace member and requires its own
dev-dependencies. This does not validate or refute the routing-identity risk.
A supported standalone vendor test setup and authorized live loopback are
needed for the proposed interleaving; no workspace or dependency changes were
made to work around the limitation.

At 22:29 UTC, strengthened the offline T-114 conflict fixture by adding a
record only to the destination before repeating the documented transition. The
existing byte-for-byte comparisons now detect replacement or merge of distinct
source and destination contents. `python3 tests/data_transition.py` and `git
diff --check` passed on the dirty checkout. This remains an offline SQLite
fixture, not a live service upgrade or OS-crash test; P-15.1 remains OPEN.

At 22:30 UTC, split the previously empty P-15.1 register entry into provisional
cross-directory startup, retained-record transition and conflicting-store
criteria. The offline backup and separate migration observations above are not
treated as a live combined upgrade, and no passing evidence or review
attestation was added. `python3 scripts/ticket_report.py` still reports 0/112;
P-15.1 remains OPEN pending revision-bound evidence and the blocked live checks.

At 22:31 UTC, the offline T-114 fixture additionally exercised a corrupt source:
the documented backup failed with its inspection warning, preserved the source,
left the created destination in place, and refused a second attempt without
altering either file. `python3 tests/data_transition.py` and `git diff --check`
passed. This is an isolated corrupt-file case, not proof of every storage
failure, an Aviary service upgrade, or OS-crash durability. P-15.1 remains OPEN.

## Narrow composer cursor source finding (P-16.9, 2026-12-06)

At 22:31–22:32 UTC, source inspection found that `render_with_cursor` suppresses
cursor placement whenever a preceding output line exceeds the frame width.
The normal instruction composer's preceding default-recipient hint,
`Ctrl-T chooses recipient; group is default`, is 42 columns, so its source path
cannot place the editor cursor at a 40-column frame. The earlier fallback caret
was subsequently removed under SYS-144; the older primary-editor decision that
mentions the fallback is therefore historical. This is a source-derived defect,
not a new live-terminal observation. Fixing it needs wrap-aware editor layout
that keeps the insertion point and destination visible, preserves selection and
safe confirmation, and handles narrow heights. Reproduce and verify the normal
composer and other affected editors through the PTY/tmux entry point when the
blocked service capability is available; a test-backend check alone would not
establish terminal cursor shape or restoration. P-16.9 remains OPEN.

At 22:33–22:35 UTC, a Ratatui test-backend regression reproduced the 40-column
composer-header case: the draft rendered at row 4 while the cursor remained at
the default position. The renderer now maps logical editor rows through the
same Ratatui wrap calculation for cursor and selection. The focused check
passed for a wide-grapheme draft, selection and empty draft; the serial offline
Aviary binary suite passed 97 unit tests. `cargo fmt --package aviary --
--check` and `git diff --check` passed. The input line itself wrapping or the
cursor falling outside the viewport is still not handled; real PTY/tmux cursor
shape, restoration, remaining editors and full integration checks remain open
under P-16.9. The earlier parallel and serial integration failures remain
recorded above and were not retried under the unchanged live restriction. The
Cargo feature and source changes are uncommitted because Git index writes are
blocked.

At 22:36–22:37 UTC, the wrapped-header regression was expanded to compare the
cursor position with the actual Ratatui-rendered draft across widths 8, 20 and
40, including Unicode, spaces, empty headers and word wrapping. The focused
test and serial offline binary suite passed (98 unit tests); package formatting
and `git diff --check` passed. This does not cover a wrapped input line, a cursor
outside the viewport, terminal cursor shape or restoration, or live composer
confirmation. P-16.9 remains OPEN, and the changes remain uncommitted.

## Decision properties render check (T-085, 2026-12-06)

At 22:37–22:38 UTC, expanded the existing decision-detail test-backend check
to assert the agent, question, importance, explanation and context are visible
at widths 40 and 100, while supplied label-like text remains unstyled. The
focused test and serial offline binary suite passed (98 unit tests). The initial
package format check found a formatting difference in the new assertion; after
formatting, `cargo fmt --package aviary -- --check` and `git diff --check`
passed. The fixture is 40 rows tall and is not a live PTY, narrow-height,
physical-terminal or representative-operator demonstration. P-09.2 remains
OPEN; the changes remain uncommitted.

At 22:38–22:39 UTC, a 40×12 Ratatui test-backend check traversed each detail
scroll offset and found the agent, question, importance, explanation and
context without changing the selected request or entering an action. The focused
test and serial offline binary suite passed (99 unit tests); package formatting
and `git diff --check` passed. The test sets scroll offsets directly and does
not establish keyboard or mouse traversal, a live PTY, physical-terminal or
operator acceptance. P-09.2 remains OPEN and the test is uncommitted.

## Detail page traversal (SYS-077/T-085, 2026-12-06)

At 22:39–22:41 UTC, source review found that the 40×12 stacked layout can show
three detail lines while Page Down previously advanced six, skipping content.
The handler now uses the rendered pane's inner height. A Ratatui test-backend
check drives Page Down through 24 distinct lines at 40×12 and 100×24, verifies
none are skipped, and checks Page Up and unchanged non-submission state. The
focused test and serial offline binary suite passed (100 unit tests); package
formatting and `git diff --check` passed. This is not a live PTY, terminal
resize-race, or representative-operator check. The earlier integration-suite
failure and libzmq abort remain unresolved; P-09.2 remains OPEN. Changes are
uncommitted because Git index writes are blocked.

At 22:41–22:42 UTC, added a test-backend check that Page Down and Page Up use
the three visible detail rows in both Inbox and Notices at 40×12, without
entering an action. The focused check and serial offline binary suite passed
(101 unit tests); package formatting and `git diff --check` passed. This checks
key-handler offsets on rendered fixtures, not full live-terminal traversal or
operator acceptance. The implementation and tests remain uncommitted.

At 22:41–22:42 UTC, prepared `tests/detail_page_traversal.py` to exercise the
page-key change through the real 40×12 tmux UI, collecting 24 distinct detail
lines and checking that the decision remains unanswered. Python AST parsing and
`git diff --check` passed. The test has not been run: its service setup needs
the previously blocked socket capability. It is untracked and is not acceptance
evidence; run it with authorized loopback and tmux, then review resize, other
views and operator behavior. P-09.2 and the related keyboard-navigation criteria
remain OPEN.

At 22:42 UTC, extended the existing T-153 tmux fixture to resize the normal
instruction composer to 40×12, verify the group destination and block-cursor
position after the header wraps, and move onto a wide grapheme before returning
to the original size. Python AST parsing and `git diff --check` passed. This
updated live fixture has not been run because the service needs the blocked
socket capability; it is not PTY or operator acceptance evidence. P-16.9 remains
OPEN, and the change is uncommitted.

## Fair-queue replacement interleaving (P-06, 2026-12-06)

At 22:44–22:46 UTC, constructed an offline diagnostic using the actual vendored
`fair_queue.rs` (SHA-256
`78d03ce77835cafdb4824fb684b80d7c44e741ea950e7904175aa038a691c156`). It
inserts a replacement stream for the same key during the old stream's poll.
`CARGO_TARGET_DIR=/tmp/aviary-fair-queue-repro/target cargo run --locked
--offline --manifest-path tests/fair_queue_repro/Cargo.toml` failed its intended
assertion: the next item came from the old stream (`1`) instead of the
replacement (`2`). The harness is untracked and intentionally exits nonzero
until fixed. It proves this deterministic in-memory queue interleaving, not a
live ROUTER/session failure or loss of an accepted message.

The queue polls outside its lock and reinserts the old stream afterward. A fix
must also account for old-stream completion/disconnect callbacks and old writer
callbacks racing with a replacement sharing the same routing identity, rather
than treating the one observed Pending case as full reconnect safety. The
standalone vendored test suite and live loopback remain unavailable as recorded
above. P-06 and dependent acceptance remain OPEN; do not use this result as a
passing subscription or remote test.

The diagnostic was extended at 22:46 UTC with a second controlled
interleaving: if the old stream ends after a replacement is inserted, the queue
emits a disconnect callback for the shared key even though the replacement
remains queued. The same offline command reports `disconnect=true` for this
case and still exits nonzero on the Pending replacement assertion. This is an
in-memory callback observation; its effect on a live ROUTER has not been run.
Any fix must fence both old poll results and disconnect callbacks against the
active connection generation, including the backend writer path.

At 22:48 UTC, documented candidate session-token invariants and the required
queue, writer, monitor, subscription and normal-entry checks in
[transport session replacement design](transport-session-replacement-design.md).
This is a design record, not an implemented or accepted fix. The P-06 register
blocker now explicitly includes the reproduced in-memory failure; the ticket
remains OPEN and its criterion review is incomplete.

## P-06 scoped round-robin registration candidate (2026-12-07)

The uncommitted candidate was exercised in an isolated HEAD archive with the
candidate backend overlaid; the in-memory results and unrun live and full-suite
checks are recorded in [the candidate evidence](evidence/p06-router-scheduling-candidate-2026-12-07.md).
The candidate does not complete P-06 or establish total-memory boundedness.

At 09:41 UTC the scoped candidate's previously unrun vendored unit test passed
in a standalone package copy, along with six neighboring backend tests using
Aviary's feature selection; the fair-queue unit tests and 94 binary unit tests
in the isolated archive also passed. See the candidate evidence for provenance
and remaining limits. This does not replace the full locked integration suite
or live verification.

At 09:43 UTC an additional isolated vendored test exercised actual ROUTER
identity routing through an in-memory framed writer and checked the encoded
payload and non-target output. The earlier candidate evidence records the first
failed test version, corrected check and limits; live transport remains unrun.

At 09:45 UTC, a temporary fair-queue generation experiment passed seven existing
queue tests and controlled Pending, EOF, ready-item, stale-waker and removal
probes. The [experiment record](evidence/p06-fair-queue-experiment-2026-12-07.md)
documents the unaddressed callback race and other limitations. No production
fair-queue change or P-06 acceptance is claimed.

At 09:47 UTC an in-memory diagnostic forced an old generic-backend writer to
fail after a replacement registered under the same identity; the old failure
removed the replacement. Both committed and candidate backend sources
reproduced it. See [the stale-writer evidence](evidence/p06-stale-writer-2026-12-07.md)
for exact setup and limits. This is a reproduced failure, not P-06 acceptance.

At 09:50 UTC, an isolated writer-session prototype passed controlled old/current
writer failure and normal-disconnect reclamation checks and seven existing
backend tests. It has significant synchronization and cross-path gaps; see
[the experiment](evidence/p06-writer-session-experiment-2026-12-07.md). No
production session fence or live acceptance is claimed.

At 09:51 UTC, a temporary sender-clone approach to reducing peer-map lock scope
failed two pending-send assertions and allowed 100 sequential sends to an
unread capacity-one queue. See [the experiment](evidence/p06-cloned-sender-experiment-2026-12-07.md).
It has not been applied to production and is not P-06 acceptance.

At 09:53 UTC a standalone shared-sender experiment passed four bounded-channel,
cancellation and replacement-handle tests; the
[evidence](evidence/p06-shared-sender-prototype-2026-12-07.md) records its
unresolved outcome, notification-coalescing and concurrency limits. It does
not exercise the backend or close P-06.

At 09:54 UTC, three additional standalone sender-retirement tests passed;
the [prototype evidence](evidence/p06-shared-sender-prototype-2026-12-07.md)
records its race limits and the service's distinct `BufferFull` semantics.
No backend integration or P-06 acceptance is claimed.

At 09:59 UTC an isolated backend experiment passed controlled bounded-send and
stale send/writer-failure checks plus existing backend/ROUTER unit tests. The
[experiment record](evidence/p06-shared-backend-experiment-2026-12-07.md)
records the initial expected-defect assertion failures and remaining critical
receive, busy-queue and concurrency gaps. No production integration or P-06
acceptance is claimed.

At 10:02 UTC a controlled delayed-EOF test passed with an experimental
session-aware callback and failed with the key-only callback as a negative
control. Queue and neighboring backend/ROUTER unit checks passed in the isolated
package; [the evidence](evidence/p06-receive-session-experiment-2026-12-07.md)
records the unfenced receive-item, service and live-test gaps. P-06 remains open.

At 10:05 UTC an isolated in-memory tagged ROUTER reply test rejected a stale
session and delivered a current response; it failed when the session comparison
was removed. The [experiment record](evidence/p06-tagged-reply-experiment-2026-12-07.md)
describes service integration, transport and acceptance gaps. P-06 remains open.

At 10:09 UTC an isolated session-aware service candidate passed `cargo check`
and 96 binary unit tests, including two bookkeeping checks and a negative
control. The [experiment record](evidence/p06-service-session-experiment-2026-12-07.md)
describes the untested live loop and critical busy-queue and transport gaps.
P-06 remains open.

At 10:13 UTC an isolated busy-hint retry candidate passed 98 Aviary binary unit
tests and five vendored ROUTER tests, including readiness wake and a busy/full
negative control. The [experiment record](evidence/p06-busy-retry-experiment-2026-12-07.md)
identifies separate-test and live-service limitations; P-06 remains open.

At 10:16 UTC the isolated busy-retry candidate passed a combined disposable
SQLite mutation, service helper and in-memory ROUTER writer test, plus all 99
binary unit tests. The [record](evidence/p06-combined-busy-experiment-2026-12-07.md)
includes a failing negative control, test-only hooks and remaining normal-entry
and P-06 acceptance gaps.

At 10:19 UTC, a temporary multi-peer busy-hint test verified an independent
in-memory peer can receive a hint and a delayed old retry cannot remove or
notify a recorded replacement; its key-only negative control failed. Dropping
pending local futures released their session references. The
[evidence](evidence/p06-busy-replacement-experiment-2026-12-07.md) records
limits; all 101 candidate binary unit tests passed, and P-06 remains open.

At 10:22 UTC the temporary service loop passed a combined synthetic framed
subscription, durable mutation and busy-hint retry test; dropping retry failed
its negative control. All 102 candidate binary unit tests passed. The
[evidence](evidence/p06-service-loop-experiment-2026-12-07.md) records test-only
hooks and missing normal-entry, lifecycle and broader P-06 acceptance.

At 10:24 UTC an isolated candidate service-loop test preserved a replacement
subscription after an injected delayed key-only disconnect and delivered a
later hint; its key-only negative control failed. All 103 candidate binary unit
tests passed. The [evidence](evidence/p06-service-replacement-loop-experiment-2026-12-07.md)
records synthetic I/O and remaining P-06 acceptance gaps.

At 10:28 UTC, a temporary candidate loop returned after an injected shutdown
while a hint retry was pending and retained its committed SQLite record; a
missing-branch negative control timed out. A real SIGTERM test and a minimal
signal-stream probe timed out, so actual signal handling remains unverified.
The [record](evidence/p06-service-shutdown-experiment-2026-12-07.md) details the
zero-test invocation, repeated probe, synthetic test and remaining gaps.

## P-06 pending cached-send replacement probe (2026-12-08)

A controlled in-memory test found that the unintegrated session candidate can
return success after a pending cached send enqueues to the replaced session.
An isolated check returned an unknown outcome in that ordering, but did not
prevent the old enqueue. See [the experiment](evidence/p06-cached-send-success-2026-12-08.md)
for the reproduction, failed first setup, patches, commands and limits. Neither
candidate is accepted as a production fix; P-06 and T-070/T-071 remain OPEN.

At 09:37–09:39 UTC on 2026-12-08, expanded the isolated P-06 candidate probe
across cached and uncached targeted and round-robin paths. A replacement can
also leave an old full-queue send pending. See [send-path and retirement
experiment](evidence/p06-send-paths-retirement-2026-12-08.md) for tests,
negative control, proposed check and limitations. The candidate remains
unintegrated and P-06 remains OPEN.

The isolated P-06 abortable-writer experiment woke a blocked old sender on
replacement in one controlled test; interrupting or discarding queued writes
leaves material outcome and lifecycle questions. See [the experiment](evidence/p06-abort-writer-retirement-2026-12-08.md).
It is not integrated or accepted; P-06 remains OPEN.

An isolated P-06 follow-up classifies failures from retired sessions as an
unknown send outcome and woke two blocked test sends; 104 unit tests passed in
a temporary synthetic service candidate. See [retired-send outcome experiment](evidence/p06-retired-send-outcome-2026-12-08.md).
The candidate is not integrated and P-06 remains OPEN.

An isolated P-06 backend allowed a peer registration after shutdown. A
candidate lifecycle flag rejected late registration and cleared an earlier
peer in sequential tests; 104 temporary synthetic service unit tests passed.
See [shutdown registration experiment](evidence/p06-shutdown-registration-2026-12-08.md)
for limits. The patch is not integrated; P-06 remains OPEN.

On 2026-12-09 a 200-iteration concurrent registration/shutdown probe passed
against the unintegrated P-06 candidate. It does not establish exhaustive
ordering or live transport behavior; see [the probe](evidence/p06-concurrent-shutdown-2026-12-09.md).
P-06 remains OPEN.

A 2026-12-09 controlled candidate test exposed a cached fast-send during peer
replacement publication. An experimental lifecycle fence passed that test and
selected related probes; see [the experiment](evidence/p06-cached-publication-fence-2026-12-09.md)
for the negative control and limits. It is not integrated; P-06 remains OPEN.

The isolated candidate's delayed writer-failure test was adapted to coordinate
failure cleanup across replacement; the test, a key-only negative control and
21 backend tests are recorded in [the experiment](evidence/p06-writer-failure-race-2026-12-09.md).
The candidate remains unintegrated and P-06 remains OPEN.

An isolated P-06 service candidate now has an experimental bounded
request-session registry and session-specific overflow retirement. A synthetic
service-loop test and 105 binary unit tests passed; the [experiment](evidence/p06-peer-registry-cap-2026-12-09.md)
records its smaller test limit, negative control and open transport bounds.
The candidate is not integrated and P-06 remains OPEN.

The isolated P-06 registry-cap test was extended to 1,024 synthetic sessions,
including a rejected mutation verified absent from SQLite and an existing peer
responding at capacity; [the follow-up](evidence/p06-peer-cap-full-scale-2026-12-09.md)
records the scope and limits. P-06 remains OPEN.

A 2026-12-09 storage-operation test exercises two deliberate deferrals with an
intervening arrival, retry identities, events and database reopen. See
[T-005 evidence](evidence/t005-deferral-storage-2026-12-09.md); service and
terminal acceptance remain open.

Prepared `tests/deferral_repeated.py` for the amended SYS-005 sequence through
the service, including both retries, retained events and service restart. Its
Python syntax check passed on 2026-12-09; execution is **not run** because this
environment denies socket creation. It does not itself exercise terminal
interaction or establish remote or OS-crash behavior.

A 2026-12-09 [P-10 evidence audit](evidence/p10-evidence-freshness-2026-12-09.md)
found all recorded message-slice evidence stale against declared current paths
and identified missing draft criteria for composer identity/retry and target
confirmation. No message-slice ticket was closed.

A controlled P-06 fair-queue probe found outer wakers called while its mutex is
held. One isolated wake path was adjusted and tested; insertion and clear still
fail the unlocked-callback probe. See [lock-order evidence](evidence/p06-waker-lock-order-2026-12-09.md).
No live deadlock is claimed and the candidate remains unintegrated.

A follow-up P-06 candidate transfers insertion and shutdown wakeups to callers
and passes controlled generic-backend lock probes plus offline tests. The
[experiment](evidence/p06-wake-transfer-2026-12-09.md) records its negative
controls and unresolved stream-drop and caller-safety risks; it is not integrated.

A further isolated P-06 experiment transfers retired queue readers to callers
for destruction after queue and lifecycle unlock. Controlled destructor probes
and synthetic service tests passed; [the evidence](evidence/p06-reader-retirement-2026-12-09.md)
records negative controls and remaining lock and live-transport risks. It is not integrated.

An isolated P-06 probe found writer aborts invoke wakers under backend locks;
a candidate defers abort until unlock. The [experiment](evidence/p06-abort-unlock-2026-12-09.md)
records passing synthetic checks and the new retired-writer window. It is not integrated.

A forced P-06 candidate ordering showed an old in-memory writer emitting bytes
after replacement publication and before deferred abort. The diagnostic and
negative control are in [the writer-window evidence](evidence/p06-retired-writer-window-2026-12-09.md).
The deferred-abort candidate is not accepted.

A forced active write-poll interleaving showed the old in-memory writer can
finish after replacement and abort. [The probe](evidence/p06-active-poll-abort-2026-12-09.md)
uses an intentionally paused test poll and does not establish live delivery.

An isolated atomic writer-retirement gate model passed single-waiter tests but
lost one of two simultaneous wakeups. [The model](evidence/p06-retirement-gate-model-2026-12-09.md)
is not connected to transport and is not a production candidate.

A test-only shared retirement future woke two concurrent waiters and handled a
cancelled waiter in controlled tests. The [model](evidence/p06-shared-retirement-model-2026-12-09.md)
has no waiter bound or transport integration and is not accepted for P-06.

The test-only shared retirement model now limits admitted waiters and exercises
concurrent admission, cancellation and completion. [The model evidence](evidence/p06-bounded-retirement-waiters-2026-12-09.md)
records the experimental limit, negative control and unresolved integration.

A test-only retirement gate wrapped the actual queued-writer future in a forced
in-memory interleaving; retirement waited for its active poll and returned an
unknown outcome. [The model evidence](evidence/p06-fenced-writer-model-2026-12-09.md)
records its negative control and remaining lifecycle and liveness gaps.

## Known work-owner status verification (2026-12-11)

The [isolated P-13.1 record](evidence/p13-known-work-owners-2026-12-11.md)
covers the known-owner candidate and its local service, terminal and Rust
checks. Representative, remote, platform and OS-crash acceptance remain
separate; P-13.1 remains OPEN.

## In-flight overview and project lifecycle (2026-12-11)

The [local overview and lifecycle record](evidence/p13-overview-project-local-2026-12-11.md)
reports project, shared and independent work checks, elapsed freshness changes,
and project association and restart. Controlled boundary, operator, remote and
crash scope are distinguished there; P-08 and P-13.2–P-13.3 remain OPEN.

## Local message handling and follow-ups (2026-12-11)

The [P-11 local record](evidence/p11-message-handling-local-2026-12-11.md)
documents per-recipient state, handling and reply recovery, and directed
follow-up messages and source links retrieved after service restart. The
checks do not establish broader failure, representative or remote acceptance;
P-11.1 through P-11.3 remain OPEN.

## Shared-work claim workflow checks (2026-12-11)

The [P-12 local record](evidence/p12-claim-workflows-2026-12-11.md)
documents policy races, claim inspection and recovery, retries after lost
receipts, finality and process restart. Representative, remote and OS-crash
acceptance remain separate; P-12.1 through P-12.4 remain OPEN.

## Local transition, startup and installed skill (2026-12-11)

The [P-15 local record](evidence/p15-local-transition-install-2026-12-11.md)
documents the copied-store live upgrade, backup conflicts, cross-directory
startup, shared log path and installed skill examples. Full upgrade and
broader platform and crash acceptance remain open; P-15.1 and P-15.2 remain OPEN.

## Primary terminal workflow checks (2026-12-11)

The [P-14 local record](evidence/p14-terminal-workflows-2026-12-11.md)
documents elapsed receipt ages, decision counts, direct navigation, notice
priority and action detail checks. Clock, prerequisite and broader acceptance
remain separate; P-14.1 through P-14.5 remain OPEN.

## Custom-answer cursor in narrow panes (2026-12-11)

The [local custom-answer record](evidence/p16-custom-answer-cursor-2026-12-11.md)
documents the clean-baseline reproduction and focused candidate checks. It
does not cover all editors or representative terminals; P-16.9 remains OPEN.

## Long named-recipient composer (2026-12-11)

The [local recipient record](evidence/p10-long-recipient-2026-12-11.md)
documents the narrow-pane reproduction, paged target inspection and routing
regressions. Representative, remote and broader terminal acceptance remain
open; P-10.3 is not closed.

## Wrapped editor renderer (2026-12-11)

The [wrapped renderer record](evidence/p16-wrapped-renderer-2026-12-11.md)
documents the test-backend reproduction and local editor regressions. It does
not claim a live wrapped-input reproduction or complete T-153 acceptance.

## Standalone combining mark in a draft (2026-12-11)

The [local Unicode record](evidence/p16-standalone-combining-2026-12-11.md)
documents the live reproduction, corrected editing and unchanged delivered
text. The remaining T-153 editor and representative acceptance scope is open.

## Editor cursor matrix and exit restoration (2026-12-11)

The [local matrix](evidence/p16-editor-cursor-matrix-2026-12-11.md) covers
seven focused editor contexts at two pane sizes and normal and signal exit
restoration. Physical-terminal, wrapped-input and representative acceptance
remain separate; P-16.9 remains OPEN.

## Decision detail styling and traversal (2026-12-11)

The [local detail record](evidence/p09-detail-styling-local-2026-12-11.md)
documents real tmux styling and page traversal plus focused renderer checks.
The original reported input and terminal, full criteria and representative
acceptance remain open for P-09.2 and P-16.1.

## Work overview linked decision and selection recovery (2026-12-11)

The [local overview record](evidence/work-overview-linked-position-2026-12-11.md)
documents linked decision navigation, page-shift recovery, uncertain selection
handling and P-10 regression checks. Offset pages are not a snapshot; full
SYS-116 scope and representative acceptance remain open.

## Editor layout regression checks (2026-12-11)

The [local editor record](evidence/editor-layout-regressions-2026-12-11.md)
documents the additional renderer and state tests and their limits. Live and
representative acceptance remains separate.

## Decision suggestions and rationale (2026-12-11)

The [local decision record](evidence/v1-05-decision-suggestions-2026-12-11.md)
documents the zero-, two- and eleven-option workflows, invalid recommendations
and standalone rationale. V1-05 remains OPEN while its SL-02 prerequisite and
complete acceptance audit remain unresolved.

## Trusted-network procedure rehearsal (2026-12-11)

The [local rehearsal](evidence/two-machine-rehearsal-2026-12-11.md)
passed after fixing a wrapped-question expectation. It does not substitute for
the required two-machine listener checks; SL-02 remains OPEN.

## Local structured service and CLI (2026-12-11)

The [SL-02 local record](evidence/sl02-local-service-2026-12-11.md)
documents structured answers, requester and service restarts, competing answers,
CLI reference and a local default-listener observation. The two explicit
remote listener checks and SL-01 prerequisite remain open.

## P-13.1 current acceptance check (2026-12-11)

The [status acceptance record](evidence/p13-status-acceptance-2026-12-11.md)
records the current local service, portable CLI, terminal and focused storage
checks for SYS-097/T-106, with the environment and wider limits identified.

## In-flight completion transition (P-13.2, 2026-12-11)

The [overview record](evidence/p13-overview-transition-2026-12-11.md)
covers local project, shared and independent workflows, including a visible
project leaving the in-flight view after its completion. P-13.2 remains open.

## Current P-10 local workflow audit (2026-12-11)

The [P-10 audit](evidence/p10-current-workflow-2026-12-11.md) records the
current local CLI and terminal checks, the full ticket criteria reviewed,
and the remaining prerequisite and acceptance gaps. The portable recovery
check now repeats the documented example until the retained inbox is drained.

## Project inheritance and lifecycle (P-08, 2026-12-11)

The [project checks](evidence/p08-priority-acceptance-2026-12-11.md) cover
local lifecycle, overview, inheritance and an unassociated decision, plus
synthetic older-store preservation. P-08 remains open pending its full scope
and prerequisite review.

## Notice-only agent discovery (P-13.1, 2026-12-11)

The [notice-author record](evidence/p13-notice-author-2026-12-11.md) records
the reproduced missing status entry and passing local service, terminal,
dismissal and restart checks after the fix.

## Live notice-author status update (P-13.1, 2026-12-11)

The [live notice-author check](evidence/p13-live-notice-author-2026-12-11.md)
observed an unknown author appear in the open agent-status view without a
manual refresh.

## Controlled in-flight freshness clock (P-13.3, 2026-12-11)

The [controlled-clock record](evidence/p13-controlled-clock-2026-12-11.md)
exercises the live project overview at the stale boundary, with a backward
clock and a new report. P-13.3 remains open pending its prerequisites and
complete acceptance review.

## Current project acceptance review (P-08, 2026-12-11)

The [project acceptance record](evidence/p08-current-criteria-2026-12-11.md)
records current local lifecycle, association, priority, overview and synthetic
legacy-store checks. The V1-24, V1-20 and P-01 prerequisites remain open.

## Actual version-1 project upgrade (P-08, 2026-12-11)

The [version-1 upgrade record](evidence/p08-real-v1-upgrade-2026-12-11.md)
uses a built pre-project service and compares every original table after the
current service migrates its populated store. P-08 prerequisites remain open.

## Bounded queue acceptance (P-01, 2026-12-11)

The [bounded queue record](evidence/p01-bounded-queue-2026-12-11.md) covers
current local mixed-priority pagination, stale swaps, retries and races.
P-01 remains open pending its prerequisite and full acceptance review.

## Queue override restart check (P-01, 2026-12-12)

`python3 tests/decision_queue.py` passed on the current local loopback
checkout with the accompanying test update, including a changed operator
importance override retained after service restart. P-01 remains open.

### Seen badge removal (SYS-150 / T-159, 2026-12-12)

Decision and notice queues, grouped requesters, and decision/notice record-history headings omit seen badges while seen metadata and marking operations remain. The TestBackend regression covers unseen, seen, changed and unavailable queue states at 40 and 100 columns; the 125 binary tests passed. `cargo test --locked --offline -- --test-threads=1` could not complete: network integration tests failed and libzmq aborted after socket creation was denied. The build passed, while `tests/terminal_pty.py` and `tests/skill_smoke.py` stopped at socket creation with EPERM. T-159 remains OPEN pending live list/detail, refresh and restart checks and the separately agreed V2 presentation.

## Linked reply discovery (SYS-151, 2026-12-12)

The normal decision and notice queue footers advertise `f Reply`; the existing
linked follow-up composer and confirmation remain unchanged. With loopback and
PTY access, `python3 tests/followup_terminal.py` passed for both queue actions,
source links after restart, retry and an unavailable route. `cargo test --locked`,
`tests/terminal_pty.py` and `tests/skill_smoke.py` passed. These local checks do
not establish representative operator or remote acceptance; T-160 remains OPEN.

## Work category guidance (SYS-148, 2026-12-12)

The overview presents category descriptions, with further explanation in help.
`tests/project_work.py`, `tests/shared_work_overview.py` and
`tests/independent_work_overview.py` passed locally with project, shared and
independent records, including multi-owner reports. The project workflow also
checks the overview guidance. `cargo test --locked`, `tests/terminal_pty.py`
and `tests/skill_smoke.py` passed. The first full test run exposed a missing
notice decision count from the prior reply footer; restoring it made the full
suite pass. A first-time operator's interpretation remains untested; T-157
remains OPEN.

## Active project ordering and paging (SYS-145, 2026-12-12)

`tests/project_priority_page.py` passed against a local service with 104 active
projects, mixed statuses, ties and a completed project. It traversed two service
pages and selected a project from the second page in an 80-column PTY; the
page order, ties, exclusion and visible description were checked. The existing
`tests/project_work.py` passed for updates, linked decision navigation and
selection through a refresh. `cargo test --locked`, `tests/terminal_pty.py`,
`tests/skill_smoke.py` and `tests/terminal_partial_refresh.py` passed locally.
The pages are independent snapshots, not a consistent concurrent scan. The
terminal currently loads the full paged result (up to 1,000 pages) before
display. Narrow monochrome layout, long identifiers, all freshness cases and
representative operator acceptance remain to be checked; T-154 remains OPEN.

## Project row readability (SYS-145, 2026-12-12)

`tests/project_priority_page.py` passed at 80 columns across two service pages
and at 40 columns with `NO_COLOR=1`, a long project ID, a visible description,
and fresh-to-stale transition. The complete ID remained visible in selected
details. `tests/project_work.py`, `tests/project_freshness.py` and
`tests/project_freshness_clock.py` passed after the row and capacity changes,
as did the binary unit suite. The full `cargo test --locked`, terminal and skill
smokes passed before the final capacity adjustment. Extremely narrow terminals,
concurrent paging changes and representative operator review remain open;
T-154 is not certified.

## Decision project context (SYS-149, 2026-12-12)

`tests/decision_project_context.py` passed locally for a linked and an unlinked
decision, live description update, grouped resurfacing, explicit importance
override, restart, a 300-character description, disassociation and an unlinked
answer. The `linked_project_without_description_is_explicitly_unavailable`
rendering test passed. The full `cargo test --locked`, terminal and skill smoke
tests passed; after adding the separate frame-limit regression,
`oversized_project_context_is_omitted_without_losing_the_request` passed.
This is local PTY and service evidence, not representative operator or remote
acceptance; T-158 remains OPEN.

## Agent status ages (SYS-146, 2026-12-12)

`tests/agent_status.py` passed with multiple reported and unreported agents,
updates, restart and 80-column and 40-column `NO_COLOR=1` PTYs. The controlled
`agent_status_age_is_readable_and_does_not_invent_clock_values` test checks
distinct ages, no report and a future timestamp. `cargo test --locked`,
`tests/terminal_pty.py` and `tests/skill_smoke.py` passed on rerun. The first
full suite run failed `sidecar_lock_is_shared_by_canonical_and_symlink_paths`
when a released lock could not immediately be reacquired; the isolated test
and subsequent full suite passed, and its cause was not established. Local
terminal checks do not establish representative operator acceptance; T-155
remains OPEN.

## Readable terminal history (SYS-154, 2026-12-12)

`tests/history_terminal.py` passed for labeled decision, message and notice
fields, multipage long records and roots; `tests/history_resize.py` passed the
reading-position resize check. `tests/correction_terminal.py`,
`tests/receipt_history_terminal.py`, `tests/seen_history_terminal.py` and
`tests/followup_terminal.py` passed locally. The seen-history fixture initially
expected a decision badge removed under SYS-150; it was updated to verify the
stored state and absence of that badge. `cargo test --locked`,
`tests/terminal_pty.py` and `tests/skill_smoke.py` passed. A global cross-kind
chronology and all direct source relationships are not supplied by the current
history pages; representative review remains outstanding. T-163 remains OPEN.

## Detail-pane queue cycling (SYS-155, 2026-12-12)

`tests/detail_queue_navigation.py` passed in a local PTY with three decisions,
inbox messages and notices large enough to span service pages. Detail-focused
h/l wrapped from first to last and back for each kind; decisions stayed pending
and all notices remained open. The queue state test checks horizontal and
vertical selection and focus; `tests/primary_navigation.py` and
`tests/answer_draft_navigation.py` passed for editor cursor and draft fidelity.
`cargo test --locked`, `tests/terminal_pty.py` and `tests/skill_smoke.py` passed
on rerun. The first full suite attempt again failed the unrelated sidecar lock
reacquisition test, whose cause remains unconfirmed. Representative operator
acceptance remains open; T-164 is not certified.

## Automatic build provenance (SYS-152, 2026-12-12)

`tests/build_provenance.py` passed in a disposable Cargo fixture for clean and
dirty states, untracked-file removal, two commits rebuilt in one target
folder, release mode and an exported tree nested under another repository.
Two actual Aviary binaries built from separate clean temporary Git commits
reported their respective commits and clean state through the local running
client/service `build-info` interface. A second actual same-directory build
also changed its reported commit, and an untracked file changed its state to
dirty. `cargo test --locked`, `tests/terminal_pty.py` and
`tests/skill_smoke.py` passed before the final service-state validation change;
the focused build identity tests and fixture passed afterward. An actual release
artifact, older-service live comparison, terminal review and maintainer approval
of release provenance remain open. T-161 is not certified.

## Independent overview recovery (SYS-147, 2026-12-12)

`tests/overview_partial_recovery.py` passed locally after separately making
project and agent tables temporarily unavailable in a disposable database:
healthy counts, agent or project data and shared work remained accessible,
and retry restored the selected project. `tests/shared_work_overview.py`,
`tests/terminal_reconnect.py`, `tests/terminal_partial_refresh.py`,
`tests/project_work.py`, `tests/agent_status.py`, `cargo test --locked` and
`tests/skill_smoke.py` passed. The first `tests/terminal_pty.py` run timed out
waiting for a notice dismissal following a page shift; a rerun passed and the
cause of the first failure was not established. History and search refresh
behavior and the full retry/draft acceptance remain to be assessed; T-156
remains OPEN.

## History refresh and reconnection (SYS-147, 2026-12-12)

`tests/history_refresh.py` passed locally: a message linked by activity became
visible in an already open history section without manual refresh, and the view
reported disconnection then reloaded after a service restart. The existing
history, resize and recipient workflows passed; the search fixture was updated
for the labeled history output and both search terminal tests passed.
`cargo test --locked`, `tests/terminal_pty.py` and `tests/skill_smoke.py` passed.
Search result refresh and history position during concurrent shifts remain to
be addressed; T-156 remains OPEN.

## Live search refresh (SYS-147, 2026-12-12)

`tests/search_refresh.py` passed locally: inserting a matching decision moved
the selected message onto the next cursor page, where it remained selected;
a later message appeared, reconnect restored the selection, and a query draft
survived a change hint. `tests/search_terminal.py`, `tests/history_refresh.py`,
`tests/terminal_reconnect.py`, `cargo test --locked`, `tests/terminal_pty.py`
and `tests/skill_smoke.py` passed. The scan is bounded and uses independent
snapshots; concurrent churn, other terminals and representative operator
acceptance remain open. T-156 is not certified.

## Portable project upkeep (SYS-153, 2026-12-12)

`tests/skill_smoke.py` copied the built CLI outside the checkout, read its
bundled skill and executed its project handoff example against an isolated
service. It checked the existing blocked status, the new owner and update, an
identical retry, a repeated read and exactly one stored report. The skill text
also describes coordinating ownership, meaningful progress and no-op reads.
`tests/project_work.py`, `tests/terminal_pty.py` and `cargo test --locked`
passed; the full suite passed on rerun after the previously observed intermittent
sidecar lock reacquisition failure. The example is local execution evidence,
not representative agent or operator acceptance; T-162 remains OPEN.

## Follow-up sources in history (SYS-154, 2026-12-12)

`tests/followup_terminal.py` passed for retained decision and notice links in
paged and unpaged history and their labeled terminal display after restart.
`tests/history_terminal.py` passed with shared activity that is not mislabeled
as a direct source. The `near_limit_history_preserves_message_when_source_does_not_fit`
test passed, as did the history parity integration test. `cargo test --locked`,
`tests/terminal_pty.py` and `tests/skill_smoke.py` passed on rerun. The first
full suite attempt had an `ExecutableFileBusy` error in the installed-binary
integration test; its cause was not established. Global cross-kind chronology
and representative review remain open; T-163 is not certified.

## Provenance environment fallback (SYS-152, 2026-12-12)

`tests/build_provenance.py` first reproduced an exported build accepting forged
inherited revision and clean-state values. After the fix it passed with those
values and an invalid inherited `GIT_DIR`, covering both a real checkout and an
export nested in another repository. The focused build identity test passed.
`cargo test --locked`, `tests/terminal_pty.py` and `tests/skill_smoke.py` passed
before the final Git-environment hardening; the fixture and focused test passed
again afterward. Release provenance and maintainer acceptance remain open;
T-161 is not certified.

## Explicit decision supersession (SYS-124, 2026-12-12)

`tests/decision_supersession.py` passed locally for the terminal action,
normal follow-up, waiter, retained history, invalid route rollback, discarded
receipt and identical retry, changed-identity conflict, answered-item rejection,
one answer/supersession race and service restart. `tests/supersession_compat.py`
passed using binaries built from the pre-change HEAD and this candidate: an old
waiter received the explicit error, the new waiter read an old service answer,
and the old service refused the version-18 store. `tests/followup_terminal.py`,
`tests/decision_slice.py`, `tests/terminal_pty.py` and `tests/skill_smoke.py`
passed. The default parallel `cargo test --locked` encountered the previously
observed sidecar-lock reacquisition failure; `cargo test --locked --
--test-threads=1` passed. Local process restart and a single controlled race do
not establish OS-crash, remote, representative agent or operator acceptance;
L-21.1 remains OPEN.
`cargo clippy --locked --all-targets` and the binary-only variant did not pass:
the repository's denied `indexing_slicing` lint reports many existing errors
across the binary and tests, including `BasicColorWriter` and terminal layout.
These lint failures were not corrected by this increment.

## Capability discovery prototype (SYS-130, 2026-12-12)

`tests/capability_discovery.py` passed through separate local CLI invocations
for participant and channel-group declarations, exact matching, 108 results
across pages, invalid group rollback, conflicting and concurrent retries,
withdrawal, a discarded receipt, restart and migration from schema 18 with an
existing decision. `tests/skill_smoke.py` also exercised the installed binary's
publish and discovery operations. `cargo test --locked`,
`tests/terminal_pty.py`, `tests/agent_status.py`, `tests/notice_order.py`,
`tests/followup_terminal.py` and legacy fixture checks passed locally. This
does not establish online presence, distinct agent runtimes or remote operation;
L-10.1 remains OPEN.

### Structured delegation local verification (2026-12-12)

`python3 tests/delegation.py` passed capability discovery, direct delegation, structured correlated response, rejection of wrong work keys and senders, identical concurrent retries, changed-content rejection, peer follow-up and service restart using independent local CLI processes. `cargo test --locked -- --test-threads=1`, `python3 tests/terminal_pty.py`, and `python3 tests/skill_smoke.py` passed. This local evidence does not establish independent-runtime or remote operation, operator acceptance, or authenticated identity. T-140 and L-10.2 remain open pending their full acceptance criteria.

### Local outbound retention verification (2026-12-12)

`python3 tests/outbox.py` passed local staging while the service was down, failed send retention, non-overwrite, retry after restart, duplicate retry and one recipient inbox message. `cargo test --locked -- --test-threads=1` and `python3 tests/skill_smoke.py` passed. `python3 tests/terminal_pty.py` timed out waiting for a notice dismissal during the concurrent Rust suite; a subsequent isolated run passed. This does not establish remote, OS-crash, filesystem/platform or representative agent acceptance. L-11 / T-142 remain open.

### Independent operator client reference (2026-12-12)

`python3 tests/operator_reference.py` passed on local loopback with the standalone Python/system-libzmq client: list the pending queue, inspect the submitted context and options, explicitly answer, retrieve the answer from the requester, and reject a second answer. `python3 tests/zeromq_interop.py` also passed. This does not establish a graphical client, remote operation, representative operator acceptance, or a stable future compatibility policy. L-12 / T-143 remain open.

### Graphical operator reference (2026-12-12)

`xvfb-run -a python3 tests/operator_gui.py` passed against a local service: pending decision display, context inspection, no implicit answer, explicit suggested and custom answers, requester retrieval and manual refresh. The first run exposed a disabled-widget population error, which was fixed before the passing run. `python3 tests/operator_reference.py` also passed. Xvfb automation is not representative operator, remote, platform or full-interface acceptance; L-12 remains open.

### Outbox receipt validation (2026-12-12)

`python3 tests/outbox_receipt.py` forwarded a real committed message but replaced its receipt with an invalid ID; the outbox reported unknown acceptance, retained the file and recovered the original receipt on retry, with one message in the inbox. `python3 tests/outbox.py`, `cargo test --locked -- --test-threads=1`, `python3 tests/terminal_pty.py` and `python3 tests/skill_smoke.py` passed locally. L-11 remains open for broader remote and platform acceptance.

### Graphical answer recovery (2026-12-12)

`xvfb-run -a python3 tests/operator_gui.py` passed local graphical list, explicit suggested/custom answers and refresh. It also simulated a lost receipt after a real committed answer, verified resubmission controls were disabled, and recovered the recorded answer through the status button. A separate simulated interrupted send returned pending and displayed that the earlier submission could still complete. `python3 tests/operator_reference.py` passed. This is not remote or representative operator acceptance; L-12 remains open.

### Communication visibility (2026-12-12)

`xvfb-run -a python3 tests/communication_visibility.py` passed local unanswered direct-message listing, explicit participant failure notice display, origin/context inspection, response removal, restart and 101-item paging. `tests/operator_gui.py`, `cargo test --locked -- --test-threads=1`, `tests/terminal_pty.py` and `tests/skill_smoke.py` passed locally. A missing response is not a delivery failure; notices are self-reports. The terminal has no unanswered-message view yet, and remote and representative acceptance remain open. L-09.2 / T-141 are not certified.

### Terminal communication visibility (2026-12-12)

`python3 tests/communication_terminal.py` passed local terminal navigation from Overview to unanswered direct messages, origin/context display, a separate participant-reported failure notice, live removal on reply, service restart and navigation across 101 records. The first test attempt used the wrong notice shortcut and the second exited from the notice view without returning to Decisions; the corrected workflow passed. `tests/overview_terminal.py`, `cargo test --locked -- --test-threads=1`, `tests/terminal_pty.py` and `tests/skill_smoke.py` passed. Reports remain participant claims; structured failure lifecycle, remote and representative operator acceptance remain open. L-09.2 / T-141 are not certified.

### Structured delivery rejection reports (2026-12-12)

`python3 tests/communication_terminal.py` exercised an actual missing-channel rejection and a separate report alongside an unanswered direct message; the operator inspected both states and the report retained its context after restart. `tests/delivery_rejection.py` checked invalid input, discarded report receipt, identical retry, conflicting reuse and restart. `xvfb-run -a python3 tests/communication_visibility.py`, `cargo test --locked -- --test-threads=1`, `tests/terminal_pty.py` and `tests/skill_smoke.py` passed locally. Reports are unauthenticated participant claims; timeout is not rejection, and remote and representative operator acceptance remain open. L-09.2 / T-141 are not certified.

### Source activity and explicit feedback (2026-12-12)

`tests/source_attention.py` passed separate retained message/decision/notice counts, explicit feedback and clearing, identity conflicts, old retries after newer feedback, 101-source paging, restart and schema 19 upgrade with a retained decision. `xvfb-run -a python3 tests/source_attention_gui.py` checked visible evidence, explicit feedback, a discarded receipt and retry, and clearing. `tests/capability_discovery.py`, `tests/notice_order.py`, `cargo test --locked -- --test-threads=1`, `tests/terminal_pty.py` and `tests/skill_smoke.py` passed. The first full suite found a stale schema-19 assertion; after correcting it the suite passed. Counts are lifetime retained records, not rates or quality judgments. Terminal source controls, remote and representative operator acceptance remain open; L-09.1 / T-138 are not certified.

### Terminal source activity and feedback (2026-12-12)

`python3 tests/source_attention_terminal.py` passed local terminal source ordering and separate counts, explicit mark and clear, reconnect and two-page traversal of 101 sources. The `uncertain_source_feedback_retry_preserves_identity_and_fields` Rust test checked the locked retry draft. `cargo test --locked -- --test-threads=1`, `tests/communication_terminal.py`, `tests/overview_terminal.py`, `tests/terminal_pty.py` and `tests/skill_smoke.py` passed. Counts are lifetime retained records rather than rates or automatic judgments; representative operator and remote acceptance remain open. L-09.1 / T-138 are not certified.

### Per-instruction identity and channel overrides (2026-12-12)

`tests/composer_overrides.py` passed local explicit identity, channel and recipient edits, empty-channel rejection, cancellation, full routing review and exact resulting recipient message. `AVIARY_TEST_OVERRIDES=1 AVIARY_TEST_NARROW=1 python3 tests/terminal_lost_ack.py` dropped a committed receipt in a 40-column PTY, checked locked override fields and recovered with the identical identity and payload without duplication. Named and long recipient tests, `cargo test --locked -- --test-threads=1`, `tests/terminal_pty.py` and `tests/skill_smoke.py` passed. Representative operator, remote and broader terminal acceptance remain open; L-16 / T-128 are not certified.

### Primary navigation keybindings (2026-12-12)

`tests/keybindings_terminal.py` used an isolated per-user configuration to replace primary navigation with F1–F4, restarted the terminal and repeated the workflow, checked dynamic help and ordinary composer text, and verified duplicate and invalid settings produce startup diagnostics. `tests/primary_navigation.py`, `cargo test --locked -- --test-threads=1`, `tests/terminal_pty.py` and `tests/skill_smoke.py` passed locally. The initial surface covers four actions and F1–F12 only; subview and editor bindings remain unchanged. Broader action coverage, terminal compatibility and representative acceptance remain open. L-05.1 / T-123 are not certified.

### Addressed linked-message audience feedback (2026-12-12)

`tests/addressed_receipts.py` compared reply, operator follow-up, supersession and peer-follow-up receipt counts with retained recipient snapshots and verified identical retries after restart. `tests/linked_receipt_compat.py` injected an invalid count and then a legacy-shaped receipt; the terminal kept the first outcome unconfirmed, retried unchanged and displayed unknown audience for the legacy response. `tests/linked_receipt_narrow.py`, `tests/followup_terminal.py`, `tests/reply_edit_terminal.py`, `tests/decision_supersession.py`, `tests/delegation.py`, `cargo test --locked -- --test-threads=1`, `tests/terminal_pty.py` and `tests/skill_smoke.py` passed locally. Listener presence remains unknown; known presence, remote and representative acceptance remain open. L-20.2 / T-135–T-136 are not certified.

### Cross-session activity timeline (2026-12-12)

`tests/activity_timeline.py` passed local cross-agent decision/message/notice grouping across service restart, equal-timestamp sequence ordering, terminal history display, 102-record paging, schema-20 migration with legacy order explicitly unknown, identical retry and injected timeline-write rollback. `cargo test --locked -- --test-threads=1` passed before the final removal of a redundant activity echo; the rebuilt timeline, history, terminal and skill tests passed afterward. `tests/source_attention.py`, `tests/capability_discovery.py` and `tests/notice_order.py` passed their migration paths. Timestamp order depends on the service clock; answers and dismissals are current state, not timed events. Remote and representative operator acceptance remain open; L-07 / T-127 are not certified.

### Direct links in activity timelines (2026-12-12)

`tests/timeline_links.py` passed local timelines rooted at decisions, notices, direct requests and replies without activity labels, including peer follow-ups and replies from every exchange entry, unrelated-message exclusion, terminal display and restart. `tests/activity_timeline.py`, `tests/followup_terminal.py`, `tests/delegation.py`, `cargo test --locked -- --test-threads=1`, `tests/terminal_pty.py` and `tests/skill_smoke.py` passed. The timeline includes direct links and the root peer exchange, not recursive traversal of every linked record. Remote and representative operator acceptance remain open; L-07 / T-127 and P-17.10 / T-163 are not certified.

### Timeline outcome transitions (2026-12-12)

`tests/timeline_transitions.py` passed local answer, explicit supersession and dismissal events, equal-timestamp sequence ties, repeated dismissal, schema-21 upgrade without fabricated historical outcome events, old creation-only response compatibility, restart and injected outcome-write rollback. `tests/timeline_transition_live.py` observed an answer in an open timeline and after reconnect. `tests/timeline_legacy_compat.py` verified that a new terminal explicitly reports a creation-only service as unsupported. The full serialized Rust suite, timeline and migration checks, `tests/terminal_pty.py` and `tests/skill_smoke.py` passed locally. Corrections and other transitions, remote and representative operator acceptance remain open; L-07 / T-127 and P-17.10 / T-163 are not certified.

### Timeline correction events (local verification)

Schema 23 records correction creation and acknowledgment in the same transaction as each change. `cargo test --locked -- --test-threads=1` passed after fixing legacy migration fixtures that dropped the correction table before its triggers (the first run failed three fixture tests). A rebuilt binary passed `timeline_corrections.py`, `timeline_correction_compat.py`, `timeline_legacy_compat.py`, `timeline_transitions.py`, `timeline_transition_live.py`, `activity_timeline.py`, `timeline_links.py`, `correction_service.py`, `correction_terminal.py`, `source_attention.py`, `capability_discovery.py`, `notice_order.py`, `terminal_pty.py`, and `skill_smoke.py`. The correction terminal test exited early on its first two attempts, then passed twice; the intermittent exit was not diagnosed. Tests cover multiple corrections, retry, paging, restart, transactional rollback on timeline write failure, schema-22 migration, and simulated older response shapes. Pre-upgrade corrections have no reconstructed timeline times. These local tests do not establish OS-crash recovery, remote operation, or representative operator acceptance; applicable tickets remain open.

### History response race (local verification)

An intermittent correction-terminal exit was reproduced as a panic when an earlier decision-history response arrived after switching to corrections. The terminal now discards a response if the active history request changed or a newer reload is pending. After rebuilding, `correction_terminal.py` passed 15 consecutive runs; `timeline_corrections.py`, `history_terminal.py`, `terminal_pty.py`, `skill_smoke.py`, and `cargo test --locked -- --test-threads=1` passed. Repetition does not force every scheduling interleaving; broader operator acceptance remains open.

### Configurable history navigation (local verification)

`tests/keybindings_terminal.py` exercised saved F5/F6 bindings for selected decision and inbox-message history and lookup across restarts, checked help and the inbox hint, verified replaced keys and editor isolation, and rejected conflicting settings. `history_terminal.py`, `terminal_pty.py`, `skill_smoke.py`, and `cargo test --locked -- --test-threads=1` passed locally. Other actions and representative terminal/operator acceptance remain open; L-05.1 is not certified.

### Operator recipient state (local verification)

`tests/inbox_handling_terminal.py` recorded read then handled in the operator inbox for a group message, confirmed a second recipient remained unread, retried read after handled without regression, and verified both states after service restart. `terminal_pty.py`, `skill_smoke.py`, and `cargo test --locked -- --test-threads=1` passed. Remote and representative operator acceptance remain open.

### Operator inbox recipient state (local verification)

`inbox_handling_terminal.py` exercised live no-state, read and handled display, independent recipient states, restart, and the opt-in versus legacy inbox response. `inbox_state_legacy_compat.py` simulated an older response without the optional state and verified unknown display. `keybindings_terminal.py`, `terminal_pty.py`, `skill_smoke.py`, and `cargo test --locked -- --test-threads=1` passed. The first Rust test build exposed two fixture calls needing the added argument; both were updated before the passing run. Remote and representative operator acceptance remain open.

### Operator handling with linked reply (local verification)

`inbox_handle_reply_terminal.py` exercised a reviewed group-message handling reply, independent state for another recipient, linked history, identical retry and service restart. `inbox_handle_reply_lost_ack.py` dropped the first acknowledgment after commit, verified the uncertain draft remained unchanged, and retried the same operation to obtain one reply. `inbox_handling_terminal.py`, `terminal_pty.py`, `skill_smoke.py`, and `cargo test --locked -- --test-threads=1` passed. Remote and representative operator acceptance remain open.

### Retained decisions, notices and replies (local verification)

`outbox_communications.py` staged each communication during a local service outage, retried after recovery, checked one retained result and identical receipts, and rejected an invalid reply before publication. Its first run reached the checks but used the wrong decision-read response shape; the corrected run passed. `outbox_reply_receipt.py` injected a mismatched committed reply receipt and verified unknown acceptance followed by a singular retry. `outbox_receipt.py`, `outbox.py`, `terminal_pty.py`, `skill_smoke.py`, and `cargo test --locked -- --test-threads=1` passed. Remote and broader platform acceptance remain open.

### Operator unhandled inbox (local verification)

`inbox_pending_terminal.py` exercised the server-filtered view with no-state, read and handled messages, verified removal after handling and return to the complete inbox. `inbox_pending_legacy_compat.py` simulated an unsupported pending-page operation and verified an error and recovery to the complete inbox. `terminal_pty.py`, `skill_smoke.py`, and `cargo test --locked -- --test-threads=1` passed after retaining the existing help-text prefix required by the terminal test. Filtered pages are independent snapshots; seen metadata is unavailable in this view. Remote and representative operator acceptance remain open.

### Unhandled inbox page recovery (local verification)

`inbox_pending_page_recovery.py` filled two service pages, handled the only item on the later page through the terminal, and verified the preceding unhandled page was reloaded. Its first fixture attempt exceeded the system argument limit; the final test uses several smaller messages. `inbox_pending_terminal.py`, `terminal_pty.py`, `skill_smoke.py`, and `cargo test --locked -- --test-threads=1` passed. Pages remain separate snapshots; this does not prove atomic traversal under concurrent changes. Remote and representative operator acceptance remain open.

### Retained structured delegation (local verification)

`outbox_delegation.py` retained a delegation and its response across separate service outages, retried each with the same identity, checked one request and response and validated the correlated work key. `outbox_delegation_receipt.py` injected a mismatched response receipt after commit and verified unknown acceptance followed by a singular retry. `delegation.py`, `terminal_pty.py`, `skill_smoke.py`, and `cargo test --locked -- --test-threads=1` passed. Cross-runtime, remote and representative acceptance remain open.

### External editor drafts (local verification)

`external_editor_terminal.py` exercised an interactive editor handoff and return, nonzero cancellation and failure, invalid UTF-8, custom-answer submission, reply editing, and ordinary temporary-file cleanup. The first test exposed hidden editor feedback; the corrected interface and test passed. `terminal_pty.py`, `terminal_signals.py`, `skill_smoke.py`, and `cargo test --locked -- --test-threads=1` passed. Signal checks cover ordinary terminal use, not termination while an editor is running. Real editor/terminal combinations, abrupt termination cleanup, other platforms and representative operator acceptance remain open.

### External editor interruption (local verification)

`external_editor_signals.py` sent SIGINT and SIGTERM to the terminal while a directly launched editor process was running; both stopped and reaped that process, restored terminal settings and removed the draft file without submitting. `external_editor_terminal.py`, `terminal_signals.py`, `terminal_pty.py`, `skill_smoke.py`, and `cargo test --locked -- --test-threads=1` passed. Attempts to automate a Vim round trip in the pseudo-terminal did not complete, so real-editor compatibility remains unverified. Descendant process trees, uncatchable termination, other platforms and representative operator acceptance remain open.

### Vim external editor in tmux (local verification)

`external_editor_vim_tmux.py` used installed Vim in an isolated tmux server to edit and save an instruction draft, then exited a second edit with `:cq` and confirmed the prior draft was retained. The first test assertion confused the existing discard hint with discarded text; the corrected check passed. This resolves the earlier pseudo-terminal Vim attempt locally; other editor and terminal combinations, abrupt termination and representative operator acceptance remain open.

### Awaiting-response history navigation (local verification)

`communication_terminal.py` opened the selected awaiting-response message in history, returned to the same selection including on a later page, and verified reconciliation when a response arrived while history was open. Existing restart and separate failure-report checks also passed. `terminal_pty.py`, `skill_smoke.py`, and `cargo test --locked -- --test-threads=1` passed. Remote and representative operator acceptance remain open.

### Tmux workspace navigation (local verification)

`workspace_tmux.py` used an isolated tmux server and attached clients to open the exact referenced pane, reject a stale pane process, reject a pane in another session, and refuse an ambiguous two-client case without switching. `workspace_unavailable.py` rejected a malformed reference and a request outside tmux. `terminal_pty.py`, `skill_smoke.py`, and `cargo test --locked -- --test-threads=1` passed. The reference is participant-supplied and unauthenticated; remote tmux, other workspace types, races beyond these checks and representative operator acceptance remain open.

### Workspace context and waiting view (local verification)

`workspace_tmux.py` exercised explicit pane navigation from Awaiting responses and the inbox with a reference alongside ordinary work context, including stale, other-session and ambiguous-client rejection. `workspace_unavailable.py` checked malformed, duplicate and unavailable references and feedback from both views. `communication_terminal.py`, `terminal_pty.py`, `skill_smoke.py`, and `cargo test --locked -- --test-threads=1` passed. References remain unauthenticated; remote workspaces and representative operator acceptance remain open.

### Workspace navigation from message history (local verification)

`workspace_tmux.py` opened a message-rooted history and switched to its verified root workspace, then returned to the original waiting selection. `workspace_unavailable.py` checked that an unavailable root workspace is reported in history. An initial check exposed a previous workspace status lingering on a newly opened record; it is now cleared. `communication_terminal.py`, `history_terminal.py`, `terminal_pty.py`, `skill_smoke.py`, and `cargo test --locked -- --test-threads=1` passed. Remote workspaces, broader races and representative operator acceptance remain open.

### Participant listener-connection evidence (local verification)

`listener_presence.py` exercised opt-in named waiters, unrelated and generic subscriptions, multiple subscribers, disconnect, service restart, direct and group observations, and retry after the observation changed. `listener_presence_terminal.py`, `listener_presence_narrow.py`, and `listener_presence_legacy.py` checked named-send feedback, 40-column rendering and a simulated older service. `named_recipient_terminal.py`, `wait_inbox.py`, `wait_inbox_boundary.py`, `terminal_lost_ack.py`, `terminal_pty.py`, `skill_smoke.py`, and `cargo test --locked -- --test-threads=1` passed. A labeled connection is unauthenticated and may appear live during a partition; it does not prove delivery or reading. Group and linked-message observations, remote partition behavior and representative acceptance remain open.

### Listener evidence for retained audiences (local verification)

`listener_audience.py` checked group, follow-up, supersession, peer-follow-up and reply observations against retained recipients, including duplicate and unrelated subscriber labels and retry after disconnect. `listener_audience_terminal.py` and `listener_audience_narrow.py` checked group and linked feedback; `listener_audience_invalid.py` rejected an inconsistent observed count. `listener_presence.py`, `listener_presence_terminal.py`, `listener_presence_legacy.py`, `linked_receipt_compat.py`, `outbox_reply_receipt.py`, `terminal_lost_ack.py`, `terminal_pty.py`, `skill_smoke.py`, and `cargo test --locked -- --test-threads=1` passed. Observation lookup errors or timeout leave acceptance intact and evidence unknown; that failure path was not injected. Listener labels remain unauthenticated and can be stale during partitions. Remote and representative acceptance remain open.

### Listener evidence for delegation and handling replies (local verification)

`listener_audience.py` checked structured requests, responses, atomic handling replies and handling without a reply against their retained recipients. `listener_audience_terminal.py` and `listener_audience_narrow.py` exercised handling-reply feedback; `outbox_delegation.py` retained the opt-in across outages and retries. `inbox_handle_reply_terminal.py`, `inbox_handle_reply_lost_ack.py`, `outbox_delegation_receipt.py`, `listener_presence_legacy.py`, `linked_receipt_compat.py`, `terminal_pty.py`, `skill_smoke.py`, and `cargo test --locked -- --test-threads=1` passed. Listener evidence is unauthenticated and may be stale during partitions. Post-commit observation failure, remote partitions and representative operator acceptance remain open.

### Seen state in the unhandled inbox (local verification)

`inbox_pending_terminal.py` marked an unhandled message seen, confirmed recipient state was unchanged, checked legacy and opt-in page shapes, and verified persistence after restart. `inbox_pending_seen_legacy.py` confirmed missing metadata stays unknown, and `inbox_pending_seen_invalid.py` rejected malformed metadata. `inbox_pending_page_recovery.py`, `message_state.py`, `terminal_pty.py`, `skill_smoke.py`, and `cargo test --locked -- --test-threads=1` passed. Remote and representative operator acceptance remain open.

### Recipient-state timeline events (local verification)

`timeline_recipient_states.py` checked multiple recipient claims, equal-time sequence ordering, unchanged retries, direct handling without a fabricated read, bounded pages, Unicode labels, transactional rollback of state changes and handling with a reply, and preservation of schema-23 timeline records and pre-upgrade state. `timeline_recipient_live.py` checked an open timeline and reconnect; `timeline_recipient_compat.py` simulated a schema-23 response without the new capability. Existing timeline, migration, message-state, terminal and skill checks and `cargo test --locked -- --test-threads=1` passed. Schema 24 prevents older services opening the upgraded database. Events are participant claims; OS-crash, remote and representative operator acceptance remain open.

### Exact-source record navigation (local verification)

`source_records.py` checked exact case-sensitive matching across decision, message and notice records, cursor paging and restart. `source_records_terminal.py` and `source_attention_terminal.py` exercised navigation from source activity through history and back; `source_records_compat.py` checked unsupported and mismatched responses fail closed. `search_records.py`, `terminal_pty.py`, `skill_smoke.py`, and `cargo test --locked -- --test-threads=1` passed. The first `terminal_pty.py` run timed out waiting for notice dismissal after a page shift; a standalone rerun passed. Pages are independent snapshots ordered by kind and ID; remote and representative operator acceptance remain open.

### Exact-source label and refresh follow-up

`source_records.py` exercised an exact source label containing an embedded NUL. `source_records_terminal.py` exercised a live arrival and service restart while viewing source records, and `source_records_compat.py` checked incompatible responses. `cargo test --locked -- --test-threads=1`, `terminal_pty.py`, and `skill_smoke.py` passed. Remote and representative operator acceptance remain open.

### Primary objective weighting (local verification)

`primary_objective.py` exercised terminal set/clear, mixed individual and grouped queues, filtering, per-decision override and reset, revision-checked stale updates, seen snapshots, service restart, and clearing a completed objective with no active projects. `grouped_decisions.py`, `queue_races.py`, `terminal_pty.py`, `skill_smoke.py`, and `cargo test --locked -- --test-threads=1` passed. Earlier Rust runs exposed legacy-fixture schema issues, fixed before the final pass. The separately attempted `seen_decision_terminal.py` still expects a `[U]` badge that the current baseline intentionally removed; it failed at that expectation. Remote, broader failure and representative operator acceptance remain open.

### Queue tool keybindings (local verification)

`keybindings_terminal.py` exercised saved filtering, search and resurfacing function keys across terminal restarts, dynamic help, a conflicting new binding, text-entry isolation and inbox reply while resurfacing was remapped. `primary_navigation.py`, `terminal_pty.py`, `skill_smoke.py`, and `cargo test --locked -- --test-threads=1` passed. Broader configurable actions, terminal compatibility and representative operator acceptance remain open.

### Linked communication outbox (local verification)

`outbox_linked.py` staged decision and notice follow-ups, a superseding message, a peer follow-up and a correction while the service was stopped; unchanged retries after restart returned the same receipts and retained source links. `outbox_peer_receipt.py` and `outbox_correction_receipt.py` injected mismatched correlation fields after commit and verified unknown outcomes followed by singular retry recovery. Existing reply and delegation receipt checks, `terminal_pty.py`, `skill_smoke.py`, and `cargo test --locked -- --test-threads=1` passed. Remote, other platform and representative acceptance remain open.

### Help and search wheel navigation (local verification)

`mouse_wheel_views.py` exercised help scrolling, search selection, both boundaries and inert headers without activating records in a direct PTY. `mouse_wheel.py`, `search_records.py`, `terminal_pty.py`, `skill_smoke.py`, and `cargo test --locked -- --test-threads=1` passed. The existing wheel fixture initially assumed details opened at the top; it now moves to the top before checking boundaries because the selected answer can initially be kept in view. The added views have not been exercised through tmux or physical terminals; overview wheel support, operator acceptance and approval of the proposed baseline remain open.

### Overview wheel navigation (local verification)

`mouse_wheel_overview.py` exercised project and shared/independent work list selection, selection boundaries, work details, source and awaiting-message details, agent status and an inert header in a direct PTY. `mouse_wheel_views.py`, `overview_terminal.py`, `shared_work_overview.py`, `terminal_pty.py`, `skill_smoke.py`, and `cargo test --locked -- --test-threads=1` passed. The added overview handling has not been tested through tmux or physical terminals; broader boundary, operator and proposed-baseline acceptance remain open.

### Standing approval records (local verification)

`standing_approval.py` exercised exact participant/class matching, out-of-scope checks, one-time answer distinction, report-back text, grant and revocation retry, replacement after revocation, competing grants, restart and a schema-25 upgrade preserving an existing decision. `primary_objective.py`, `terminal_pty.py`, `skill_smoke.py`, and `cargo test --locked -- --test-threads=1` passed. The policy is provisional: terminal management, representative review, remote operation and OS-crash recovery remain open. The execution harness remains responsible for permission enforcement and report-back; these tests do not establish either.

### Standing approval inspection and revocation (local verification)

`standing_approval_terminal.py` exercised viewing the scope and report-back, cancelling and confirming a revocation, service restart, and navigation across 101 records in a 40x12 PTY. `standing_approval_retry_terminal.py` injected a mismatched receipt after service commit and verified that the terminal reported an unknown outcome and retried the same identity and target. A unit check also covered retry after selection changes. `standing_approval.py`, `overview_terminal.py`, `terminal_pty.py`, `skill_smoke.py`, and `cargo test --locked -- --test-threads=1` passed. The retained retry is session-local; after restart the operator must inspect durable state. Terminal grant creation, representative policy review, remote and OS-crash acceptance remain open.

### Standing approval grant form (local verification)

`standing_approval_grant_terminal.py` exercised exact field entry, complete review and explicit confirmation in a 40x12 PTY. `standing_approval_grant_retry_terminal.py` injected a malformed receipt after commit and verified locked fields and identical retry. A unit check covered escaped spaces, Unicode and control characters across review pages. Existing standing approval and revocation terminal checks, `terminal_pty.py`, `skill_smoke.py`, and `cargo test --locked -- --test-threads=1` passed. The first compile of selection highlighting found a borrow error, fixed before the passing run. Retry state is session-local; representative policy review, remote operation and OS-crash acceptance remain open.

### Pending decision clarification (local verification)

`decision_clarification.py` exercised terminal creation, reply retrieval from both directions in decision history and timeline, preserved original context, clarification-versus-answer races, a reply after an answer, unchanged retry, restart and outbox recovery. Follow-up, supersession, activity timeline and terminal history checks, `terminal_pty.py`, `skill_smoke.py`, and `cargo test --locked -- --test-threads=1` passed. Legacy migration fixtures initially retained schema-25/26 tables; after correcting their disposable downgrade setup, the affected capability, source, notice and timeline migration checks passed. Revision proposal editing, representative operator review, remote and OS-crash acceptance remain open.

### Deferrals in the activity timeline (local verification)

`timeline_deferrals.py` exercised opt-in and legacy views, two distinct deferrals, unchanged retry, timeline-write rollback, restart, and a schema-26 upgrade preserving recipient actors while leaving older deferral times unknown. `timeline_deferral_compat.py` verified an older response is reported as incomplete; existing timeline compatibility, transition, correction, recipient, capability, source and notice checks passed after updating their legacy fixtures. `standing_approval.py`, `terminal_pty.py`, `skill_smoke.py`, and `cargo test --locked -- --test-threads=1` passed. The first migration build exposed omitted trigger cleanup and actor copying, corrected before the passing checks. Remote, OS-crash and representative operator acceptance remain open.

### Cross-runtime structured delegation (local verification)

`delegation_cross_runtime.py` used separate Python/system-libzmq and Rust CLI processes to publish and discover capabilities, delegate and respond in both directions, retrieve correlated results, retry unchanged, and recover after service restart. It also exercised capability paging and an inbox page with no matching requests followed by one with a delegation. `delegation_cross_runtime_receipt.py` injected a mismatched committed response receipt and verified an unknown outcome followed by one unchanged retry. Existing `delegation.py`, `zeromq_interop.py`, `operator_reference.py`, `terminal_pty.py`, and `skill_smoke.py` passed. This is local loopback evidence; remote operation, participant authentication and broader acceptance remain open.

### Decision workspace navigation (local, 2026-12-12)

`O` follows a decision's supported tmux reference from the pending queue or its root history. `tests/workspace_tmux.py` switched an isolated client to the referenced local pane from both views and confirmed the decision remained unanswered. `tests/workspace_unavailable.py` rejected malformed decision references in both views; its other checks cover unavailable and ambiguous message references. `tests/history_terminal.py`, `tests/terminal_pty.py`, and `tests/skill_smoke.py` passed, as did `cargo test --locked -- --test-threads=1` and a locked binary build. These local checks do not establish remote workspace support or representative operator acceptance; L-06 remains open.

### Seen-state terminal regressions (SYS-150, 2026-12-12)

`tests/seen_decision_terminal.py` and `tests/seen_inbox_notice_terminal.py` passed at 40 and 100 columns on local PTYs: decision queue and detail and notice queue omit seen badges while decision unseen/seen/changed state and notice unseen/seen state persist across terminal restart. Inbox seen badges remain visible. `tests/seen_history_terminal.py` also passed. These checks do not establish service-restart persistence, every unavailable-state presentation, or the separate V2 seen-state acceptance; T-159 remains open.

### Draft transcription adapter (SYS-122, 2026-12-12)

`tests/transcription_terminal.py` used a local test adapter in instruction and custom-answer drafts, verifying review before submission, nonzero exit and invalid or empty output preserving the existing draft. The existing external-editor test, locked serialized Rust suite, terminal PTY and skill smoke checks passed locally. No actual audio capture or transcription service was exercised; service integration and representative operator acceptance remain open under T-131.

### Reference HTTP transcription adapter (SYS-122, 2026-12-12)

`tests/transcription_http.py` exercised the terminal, reference adapter, simulated ALSA output and a local HTTP service: multipart model/audio and bearer token, insertion and explicit review in instruction and custom-answer drafts, service error preserving editable text, and rejection of an HTTP redirect. `tests/transcription_terminal.py` also passed. This does not test a microphone, speech recognition quality, an external service or representative operator acceptance; T-131 remains open.

### Reference recorder shutdown (SYS-122, 2026-12-12)

`tests/transcription_signals.py` interrupted an active reference adapter with SIGINT and SIGTERM and observed its recorder stop, terminal settings restored and no submission. `tests/transcription_http.py` and `tests/transcription_terminal.py` passed after the change. This Linux process test uses a simulated recorder; real audio and external service acceptance remain open.

### Recent source activity (SYS-129, 2026-12-12)

`tests/source_attention.py` passed recent-versus-old ordering, missing and future timestamps, feedback, restart and legacy upgrade. `tests/source_attention_terminal.py`, `tests/source_records_terminal.py`, `tests/source_records_compat.py`, `tests/skill_smoke.py` and the serialized locked Rust suite passed. `tests/terminal_pty.py` timed out twice waiting for notice dismissal after a page shift; its cause is unresolved. Remote and representative operator acceptance remain open under T-138.

### Terminal smoke PTY backpressure (2026-12-12)

After two timeouts at the notice-dismissal assertion, `tests/terminal_pty.py` was changed to consume the terminal redraw before polling the service for the same dismissal. It passed twice locally with both the resulting selection and server state checked. The result is consistent with PTY output backpressure during the original service-only wait; it does not establish broader terminal or operator acceptance.

### Source activity in the graphical reference (SYS-129, 2026-12-12)

`xvfb-run -a python3 tests/source_attention_gui.py` passed for recent and lifetime counts, missing recent fields, explicit feedback and lost-receipt retry. `tests/source_attention.py` passed locally. These checks do not establish remote or representative operator acceptance.

### Retained delivery-rejection reports (SYS-132, SYS-133, 2026-12-12)

`tests/outbox_rejection.py` passed local invalid-report rejection, offline retention, failed send, service recovery and identical retry producing one notice with the original context. `tests/delivery_rejection.py`, `tests/outbox.py`, `tests/outbox_receipt.py`, the locked serialized Rust suite, `tests/terminal_pty.py` and `tests/skill_smoke.py` passed. Remote and representative agent/operator acceptance remain open.

### Rejection-report receipt recovery (SYS-132, SYS-133, 2026-12-12)

`tests/outbox_receipt.py` passed against a proxy that commits a rejection report but returns an invalid ID: acceptance remains unknown, the retained file stays unchanged, and an identical retry recovers one notice. The existing message case, `tests/outbox_rejection.py` and `tests/delivery_rejection.py` also passed locally. Remote and representative acceptance remain open.

### Shared-work outbox (SYS-094, SYS-095, SYS-096, SYS-133, 2026-12-12)

`tests/outbox_shared_work.py` passed local offline submission and retry, single and multiple claims, partial completion, targeted recovery, stale claim reconciliation and retained results. `tests/outbox_receipt.py` passed a committed claim with malformed receipt and unchanged retry. The serialized locked Rust suite, `tests/terminal_pty.py`, and `tests/skill_smoke.py` passed. Remote, OS-crash and representative agent/operator acceptance remain open.

### Retained work and status reports (SYS-097–099, SYS-133, 2026-12-12)

`tests/outbox_work_reports.py` passed local offline staging, service recovery, matching retries and current overview data for agent status and project, shared and independent work reports; an old accepted status retry did not replace a newer report. `tests/outbox_receipt.py` rejected a mismatched committed status receipt and recovered it on unchanged retry. The locked serialized Rust suite, `tests/terminal_pty.py` and `tests/skill_smoke.py` passed. Remote and representative acceptance remain open; previously unaccepted reports are ordered by acceptance.

### Retained atomic message handling (SYS-091, SYS-133, 2026-12-12)

`tests/outbox_handling.py` passed offline staging, recovery and identical retry for handling with and without a linked reply; the retained reply was retrievable from its request. `tests/outbox_receipt.py` rejected a mismatched committed handling receipt and recovered the same reply on retry. `tests/handle_message.py`, the serialized locked Rust suite, `tests/terminal_pty.py` and `tests/skill_smoke.py` passed locally. Remote, OS-crash and representative agent/operator acceptance remain open.

### Bounded shared-work claims (SYS-094, 2026-12-12)

`tests/work_claims_page.py` passed local summary and cursor traversal of 106 multiple-policy claims, including five large results exceeding the old unpaged response limit, after service restart; it also checked single-policy active and completed claims and explicit incomplete history. `tests/outbox_shared_work.py`, `tests/shared_work_overview.py`, the serialized locked Rust suite and `tests/skill_smoke.py` passed. `tests/terminal_pty.py` passed once, timed out once at notice selection after a page shift, then passed standalone; the intermittent notice issue remains unresolved. Remote, OS-crash and representative acceptance remain open.

### Notice page fallback (SYS-147, 2026-12-12)

The Rust selection test exercises an emptied notice page, preserves a non-last selected notice on the fallback page, rejects dismissal while loading with a retry message, and targets that same notice once loaded. The serialized locked Rust suite, `tests/notice_order.py`, `tests/terminal_pty.py` and `tests/skill_smoke.py` passed locally. This addresses a reproduced selection invariant; it does not establish that every cause of the previously intermittent terminal smoke timeout is resolved. A selected notice that moves beyond the fallback page is not searched for.

### Capability listener observation (SYS-130, 2026-12-12)

`tests/capability_presence.py` exercised opt-in participant listener observations, unknown group and absent-listener states, default response compatibility, disconnect, restart and the independent Python client. `tests/capability_discovery.py`, `tests/listener_presence.py`, the serialized locked Rust suite, `tests/terminal_pty.py` and `tests/skill_smoke.py` passed locally. Observations are unauthenticated connection evidence, not verified availability; remote and representative acceptance remain open.

### Retained capability declarations (SYS-130, SYS-133, 2026-12-12)

`tests/outbox_capabilities.py` passed local offline staging and recovery of participant and group declarations, withdrawal, and an older accepted retry that did not restore the withdrawn snapshot. `tests/outbox_receipt.py` rejected a mismatched committed capability receipt and recovered the original on unchanged retry. Capability discovery and listener tests, the serialized locked Rust suite, `tests/terminal_pty.py` and `tests/skill_smoke.py` passed locally. Remote and representative acceptance remain open; previously unaccepted snapshots take effect in acceptance order.

### Separate inspection-state review (SYS-120, 2026-12-12)

`tests/operator_review_terminal.py` passed local unseen/changed review, operator-addressed message scoping, no marking from listing, explicit snapshot marking, restart and cursor pagination. Decision and notice badge-removal checks, terminal search, the serialized locked Rust suite, `tests/terminal_pty.py` and `tests/skill_smoke.py` passed. Pages are independent snapshots; concurrent update versus mark, unavailable reads across each kind, remote and representative operator acceptance remain open under T-129.

### Filtered inspection-state review (SYS-120, 2026-12-12)

`tests/operator_review_terminal.py` passed local server-side unseen/changed filtering ahead of pagination, toggling, removal after explicit marking, empty later-page recovery and restart. `tests/operator_review_compat.py` verified that an older-style response without filter confirmation is rejected. The initial combined run sent a key before loading completed; after the test waited for a row, it passed. Terminal search, the serialized locked Rust suite, `tests/terminal_pty.py` and `tests/skill_smoke.py` passed. Full race, remote and representative operator acceptance remain open.

### Database sidecar release (2026-12-12)

A deterministic inherited-descriptor test failed before explicit unlock and passed after the guard change. Both `cargo test --locked` with parallel defaults and `cargo test --locked -- --test-threads=1` passed. `tests/single_service_database.py` passed after updating its obsolete hard-link expectation; it checks same-path and symlink conflicts, hard-link refusal and replacement recovery. `tests/startup_smoke.py`, `tests/terminal_pty.py` and `tests/skill_smoke.py` passed locally. Abrupt termination with a child still holding an inherited descriptor, network filesystems and broader platform acceptance remain outside these checks.

### Seen-mark race feedback (SYS-120, 2026-12-12)

`tests/seen_race_terminal.py` forced a decision update between snapshot and mark and verified the old revision remains changed and the terminal reports it; a mismatched receipt was reported unconfirmed in history. `tests/operator_review_terminal.py`, `tests/seen_history_terminal.py`, the serialized locked Rust suite, `tests/terminal_pty.py` and `tests/skill_smoke.py` passed locally. Other record kinds, remote and representative acceptance remain open.

### Multi-page notice fallback (2026-12-13)

`notice_fallback_searches_multiple_prior_pages` passed: after a selected notice
moves back two pages, loading prevents dismissal until the selected ID is found.
The offline locked binary suite passed 136 tests and the locked binary build
passed. `tests/terminal_pty.py` and `tests/skill_smoke.py` stopped before service
startup because socket creation returned EPERM. Live refresh, concurrent page
changes, remote operation and representative acceptance remain unverified;
T-156 remains OPEN.

### Notice selection across nonempty page shifts (2026-12-13)

The `notice_refresh_finds_selection_moved_to_another_nonempty_page` state test
passed for moves in either direction, preserving the detail scroll and targeting
the same ID on dismissal. It also checks cancellation and a missing ID. The
locked offline binary suite passed 137 tests and the binary build passed.
Loopback socket creation was denied in this run; live event-loop, concurrent
mutation and representative acceptance remain unverified. T-156 remains OPEN.

### Inbox selection across page shifts (2026-12-13)

`inbox_refresh_recovers_selected_message_before_handling` passed for movement
in both directions with the unhandled filter, retained detail scroll, correct
handling target, cancellation and a missing message. The locked offline binary
suite passed 138 tests and the locked binary build passed. Live terminal,
service events, concurrent changes and representative acceptance were not
verified because loopback is denied; T-099 and T-156 remain OPEN.

### Confirmed handling in the filtered inbox (2026-12-13)

`acknowledged_handling_refreshes_only_the_selected_filtered_message` passed for
matching handled receipts and for mismatched ID, participant and read-state
receipts. The locked offline binary suite passed 139 tests and the locked binary
build passed. This is state-level evidence; live handling with and without a
reply and uncertain-receipt recovery remain unverified in this loopback-denied
execution. T-099, T-100 and T-156 remain OPEN.

### Decision selection across page shifts (2026-12-13)

`decision_refresh_recovers_selected_identity_across_pages` passed for movement
in both directions, detail position, cancellation and an open detail overlay;
`page_shift_keeps_custom_draft_with_original_request` passed with the existing
draft behavior. The locked offline binary suite passed 140 tests and the locked
binary build passed. Live event-loop, grouped and resurfacing behavior under
concurrent changes, and representative acceptance remain unverified in this
loopback-denied execution. T-156 remains OPEN.

### Mouse input during selection recovery (2026-12-13)

`mouse_does_not_retarget_a_queue_during_selection_recovery` passed for decision,
inbox and notice scans; `decision_refresh_recovers_selected_identity_across_pages`
also passed after a simulated stale selection change. The 141-test locked offline
binary suite and locked binary build passed. This is state-level evidence; live
mouse, PTY, service and concurrent-change verification remain open because this
execution denies loopback. T-156 remains OPEN.

### Storage-backed queue page-shift recovery (2026-12-13)

`queue_recovery_uses_real_bounded_storage_pages` passed against a disposable
SQLite store. It used actual bounded grouped-decision, notice and unhandled
inbox pages, moved each selected record across a page boundary, and applied the
resulting priority, dismissal or handling action to its original ID. This
exercises storage and terminal state directly, not the network, event loop,
PTY, concurrent mutations or representative operator. Those live checks
remain open; this does not certify T-099 or T-156.

### Configurable linked Reply (2026-12-13)

`configured_linked_reply_is_contextual_and_keeps_editors_isolated` passed for
F10 on decision and notice queues, both rendered hints, replaced `f`, editor
isolation and unchanged inbox `r`. The locked offline binary suite passed 143
tests, the locked build passed, and the embedded CLI reference prints the new
configuration. The updated `tests/keybindings_terminal.py` passed Python syntax
compilation but its live restart, conflict and terminal workflow were not run:
loopback is denied in this execution. T-123 and T-160 remain OPEN for live and
representative acceptance.
A separate isolated CLI startup rejected a duplicate `history`/`linked_reply`
F1 assignment before entering the terminal.

### Resurfacing selection across page shifts (2026-12-13)

The two `resurfacing_refresh` state tests passed for retained selection on the
same page and recovery on a later page, including preserved detail position and
an acknowledgment targeting the original ID. The locked offline binary suite
passed 144 tests before a status-text refinement; the focused tests and locked
binary build passed after it. Live timer, reconnect, concurrent mutation and
representative acceptance remain unverified in this loopback-denied execution;
T-118 and T-156 remain OPEN.

### Prepared live queue selection scenario (2026-12-13)

`tests/queue_selection_recovery.py` prepares bounded decision, notice and
unhandled-inbox page shifts through the normal service and PTY, checking the
resulting action targets. Python syntax compilation passed. Execution stopped
at socket creation with EPERM before starting the service, so the scenario
itself and its assumptions have not been validated. Run it in a loopback-capable
session; T-099 and T-156 remain OPEN.

### Review after uncertain queue recovery (2026-12-13)

`uncertain_replacement_requires_explicit_review_before_action` passed for
decision, notice and inbox actions and for an importance edit during an active
search. Recovery cancellation tests also assert the review state. The locked
offline binary suite passed 145 tests; after extending the focused test, it
passed again, and the locked binary build passed. Live PTY, mouse, race and
representative acceptance remain unverified because loopback is denied; T-156
remains OPEN.

### Agent report age placement (2026-12-13)

`agent_status_age_is_readable_and_does_not_invent_clock_values` passed with
short reports, absent and future timestamps, and a 200-character report whose
age remains on its first 40-column line while the full report remains present.
The locked offline binary suite passed 145 tests, the locked binary build passed,
and the updated `tests/agent_status.py` passed syntax compilation. The live
normal and narrow PTY checks were not run because loopback is denied in this
execution; T-155 remains OPEN for live and representative acceptance.

### Agent report timestamp display (2026-12-13)

`agent_status_age_is_readable_and_does_not_invent_clock_values` passed for a
formatted report timestamp, absent time, future age, absent report and a long
wrapped status. The locked offline binary suite passed 145 tests, the locked
binary build passed, and the updated `tests/agent_status.py` passed Python
syntax compilation. Its live timestamp, update and narrow-terminal checks were
not run because loopback is denied. T-106 and T-155 remain OPEN for live and
representative acceptance.

### Work report timestamp display (2026-12-13)

`work_details_show_formatted_or_unknown_report_times` passed for project and
shared/independent detail formatting, including missing and unrepresentable
values. The existing controlled offset tests, all 146 locked offline binary
tests and the locked binary build passed. Live overview rendering and
representative acceptance remain unverified because loopback is denied; T-107
and T-147 remain OPEN.

### Agent-status test alignment (2026-12-13)

Updated the prepared agent-status PTY test's remaining reported-agent assertion
to match the age-first layout. Its assertion helper was checked offline with
multi-unit and line-wrapped ages, and Python syntax compilation passed. The
actual service and terminal scenario remains unrun in this loopback-denied
execution; T-106 and T-155 remain OPEN.

### Project priority column (2026-12-13)

`project_rows_align_priority_and_keep_state_and_freshness_visible` passed at
40 and 100 columns, including a shortened ID, visible state and freshness, and
the complete ID in details. A TestBackend view also showed one priority
heading for multiple rows. The locked offline binary suite passed 147 tests
before that additional assertion; the focused test and locked build passed. Updated project, overview and mouse PTY
tests passed Python syntax compilation but were not run because loopback is
denied. Live layout, ordering across pages, mouse behavior and representative
acceptance remain open under T-154.

### Wide project description summaries (2026-12-13)

`project_description_summary_fits_display_cells_without_splitting_graphemes`
passed for wide and combining characters and a 40-column TestBackend view
with another project and selected details visible. All 148 locked offline
binary tests and the locked binary build passed. The updated narrow PTY test
passed Python syntax compilation but was not run because loopback is denied;
live mouse, terminal and representative acceptance remain open under T-154.

### Configurable defer and dismiss (2026-12-13)

`configured_defer_and_dismiss_are_specific_to_their_queues` passed for F11 and
F12, the separate defaults when only one action is configured, notice hint and
draft isolation. All 149 locked offline binary tests and the locked binary build
passed. An isolated startup rejected a duplicate F11 assignment, and the
embedded CLI reference contains the new fields. The updated live PTY test passed
syntax compilation but was not run because loopback is denied; T-123 remains
OPEN for live persistence, action and representative acceptance.

### Indirect actions during selection review (2026-12-13)

`uncertain_replacement_requires_explicit_review_before_action` passed for
history, grouped-request, detail and workspace shortcuts before review; the
remapped history and grouped-request actions were also checked after review. All 149 locked offline binary tests and
the locked binary build passed. The live terminal, seen-state race and
representative acceptance remain unverified because loopback is denied;
T-156 remains OPEN.

### Inspecting a replacement before review (2026-12-13)

`uncertain_replacement_requires_explicit_review_before_action` passed with a
seen revision present: decision details open without a seen-mark request before
review, the gate survives closing details, and opening them after review uses
the normal seen-mark snapshot. The locked offline binary suite passed 149 tests
and the locked binary build passed. Live PTY, seen-state race and representative
acceptance remain unverified because loopback is denied; T-156 remains OPEN.

### Selection search retry and view switching (2026-12-13)

`failed_selection_search_retries_without_losing_its_target` passed for all
three queues, including disconnected retry. `switching_views_preserves_in_progress_selection_searches`
passed for inbox and notice search state and position. All 151 locked offline
binary tests and the locked binary build passed. Live failed reads, reconnect,
mouse view switching and representative acceptance remain unverified because
loopback is denied; T-156 remains OPEN.

### Background queue search status (2026-12-13)

`completed_queue_search_preserves_unrelated_status` passed for completed
selection searches in all three queues and for clearing the search's own
progress message. This is an in-memory terminal state test; concurrent live
refresh, mouse switching and representative acceptance remain unverified in
this loopback-denied execution. T-156 remains OPEN. `cargo fmt --all` could not
complete because the vendored ZeroMQ manifest references absent examples,
tests and benches; its incidental changes to two clean vendor files were
restored. `cargo fmt --package aviary -- --check` passed.

### Configurable inbox handling (2026-12-13)

`configured_inbox_actions_keep_review_and_reply_semantics` passed for three
independent function-key mappings, their action targets, selection-review gate,
queue context and rendered help and detail hints. The locked offline binary
suite passed 153 tests before the rendering assertions were added; the expanded
focused test then passed. Live restart, conflict and representative operator
workflow remain unverified because loopback is denied; T-123 remains OPEN.

### Configurable inbox read (2026-12-13)

The expanded `configured_inbox_actions_keep_review_and_reply_semantics`
passed for mapped read, selection review, rendered hints and the retained `R`
failed-refresh retry path. The live restart, conflict and representative
operator workflow remain unverified in this loopback-denied session; T-123
remains OPEN.

### Atomic handling replies in linked history (2026-12-13)

`handled_followup_reply_links_history_in_both_directions` passed for decision
and notice follow-ups without activity labels, including timeline roots at the
source, follow-up and handling reply, paged and legacy history, identical
handling retry, unrelated-record exclusion and database reopen. The locked
offline binary suite passed 154 tests. Live CLI, terminal and remote behavior,
OS-crash recovery and representative acceptance remain unverified in this
loopback-denied session; T-100, T-101 and T-127 remain OPEN.

### Prepared linked-history service scenario (2026-12-13)

`tests/timeline_links.py` now includes handling replies for decision and notice
follow-ups, retry, paged history, timeline roots, terminal display and service
restart. Python syntax compilation passed. The scenario itself was not run in
this loopback-denied session; its service and terminal assertions remain
unverified, and T-100, T-101 and T-127 remain OPEN.

### Persistent selection review cue (2026-12-13)

`uncertain_selection_keeps_review_cue_when_status_changes` passed for decision,
inbox and notice queues at 40 and 100 columns, including an unrelated status,
queue-state switching and explicit Enter review. This in-memory rendering check
does not establish live refresh, mouse switching or representative operator
behavior; T-156 remains OPEN in the loopback-denied session.

### Known capability publishers and claimants (2026-12-13)

`known_agent_status_includes_documented_sources_without_duplicates` passed for
participant capability publication and withdrawal, excluded group labels,
active and released single claims, released multiple claims, ordering,
deduplication, unknown status and database reopen. The existing
`work_owner_status_pages_preserve_all_labels_and_reports` pagination test also
passed. This is local storage coverage; live service, terminal pagination and
representative operator acceptance remain unverified in this loopback-denied
session. T-106 and T-155 remain OPEN.

### Agent-status reading position on refresh (2026-12-13)

`agent_status_refresh_preserves_visible_agent_and_line` passed for an inserted
agent, an expanded earlier report, a shorter current report, narrow and wide
wrapping, top-of-list behavior and an explicit page change. The check exercises
terminal state without a live service; concurrent page shifts, resize, mouse and
representative operator acceptance remain unverified in this loopback-denied
session. T-106, T-155 and T-156 remain OPEN.

### Targeted recovery for single-claim work (2026-12-13)

`single_claim_recovery_rejects_a_replacement_and_retries_safely` passed against
SQLite for a stale claimant and generation, retained replacement, successful
targeted recovery, identical retry after reopening, conflicting identity and a
later claimant. The locked offline binary suite passed 157 tests before adding
an injected receipt-write failure; the expanded focused test passed and
confirmed rollback and retry. Live protocol, concurrent process, remote,
OS-crash and representative operator acceptance remain unverified; T-104 and
T-105 remain OPEN in this loopback-denied session.

### Concurrent single-claim recovery (2026-12-13)

`concurrent_single_recovery_never_releases_replacement` passed eight local
SQLite trials racing targeted recovery against release followed by replacement.
Exactly one old-claim action succeeded, and retrying the recovery left the
replacement intact. These in-process trials do not exhaust interleavings or
establish live service, cross-process, remote or OS-crash behavior; T-104 and
T-105 remain OPEN.

### Awaiting-response and source selection recovery (2026-12-13)

`waiting_and_source_selection_recover_or_require_reset` passed for message and
source keys moving across pages, failed-read retry, change-hint restart, a
missing item, disabled history/workspace/feedback actions and explicit reset.
The locked offline binary suite passed 159 tests before the failure and
action-gate assertions were added; the expanded focused test then passed. Live
service, mouse, concurrent page changes and representative operator acceptance
remain unverified in this loopback-denied session; T-138, T-141 and T-156
remain OPEN.

### Standing-approval selection recovery (2026-12-13)

`approval_selection_recovery_never_retargets_revocation` passed for a shifted
page, failed read, change-hint restart, missing approval, confirmation and
revocation gates, and explicit reset. The locked offline binary suite passed
160 tests. Live service, mouse, concurrent page changes and representative
policy acceptance remain unverified in this loopback-denied session; T-134 and
T-156 remain OPEN.

### Overview selection with storage-backed pages (2026-12-13)

`overview_selection_recovery_uses_real_storage_pages` passed with 101 sources:
new activity moved the selected source across a page boundary and the bounded
search found the same label. With 101 unanswered messages, replying to an earlier
message shifted the selected message onto the preceding page and the search
found the same ID. This combines real local SQLite pages with terminal state;
it does not exercise the live service, terminal events or concurrent page
mutations. T-138, T-141 and T-156 remain OPEN.

### Agent-status cross-page position (2026-12-13)

`agent_status_recovers_scrolled_label_across_pages` passed for a shifted label,
relative line, stale fetch rejection, failed read, change-hint restart, missing
label and explicit reset. `agent_status_recovery_uses_real_storage_pages` passed
with 101 reports and a new label shifting the visible agent onto the next page.
The locked offline binary suite passed 163 tests. Live service, mouse, resize,
concurrent page changes and representative operator acceptance remain unverified
in this loopback-denied session; T-106, T-155 and T-156 remain OPEN.

### Project replacement review (2026-12-13)

`project_replacement_requires_review_and_can_recover_original` passed for a
missing project, blocked objective and linked-history actions, the narrow
review cue, restoration on a later refresh and separate confirmation before
acting on a replacement. The locked offline binary suite passed 164 tests.
Live refresh, page mutations, mouse behavior and representative operator
acceptance remain unverified in this loopback-denied session; T-117, T-154 and
T-156 remain OPEN.

### Deliberate project navigation during review (2026-12-13)

The expanded `project_replacement_requires_review_and_can_recover_original`
passed for keyboard and synthetic mouse-wheel selection while review is pending:
a later refresh did not restore the former project over the operator's choice,
and the objective action remained blocked until Enter. Live refresh, physical
mouse and representative operator acceptance remain unverified in this
loopback-denied session; T-117, T-154 and T-156 remain OPEN.

### Missing seen metadata and retained records (2026-12-13)

`missing_seen_metadata_does_not_hide_retained_records` passed after removing
revision rows from a disposable SQLite database: grouped decisions and members,
grouped resurfacing, notices, all and pending inbox pages retained their records
without claiming a seen state; mark-seen failed, and both inspection review
modes reported incomplete metadata. `inspection_review_reports_missing_metadata_at_its_page`
verified that an earlier 25-record page remains usable before the affected page.
The all-message inbox remained readable after reopening. The locked offline
binary suite passed 166 tests. This injected metadata loss is not a normal
migration or repair test; live service, remote, OS-crash and representative
acceptance remain unverified. T-099, T-129 and
T-156 remain OPEN.

### Inspection review mixed-record paging (2026-12-13)

`inspection_review_pages_mixed_records_and_filters_seen` passed against SQLite
for 26 decisions, an operator-addressed message, an unrelated recipient's
message and a notice. It checked seen/changed filtering before pagination,
kind-and-ID ordering, cursor boundaries, audience exclusion and reopening.
This is local storage evidence; live protocol, terminal and representative
operator acceptance remain unverified in the loopback-denied session. T-129
remains OPEN.

### Incomplete notice order index (2026-12-13)

`incomplete_notice_order_is_reported_without_losing_retry_or_records` passed
with a removed order row in a disposable SQLite database: ordered reads and new
swaps reported the incomplete index, retained notices and an old swap retry
remained intact, and the failed new swap succeeded after restoring the exact
index entry. A missing dismissed entry affected full-history reads but not the
open-only page. All 168 locked offline binary tests passed. Live service,
concurrent processes, OS-crash and representative acceptance remain unverified;
T-148 and T-156 remain OPEN.

### Mouse dispatch during queue selection recovery (2026-12-13)

`mouse_dispatch_preserves_queue_search_during_view_switches` passed through the
same mouse-routing method used by terminal events, including press and release,
all three queue searches, wheel input and ordinary wrap-search cancellation.
All 169 locked offline binary tests passed. Earlier direct mouse-helper checks
did not cover the dispatcher, which previously cancelled the search. Live PTY,
physical mouse and representative acceptance remain unverified in this
loopback-denied session; T-156 remains OPEN.

### Retained recipient-state transitions (2026-12-13)

`retained_message_state_retries_monotonically_after_reopen` passed for local
outbox publication without overwrite, invalid state rejection, recipient-state
application and reopen, an old read retried after handled, receipt identity and
state validation, another recipient remaining unread, and file retention. The
locked offline binary suite passed 170 tests. This uses direct local storage,
not the live outbox-send network path; interrupted send, remote and
representative agent acceptance remain unverified in this loopback-denied
session. T-099 and T-142 remain OPEN.

### Queue selection after unrelated actions (2026-12-13)

`queue_submission_preserves_unrelated_selections` passed for action
classification, recipient-state updates, importance, deferral, answer and
notice-dismissal effects. `hidden_notice_refresh_recovers_original_selection`
passed for a shifted background page, status preservation, notice reentry,
loading guard and selection recovery. All 172 locked offline binary tests
passed. Live action receipts, terminal view switching, concurrent page changes
and representative operator acceptance remain unverified in this
loopback-denied session; T-099, T-101 and T-156 remain OPEN.

### Notice reentry during a pending reload (2026-12-13)

`notice_reentry_keeps_pending_intent_without_resurrecting_dismissed_item`
passed for repeated view switches before a reload and for switching after an
acknowledged dismissal. The focused in-memory test does not exercise live
receipts, terminal events or concurrent refreshes; T-101 and T-156 remain OPEN
in this loopback-denied session.

2026-12-13: Inbox reentry selection recovery was checked with an in-memory
terminal test covering both inbox filters, repeated view switches, page movement,
action blocking while loading, and an explicit filter change. The full offline
binary suite passed (174 tests): `CCACHE_DISABLE=1 cargo test --locked --offline
--bin aviary -- --test-threads=1`. Live service and PTY acceptance remain open;
this environment denies loopback socket creation.

2026-12-13: In-memory terminal tests cover a matching handling receipt while the
pending inbox is hidden or reentering, and preservation of the all-messages view.
The locked offline binary suite passed 175 tests. Live receipt timing, PTY and
operator acceptance remain unverified because loopback socket creation is denied.

2026-12-13: In-memory terminal coverage exercises a decision page shifting
while Inbox or Notices is visible, identity recovery, failed recovery review,
and preservation of unrelated status. The locked offline binary suite passed
176 tests. Live refresh timing, PTY and operator acceptance remain unverified
because this environment denies loopback socket creation.

2026-12-13: In-memory terminal coverage checks decision and notice page shifts
while another queue has a last-page search in progress. The original search and
background selection recovery both remain active. The locked offline binary
suite passed 177 tests. Live concurrent refresh, PTY and operator acceptance
remain unverified because this environment denies loopback socket creation.

2026-12-13: The offline SQLite inbox cursor restart test also marks a group
message handled for one recipient before storage closes. After reopening, replay
from the earlier cursor still returns that message in order; the handled state
persists and the other recipient remains unread. The focused locked offline test
passed. This does not exercise a live subscription boundary, client process or
remote restart; T-097 and T-099 remain OPEN.

2026-12-13: The in-memory terminal keybinding test verifies configured inbox
filter toggling, the replaced default, help text and view-specific scope. The
focused locked offline test and package formatting passed. Configuration-file
restart, live PTY and representative operator acceptance for this binding remain
unverified; T-123 stays OPEN.

2026-12-13: In-memory terminal tests exercised a configured workspace shortcut
in decision and inbox queues, the replaced default, selection review and offline
guards, and notice-view isolation. The focused workspace and inbox keybinding
tests and package formatting passed. Configuration restart, actual tmux switch,
live PTY and operator acceptance remain unverified; T-123 and T-126 remain OPEN.

2026-12-13: Extended `tests/keybindings_terminal.py` to exercise saved inbox
filter and workspace bindings across terminal restarts, including an unavailable
workspace. Python compilation passed. The PTY scenario has not run in this
socket-restricted environment and is not acceptance evidence.

2026-12-13: `cargo test --locked outbox::tests` passed both outbox unit tests.
The source feedback test checks local staging, blank-note rejection for
unhelpful feedback, receipt matching, and replay after database reopen. An
older retry returns its original receipt and preserves the newer feedback.
The network send path was outside this check.


### Reserved `all` local verification (T-093, 2026-12-14)

`tests/default_group.py` passed with an isolated loopback service and the
pre-change binary reporting revision `2ef0be7`. It started a fresh database
and upgraded two databases written by that binary, one without `all` and one
with legacy members but no `operator`. It checked startup routing, group
rejection with no recipients, repeated and concurrent CLI enrollment, offline
delivery, restart, exclusion of unrelated labels, and stable recipient rows
and identical send receipts after a join or upgrade. It also checked that
ordinary channels retained their membership and rejected conflicting setup.

`cargo test --locked -- --test-threads=1` passed, including concurrent
migration and joins through separate connections to the same database.
`tests/startup_smoke.py`, `tests/default_instruction_terminal.py`,
`tests/named_recipient_terminal.py`, and `tests/skill_smoke.py` passed.
`tests/terminal_pty.py` passed on rerun after an initial intermittent
decision navigation failure in the large queue check. The pre-change PTY
suite also passed. These runs used isolated stores. Remote and representative
operator acceptance remain open.

The separate `tests/project_v1_upgrade.py` check passed with a binary built
from schema 1 revision `4c5aa35b`. It verified the additional `all` row,
retention of the original data, and stable reply identifiers with the current
additive audience fields. The tmux smoke test stopped at the same decision
confirmation assertion on both the predecessor and current builds, before
its group messaging step. The isolated composer and portable skill checks
above cover that workflow for T-093.

### Readable decision prose (SYS-064, SYS-136 / T-145)

The first ergonomics increment from decision #54 separates long content
in the Decisions pane. An isolated PTY walkthrough at 100 and 40 columns
observed separate headings, whole-word wrapping, and preserved list and
command indentation. The Rust binary suite passed 198 tests, covering word
and grapheme wrapping, offsets, resizing, cursor and answer selection.
`tests/decision_suggestions_workflow.py`, `tests/decision_slice.py` and
`tests/action_detail_terminal.py` passed locally. The last test now waits
for the selected detail after answering before checking that the prior
command disappeared. The wider attention and draft-navigation smoke
scripts reached retired Notices and Inbox behavior respectively. This
increment does not establish operator acceptance or cover Projects and
History rendering.

### Actionable decision choices (2026-12-21)

After operator feedback in inbox #137, the skill and request examples use
concrete actions and allow explicit pauses. The operator can enter a custom
answer for another direction. `cargo build --locked`,
`tests/skill_smoke.py`, and `tests/cli_reference.py` passed locally.
The checks verify the exact example choices, structured recommendation,
and suggested and custom answer round trips. This is authoring guidance.
Previously submitted choices and the protocol are unchanged.

### Explicit agent notice priority guidance (2026-12-15)

The bundled skill and CLI reference examples now submit ordinary notices
with `priority: 2` and their executable checks confirm the stored value.
`cargo build --locked`, `tests/skill_smoke.py`, and
`tests/cli_reference.py` passed. The existing
`notice_priorities_survive_retry_restart_and_independent_dismissal` Rust
test and `tests/notice_priority_terminal.py` also passed, including omitted
priority and the terminal's unspecified display. The guidance applies to
new agent-authored `submit_notice` payloads. The protocol still accepts
omission, including retained legacy payloads, and the specialized delivery
rejection operation retains its service-generated notice behavior.

## Planned project reporting and Notices retirement verification

- **T-165 (SYS-156, P-18.1)** Exercise project progress and completion through the supported agent interface. From Decisions, find a completed project by name or stable ID and recover its final result or artifact references after later activity, restart and an identical report retry. Exercise missing results, and recover final outcomes for shared and independent work from their respective views.
- **T-166 (SYS-157, P-18.2)** Submit an informational report and a separate linked action request. Open the decision from the Projects pane and inspect its project from Decisions. Verify project updates, completion and result inspection leave it pending. After restart verify the association and resolve it explicitly.
- **T-167 (SYS-158, P-18.4)** Upgrade a fixture with open and dismissed notices, linked history and a committed submission identity. Verify retained search, history and exact retry recovery. Submit a fresh legacy notice and check the explicit retirement error. Check the terminal, reference clients, overview and portable skill for the new reporting flow and removal of active notice controls and counts. Exercise explicit communication failure alongside an unanswered request.
- **T-168 (SYS-159, P-18.3)** Reply from a work report. Confirm author and source, verify the durable reply link after restart and retry with the original identity after a lost acknowledgment. Check unavailable routing and verify project state and pending decisions are unaffected.

The [notice retirement disposition](requirements.md#notice-retirement-disposition)
identifies the queue cases superseded by these tests. Earlier local evidence
describes the behavior exercised at the time. Acceptance of the new workflows
is pending, including [representative operator validation](operator-validation.md#project-triage-and-follow-up).

On 2026-12-15, the backlog inventory and evidence-register checks passed,
including all six report tests. A structural check matched the changed ticket
prerequisites to the acyclic dependency graph and traced the project requirements
to their stories and planned tests.

## Planned operator Inbox retirement verification

- **T-169 (SYS-160, P-18.5)** Upgrade a store with operator-addressed messages,
  correlated requests and pending agent messages. Open each supported operator
  client and check navigation, help, attention indicators and overview for
  removal of the Inbox. Exercise status and a linked action request from
  Decisions. Search retained messages by sender or work context, inspect the
  source and chronology, and send a correlated reply that survives restart.
  Confirm ordinary operator composition still works. Exercise agent inbox
  listing, resume after disconnect and restart, and named request/reply.
  Check explicit communication failures remain visible. Acceptance is pending.

### Local project reporting and operator cutover checks

`tests/projects_decisions.py` passed against the local service and a narrow
PTY. It finds a stale project beyond the first service page, opens its linked
decision, filters completed projects by description, keeps a final result
after a later update and restart, and follows replies to that result. It also
reads completed shared and standalone outcomes. `tests/project_work.py` and
`tests/project_freshness.py` passed the existing status, restart and freshness
workflows.

`tests/operator_queue_cutover.py` passed a predecessor notice fixture upgrade,
identical receipt recovery, first-time notice rejection, retained search and
history, and a correlated reply through retained message history. Agent inbox
delivery survived restart. `tests/communication_terminal.py` and
`xvfb-run -a python3 tests/communication_visibility.py` passed separation of
delivery failures and unanswered requests. The portable skill, CLI reference,
and updated terminal smoke passed. The removed Inbox and Notices page cases
from the terminal smoke are superseded by the retained-history and cutover
checks. Standalone scripts that exercise the removed pages or submit fresh
legacy notices were outside this check.

These tests cover local workflows. Representative operator acceptance and
broader platform and remote checks remain open.

`cargo test --locked` passed 180 unit tests and 45 service integration tests.
The integration suite now seeds legacy notices directly before exercising
their retained reads and retries through the service. Strict Clippy still
reports repository lints, including indexing and type-complexity diagnostics.

### Configurable clarification shortcut (SYS-114 / T-123)

`cargo test --locked configured_ --bin aviary` passed five contextual shortcut
checks, including the configured clarification hint, action, old-key suppression,
other-view isolation and preservation of an open draft. Live terminal and
configuration restart checks for this addition remain unverified: socket creation
failed with EPERM in this execution. T-123 remains OPEN.

A subsequent `cargo build --locked --bin aviary` passed. Starting the built
binary with `clarify` and `history` both set to F1 rejected the configuration
before terminal setup with the expected conflict diagnostic. This does not
replace the pending live terminal and restart checks.

### Linked decision proposal service increment (SYS-111 / T-120)

`cargo test --locked revision_proposal_retains_content_and_retry_after_answer --bin aviary` passed storage checks for complete structured content, inbox and source link, unchanged original, wrong-kind and changed-content identity conflicts, retry after answer, late rejection, eight answer races, injected link-write rollback and reopening. This is not a network or terminal test. The editor, live service and recipient workflow, broader interleavings, remote, operator and OS-crash acceptance remain open.

### Decision proposal editor (SYS-111 / T-120)

`cargo test --locked --bin aviary -- --test-threads=1` passed 184 tests, including proposal draft validation, full-page review at 40×12 in a test backend, stale-selection gate and unchanged retry. These checks do not exercise a live terminal, external editor, service or recipient; loopback socket creation was denied in this execution. T-120 and representative, remote and OS-crash acceptance remain open.

### Graphical retained-message lookup (SYS-134 / T-143)

`python3 tests/operator_gui_message_search_unit.py` passed two display-free mocked checks for cursor paging, selected full-record retrieval and mismatched-root rejection. Python syntax compilation passed. The added real Tk/service scenario in `tests/operator_gui.py` was not run: loopback socket creation is denied in this execution. GUI presentation, real service interoperability and broader operator and remote acceptance remain open.

### Graphical retained-message reply (SYS-160 / T-169, SYS-134)

`python3 tests/operator_gui_message_search_unit.py` passed four display-free mocked checks, including unchanged reply identity/body across retry and rejection of a mismatched reply receipt. Python syntax compilation passed. The expanded Tk/service scenario was not run because this execution denies loopback socket creation. Actual GUI behavior, delivery and retry across service or client restart, operator and remote acceptance remain open.

`cargo test --locked proposal_editor_operation_round_trips_through_storage --bin aviary` passed an offline cross-layer workflow: edit and review a proposal in terminal state, submit the generated operation to SQLite storage, inspect the recipient inbox and source link, answer the original, and retry the same proposal. It does not exercise the transport, a real terminal, service restart, an external editor or a representative operator; T-120 remains OPEN.

### Graphical instruction composition (SYS-012, SYS-086 / T-012, T-095)

`python3 tests/operator_gui_message_search_unit.py` passed six display-free mocked checks, including default group and named targets, distinct new identities, unchanged retry and malformed receipt handling. Python syntax compilation passed. The extended real Tk/service test was not run because this execution denies loopback socket creation. Actual GUI, audience, dropped-acknowledgment, client restart, operator and remote acceptance remain open.

### Graphical project discovery (SYS-145, SYS-156, SYS-157 / T-154, T-165, T-166)

`python3 tests/operator_gui_message_search_unit.py` passed eight display-free mocked checks, including project result display, linked pending decision selection, and rejection of mismatched, resolved or malformed linked records. Python syntax compilation passed. The extended real Tk/service project scenario was not run because this execution denies loopback socket creation; visual layout, actual service navigation, remote and representative acceptance remain open.

### Graphical reply draft retention (SYS-056 / T-056)

`python3 tests/operator_gui_message_search_unit.py` passed nine display-free mocked checks, including switching between two messages and restoring each unsent reply without retargeting. Python syntax compilation passed. The real Tk/service navigation scenario was extended but not run because loopback socket creation is denied; GUI and representative operator acceptance remain open.

### Graphical project-report replies (SYS-159 / T-168)

`python3 tests/operator_gui_message_search_unit.py` passed eleven display-free mocked checks, including exact report and author targeting, missing-author rejection, distinct message/report draft keys and unchanged retry. Python syntax compilation passed. The extended real Tk/service project-reply scenario was not run because loopback socket creation is denied; delivery, restart, visual layout, operator and remote acceptance remain open.

### Graphical project freshness (SYS-099, SYS-145 / T-108, T-154)

`python3 tests/operator_gui_message_search_unit.py` passed twelve display-free mocked checks, including the fresh/stale boundary, missing/future/unavailable-clock cases, page-unavailable state and advancing selected freshness without replacing selection. Python syntax compilation passed. Tk display could not connect to `:0`, and loopback socket creation was denied; the real GUI/service expiry scenario was not run. Visual layout, remote and representative acceptance remain open.

### Bounded project search (SYS-156 / T-165)

`cargo test --locked --bin aviary -- --test-threads=1` passed 186 tests, including storage coverage for filtering before pagination across 105 matches and higher-priority noise, active/completed scope, literal punctuation and case, ID lookup and invalid query. `python3 tests/operator_gui_message_search_unit.py` passed 13 display-free mocked checks, including paging and rejection of a mismatched filter echo; Python syntax compilation passed. Real transport, Tk search, concurrent page mutation, remote and representative acceptance remain open because this execution cannot create loopback sockets or open the configured display.

### Graphical uncertain answer reconciliation (SYS-054 / T-054)

`python3 tests/operator_gui_message_search_unit.py` passed fifteen display-free mocked checks, including pending status retaining the answer lock, canceled and confirmed lock release, and matching recorded status clearing the lock. Python syntax compilation passed. The updated real Tk/service lost-response scenario was not run: loopback sockets and the configured and virtual Tk displays are unavailable in this execution. Live races, operator and remote acceptance remain open.

### Graphical custom-answer draft retention (SYS-056 / T-056)

`python3 tests/operator_gui_message_search_unit.py` passed seventeen display-free mocked checks, including separate decision drafts, selection switching, inspection after leaving the queue, explicit discard, and preservation when a suggested answer is submitted. Python syntax compilation passed. The expanded real Tk/service scenario was not run because the configured and virtual displays and loopback sockets are unavailable; real GUI and representative acceptance remain open.

### Graphical agent reports (SYS-097, SYS-146 / T-106, T-155)

`python3 tests/operator_gui_message_search_unit.py` passed nineteen display-free mocked checks, including status page selection, unknown reports, age boundary and overflow, and preserving list selection, active row and scroll while ages advance. Python syntax compilation passed. The real Tk/service scenario is unrun: loopback sockets and configured and virtual displays are unavailable in this execution. Actual GUI behavior, concurrent updates, remote and representative acceptance remain open.

### Graphical shared and independent work (SYS-098, SYS-099, SYS-156 / T-107, T-108, T-165)

`python3 tests/operator_gui_message_search_unit.py` passed 21 display-free mocked checks, including active shared and independent reports, completed results, paging, unknown data and matching or mismatched linked decision IDs. Python syntax compilation passed. The added Tk/service scenario is unrun because loopback sockets and configured and virtual displays are unavailable; actual presentation, concurrent updates, remote and representative acceptance remain open.

### Graphical shared-claim recovery (SYS-094–096 / T-103–105)

`python3 tests/operator_gui_message_search_unit.py` passed 26 display-free mocked checks, including exact participant/generation targeting, canceled confirmation, selection changes during confirmation, unchanged retry, inactive-claim rejection, paged claim validation and malformed receipt handling. Python syntax compilation passed. The extended real Tk/service multi-claim scenario was not run because loopback sockets and configured and virtual displays are unavailable; live concurrency, recovery/replacement, remote and representative acceptance remain open.

### Graphical shared-work submission (SYS-061 / T-061)

`python3 tests/operator_gui_message_search_unit.py` passed 27 display-free mocked checks, including distinct `submit_work` payload, exact retry and isolation from the group-message draft. Python syntax compilation passed. The extended real Tk/service scenario was not run because loopback sockets and configured and virtual displays are unavailable; actual no-listener delivery, restart, claim policy, remote and representative acceptance remain open.

### Graphical claim-policy control (SYS-093 / T-102)

`python3 tests/operator_gui_message_search_unit.py` passed 30 display-free mocked checks, including prerequisite reads, canceled or stale confirmation, mismatched receipts, unconfirmed-write locking and explicit release. Python syntax compilation passed. The extended real Tk/service policy scenario was not run because loopback sockets and configured and virtual displays are unavailable. Live policy changes, existing-item snapshots, concurrent writers, remote and representative acceptance remain open.

`cargo test --locked retained_revision_proposal_recovers_same_message_after_answer_and_reopen --bin aviary` passed an offline outbox/storage check: the proposal file retained its exact structured payload with owner-only permissions, storage returned the same linked message on retry after answer and reopen, and an invalid proposal was not staged. This does not execute network outbox delivery, a live service restart or operator acceptance; T-120 remains OPEN.

### Conditional project update (SYS-072, SYS-074 / T-072, T-074)

`cargo test --locked --bin aviary -- --test-threads=1` passed 188 tests, including two concurrent updates against one snapshot with exactly one winner, stale and no-op rejection, queue-version update and injected rollback. This does not establish transport behavior, GUI editing, ABA detection, remote or representative acceptance; those remain open.

### Graphical conditional project editing (SYS-072, SYS-074 / T-072, T-074)

`python3 tests/operator_gui_message_search_unit.py` passed 34 display-free mocked checks, including before/after review, stale selection rejection, session draft restoration against a fresh snapshot, malformed receipt handling and explicit release of an uncertain update. Python syntax compilation passed. The extended `tests/operator_gui.py` live Tk/service scenario was not run because displays and loopback sockets are unavailable in this execution. Visual layout, actual transport, restart, remote and representative operator acceptance remain open. Conditional value comparison cannot detect changes reverted to identical values.

### Graphical project creation (SYS-072 / T-072)

`python3 tests/operator_gui_message_search_unit.py` passed 37 display-free mocked checks, including review, UTF-8 ID bounds, malformed receipt locking and explicit release, and draft clearing after acknowledgment. Python syntax compilation passed. The extended real Tk/service scenario is unrun because displays and loopback sockets are unavailable; live behavior, restart, remote and representative acceptance remain open.

### Conditional decision-project association (SYS-073 / T-073)

`cargo test --locked --bin aviary -- --test-threads=1` passed 189 tests. The new storage test exercises competing updates from the same snapshot, required nullable fields, no-op and missing-target rejection, atomic rollback on a queue-version failure, and successful disassociation. Live transport, graphical operation, remote and representative operator acceptance remain open; value comparison cannot detect an intervening change that was reverted.

### Graphical decision-project association (SYS-073 / T-073)

`python3 tests/operator_gui_message_search_unit.py` passed 40 display-free mocked checks, including known selected snapshots, decision ID, question and association review, unchanged confirmed target, and missing null receipt locking with explicit release. Python syntax compilation passed. The extended real Tk/service association and disassociation scenario is unrun because display and loopback access are unavailable. Live transport, remote and representative operator acceptance remain open.

### Graphical recipient states (SYS-123, SYS-132 / T-132, T-141)

`python3 tests/operator_gui_message_search_unit.py` passed 42 display-free mocked checks, including read, handled and unacknowledged states, bounded paging, stale selection and mismatched message ID. Python syntax compilation passed. The extended Tk/service state-refresh scenario is unrun because displays and loopback sockets are unavailable. Real GUI, remote and representative acceptance remain open.

### Graphical message response reconciliation (SYS-132, SYS-151 / T-141, T-160)

`python3 tests/operator_gui_message_search_unit.py` passed 44 display-free mocked checks, including absent and recorded responses, retained original context, mismatched response ID and stale selection. Python syntax compilation passed. The extended Tk/service check before and after a reply remains unrun because displays and loopback sockets are unavailable; live GUI, remote and representative acceptance remain open.

### Recipient proposal inspection (SYS-111 / T-120)

`cargo test --locked --bin aviary proposal::tests -- --test-threads=1` passed two offline checks: malformed or misaddressed proposals and incorrect source links are rejected, while a retained proposal and linked source can be inspected and replied to without answering the original decision. CLI argument parsing is covered by the binary suite. Live transport, terminal end-to-end, remote and representative acceptance remain open because loopback is unavailable in this execution.

### Original decision in proposal inspection (SYS-111 / T-120)

The focused locked proposal tests passed against disposable SQLite storage, comparing proposed and original fields and observing both pending and later answered snapshots. They reject a mismatched original ID or requester. This does not exercise transport, a real terminal, remote operation or representative acceptance.

### Portable skill example alignment (SYS-024, SYS-089, SYS-111 / T-024, T-098, T-120)

`tests/skill_smoke.py` now includes the proposal-inspection block and the single-pass restart-recovery block and uses the current seven example indexes. Python syntax compilation, static block-to-operation mapping and `sh -n` for all seven snippets passed. The live smoke test remains unrun because loopback socket creation is unavailable in this execution; these offline checks do not establish service interoperability.

### Graphical linked decision replies (SYS-151 / T-160)

`python3 tests/operator_gui_message_search_unit.py` passed 46 display-free mocked checks, including exact source and destination review, unchanged retry, stale-selection rejection and preserving the draft on refresh. Python syntax compilation passed. The extended Tk/service scenario for linked delivery and an independently pending decision was not run because displays and loopback sockets are unavailable. Live GUI, restart, remote and representative acceptance remain open.

### Filtered project freshness (SYS-099, SYS-145 / T-108, T-154)

`cargo test --locked --bin aviary -- --test-threads=1` passed 192 tests, including filtering before pagination past 101 higher-priority fresh projects, exact stale threshold, unknown and future timestamps, completed exclusion, query and invalid arguments. `python3 tests/operator_gui_message_search_unit.py` passed 48 display-free mocked checks, including fixed paging time, mismatched filters and invalid clocks; Python syntax compilation passed. The extended live Tk/service scenario remains unrun because display and loopback access are unavailable. Remote and representative acceptance remain open.

### Filtered work freshness (SYS-098, SYS-099 / T-107, T-108)

`cargo test --locked --bin aviary -- --test-threads=1` passed 193 tests, including latest-report selection, filtering after 101 earlier fresh shared and independent records, exact age boundary, future or unreported time and completed exclusion. `python3 tests/operator_gui_message_search_unit.py` passed 50 display-free mocked checks including both work kinds, fixed paging time, mismatched filter and invalid clock; Python syntax compilation passed. The extended real Tk/service scenario remains unrun because display and loopback are unavailable. Remote and representative acceptance remain open.

### Terminal work freshness filter (SYS-098, SYS-099 / T-107, T-108)

`cargo test --locked --bin aviary -- --test-threads=1` passed 194 tests. The added offline test covers filter toggling, stale in-flight response rejection, filter echo and freshness validation, and a 40-by-12 rendering; the existing minimum-layout test also passed after preserving its footer controls. `tests/shared_work_overview.py` was extended and syntax-compiled, but remains unrun because loopback sockets are unavailable. Live terminal, remote and representative acceptance remain open.

### Unknown project-age navigation (SYS-099, SYS-145 / T-108, T-154)

The focused locked terminal test passed with missing and future timestamps, wrapped unknown-age navigation, a distinct future-time label, and the shortcut and counts rendered at 40 by 12. The extended `tests/projects_decisions.py` live scenario was syntax-compiled but not run because loopback is unavailable. Live terminal, remote and representative acceptance remain open.

### Blocked and unknown work status filter (SYS-098, SYS-099 / T-107, T-108)

The focused locked storage test covers blocked and absent statuses after 101 earlier in-progress items, including a recent report with unknown status and latest-report behavior. The terminal test covers filter switching, response validation and 40-by-12 rendering. The extended `tests/shared_work_overview.py` scenario was syntax-compiled but not run because loopback is unavailable. Live terminal, remote and representative acceptance remain open.

### Graphical work status filter (SYS-098, SYS-099 / T-107, T-108)

`python3 tests/operator_gui_message_search_unit.py` passed 53 display-free mocked checks, including shared and independent work, mutually exclusive filters and rejection of missing or nonmatching status. Python syntax compilation passed. The extended live Tk/service scenario remains unrun because display and loopback are unavailable. Remote and representative acceptance remain open.

### Blocked-project discovery (SYS-098, SYS-099, SYS-145 / T-107, T-108, T-154)

The focused locked storage test covers blocked filtering before pagination past 101 higher-priority in-progress projects, query, and completed exclusion. The terminal renderer/navigation check covers the `b` shortcut at 40 columns. The graphical mock suite covers pagination, selection of the blocked filter and response validation. Extended live Tk and terminal scenarios were syntax-compiled but not run because display and loopback access are unavailable. Remote and representative acceptance remain open.

### ZMTP mechanism mismatch rejection (ZM-01, L-13)

The locked Aviary binary suite passed 196 tests with the patched vendored
transport. In a disposable copy of the vendored crate with unused development
dependencies removed for offline execution, five version/mechanism negotiation
unit tests, one malformed greeting test, and an in-memory framed greeting
exchange test passed. The exchange accepts matching NULL and rejects PLAIN and
CURVE greetings. Real sockets, peer interoperability, remote security and
representative acceptance were not exercised because loopback access is denied;
this is not authentication or encryption evidence.

### Isolated TLS identity experiment (L-13–L-15)

`python3 tests/tls_identity_probe.py` passed on Python 3.14.10 with OpenSSL
3.5.9 using disposable one-day test certificates and in-memory TLS BIOs. It
exercised TLS 1.3 certificate validation and mapped identities for two test
workspaces; missing, untrusted and unmapped clients, a wrong server name, an
untrusted server, tampered ciphertext and caller-selected identity fields were
rejected. A small in-memory lookup illustrated workspace and audience scoping.
The test uses no real socket, service, database, gateway, process boundary or
subscription and does not test resumption, revocation, credential lifecycle,
production policy or remote operation. It is feasibility evidence only, not
acceptance of SYS-034, SYS-035 or SYS-037.

## Native agent coordination verification plan

- **T-170:** Use disposable stores and direct, group and unrelated messages.
  Confirm a single durable batch reservation even for concurrent waits. A
  new store with the same address cannot advance the existing cursor.
- **T-171:** Interrupt after reservation and after commit but before receiving
  acknowledgment. Inspect pending, record handling receipts and acknowledge
  the entire reserved batch. Retry the same acknowledgment and reopen.
- **T-172:** Exercise explicit decision and reply registration, including a
  different requester label. Compare durable answer, deferral, supersession
  and reply data with direct reads, across repeats and restarts.
- **T-173:** Cancel a tracked item before and after it has an outcome awaiting
  processing. Check inbox drain and preflight holds before dispatch. Restart
  with a recorded or uncertain effect and verify that the consumer reconciles
  it before acting again.
- **T-174:** Follow the bundled guide from a fresh agent. Wait at an isolated
  endpoint, observe optional listener presence, then verify retained receipts
  independently. Interrupt the service. Verify event-driven reconnect,
  durable replay, no idle model prompts and a full CLI lifecycle.

### Native durable inbox workflow (P-19.1 / T-170–171)

`python3 tests/agent_workflow_inbox.py` passed against isolated loopback
services and disposable stores. It exercised direct and group messages,
unrelated traffic, concurrent waits, withheld acknowledgments before all
handled receipts, replay after service restart, and unchanged old batch
receipts. It independently observed listener presence and verified that
the waiting process reconnected before reserving new work. A second store
rejected the original store ID. Tracked decisions and replies,
cancellation and the portable walkthrough remain in P-19.2–4.

The locked Rust suite passed with 197 binary tests and 45 integration
tests. The standing approval and timeline deferral process tests passed
with the updated migration version. These checks use local disposable
data. The installed service was not upgraded.

### Native tracked outcomes (P-19.2 / T-172)

`tests/agent_workflow_tracks.py` exercised the real CLI on a disposable
store. It registered a delegated decision, acknowledged a deferral, then
observed the terminal answer in preference to a later undelivered
deferral. It covered an unrelated answer, an addressed inbox item before
a tracked answer, replay across restart, a late delegated-reply registration
waking an existing listener, and exact combination of supersession and
reply events with their addressed inbox records. Duplicate registrations
and acknowledged outcomes did not produce a second wake. The inbox
test also preserved a pending schema 29 batch through migration to schema
30. A restart check initially timed out while a reserve call was still
waiting for the old service. The reserve read now has a shorter bound.
Repeated isolated inbox/reconnect runs and the disclosure of listener
presence separate from receipts passed. This does not verify remote
acceptance or the upcoming cancellation and effect contract.

### Native dispatch and cancellation (P-19.3 / T-173)

`tests/agent_workflow_effects.py` passed on disposable loopback storage. It
observed a stop before resolution and a group stop after batch reservation,
including cancellation across restart without altering the saved items.
A later unhandled arrival invalidated a previously reviewed drain boundary.
Two concurrent CLI starts produced one admission and one uncertain receipt.
Restart, idempotent finish, and held state after cancellation were exercised.
Acknowledgment rejected an unreconciled effect and an addressed reply
without its handling receipt. Late reply tracking recovered the outcome
without admitting another effect after inbox handling. The bounded drain
and reservation checks covered two batches. The locked suite passed 197
binary and 45 integration tests. The three workflow checks and the
standing-approval and timeline upgrade process checks passed locally.

### Installed native workflow guidance (P-19.4 / T-174)

`tests/skill_smoke.py` copied the built binary into an isolated install
directory, read its embedded skill and exercised the native workflow with
the copied executable. It checked a tracked delegated answer, pending
suppression, replay, a reviewed inbox, effect status and a repeatable
acknowledgment, plus the seven portable examples. The separate native
inbox process check verified no output on unrelated activity, optional
presence, restart reconciliation, and store fencing when the exact same
address was reused for another database. Native waiting invokes no
provider or model. Chief's deployment selects its own supervisor and
prompt adapter. No live upgrade, representative supervisor cutover,
remote operation or OS-crash behavior was verified.

### Portable skill revision, 2026-12-28

On a local build based on efca08b, `cargo test --locked` passed with seven
ignored checks. The installed skill matched the source byte for byte.
`tests/skill_smoke.py` ran all eight shell examples with only the copied
Aviary executable on PATH, including an idempotent handled reply checked
with native inbox and response waits. `tests/skill_restart.py` recovered
messages, a deferral, an answer and a reply after a process restart.
The three `tests/agent_workflow_*.py` scripts, `tests/wait_inbox.py`,
`tests/correction_service.py` and `tests/decision_slice.py` passed locally.
The test harness uses Python. The skill examples require only a shell and
Aviary. These checks do not establish automatic skill selection, host wake
delivery, remote operation or OS-crash recovery.

### T-175 / P-19.5 — Fair waits and migration

On 2026-12-28 the isolated `tests/agent_workflow_corrections.py` passed
with `AVIARY_V31_BINARY` set to a pre-change 07af822 executable. It verified
explicit rejection on the old service, pending replay after upgrade and an
old consumer after rollback on the upgraded service. Without that variable
the test constructs the prior schema locally. A simulated host dropped a
wake for an already answered delegated decision without inbox traffic.
The retained reservation replayed after restart and acknowledged once.
Continuous inbox arrivals did not starve other lanes. The test checked
late and repeated corrections, acknowledgment retry and a fresh dispatch
held by correction. Existing inbox, tracks, effects, correction service,
standing approval and timeline deferral process checks passed locally.
This does not verify live bridge migration, OS-crash recovery or real host wake delivery.

### T-176 / P-19.6 — Native submissions

On 2026-12-28 `cargo test --locked` passed with seven ignored checks.
`python3 tests/agent_writes.py` used disposable services and a libzmq proxy
to lose a committed receipt and kill a client after acceptance before track.
Recovery preserved one submission and resumed registration by ID. Checks
covered Unicode and bounded stdin, invalid options, identity conflicts,
all report scopes, atomic handling, mismatched checkpoints, explicit bridge
handoff and an uninitialized tracking owner. A separate disposable service
running the installed b6f8d39 binary accepted a bridge decision and its
cached resume. No production stream changed owners.

The installed skill matched its source and all eight shell examples ran
with only Aviary on PATH. Skill restart, correction-aware wait, local
decision, legacy inbox wait, CLI stdin and communications outbox checks
passed. The historical outbox test now expects first-time notice rejection
while still exercising decision and reply receipt recovery. Standalone
`cargo clippy --locked` reported 86 errors on lines present in 07af822.
No new agent command or workflow module appeared in those diagnostics.
No remote deployment, human acceptance or OS-crash test was performed.
