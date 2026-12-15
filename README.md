<p align="center">
  <img src="assets/aviary.svg" width="112" alt="Aviary logo">
</p>

# Aviary

Aviary is a communication service and terminal attention interface for a human operator and agents working across processes or trusted machines. Agents explicitly submit decisions when they need operator action; ordinary messages stay in addressed inboxes and completion notices appear separately. Agents can request decisions, exchange targeted messages, report completed work, and recover accepted communications after a service restart. The service runs independently of the terminal interface and does not manage agent execution.

**Status:** Aviary is an evolving prototype, not a V1 release. The core workflows below work locally; two-machine, OS-crash, supported-platform and representative-operator acceptance are still open. The protocol and CLI are provisional. See [verification](docs/verification.md) for actual evidence and [tickets](docs/tickets.md) for remaining work.

**Terminal:** The interface uses terminal-scheme-aware colors with basic-color and monochrome fallbacks; broader terminal and theme validation remains open; see the [terminal verification matrix](docs/terminal-support.md). Press `?` for keyboard help, or Ctrl-G during text entry; Esc closes help without discarding the view or draft.

**Trust boundary:** The service has no authentication, authorization or encryption. Any process that can connect can read communications, impersonate a participant and submit answers. It listens on `127.0.0.1:7432` by default; expose it only to an explicitly trusted network. Participant and channel names are routing labels, not security identities.

## Build and start

A Rust toolchain and C/C++ compiler are required for a source build. The target platforms are Linux, macOS and BSD, including glibc and musl Linux environments; verification currently focuses on Fedora first. Other targets are not yet verified. The terminal is intended to work directly, in tmux and in Herdr panes.

```sh
cargo build --locked
./target/debug/aviary tui
```

With no address, `tui` starts or reuses the service on `127.0.0.1:7432` with a per-user database and log, independent of the current directory. Run `aviary paths` to see them. It checks the service protocol and canonical database path before reuse, and the service continues after the interface exits. `aviary tui --local-address 127.0.0.1:PORT` uses another IPv4 loopback port for the same workflow; an explicitly supplied positional address connects only and never starts a service. Default startup refuses to choose a store when it finds legacy SQLite files in the current directory; see the [data transition guide](docs/data-transition.md). A conflicting or unidentifiable listener is an error. This identity check is not authentication.

Run `aviary --help` or `aviary <command> --help` for the command-line interface.

To explore the interface with sample work, open `aviary tui` once, then run this in another terminal:

```sh
python3 scripts/seed_demo.py
./target/debug/aviary tui
```

The script adds five decisions, five operator messages and three completion notices to the service at `127.0.0.1:7432`. Pass a different `host:port` to seed another service. The sample records persist in that service's database, and no agents are actually waiting for replies. Each run adds a fresh set; use a disposable database if you do not want sample records in your regular one.

The service defaults to the per-user database and `127.0.0.1:7432`. To choose both the database and listener:

```sh
./target/debug/aviary serve /path/to/aviary.sqlite 192.168.1.10:7432
```

Use an address assigned to the host and a trusted network. Keep the service running while clients connect; closing the interface does not stop it. Stop a foreground service with Ctrl-C or SIGTERM; for an automatically started service, obtain its current PID using `aviary call 127.0.0.1:7432 '{"op":"service_info"}'` and send SIGTERM to that process. It stops taking new work after observing the signal and lets a request already being processed finish; replies may still be lost, so retry unknown outcomes with the same identity. A service takes an advisory exclusive lock on its database file and refuses a second Aviary service using the same file, including hard-link and symlink aliases; use a separate database for a separate service. The lock does not prevent non-Aviary programs from changing the database. The SQLite database and its WAL can contain private work: protect their directory and do not remove the WAL while the service is running.

## Ask for a decision

In another terminal, submit a request. Choose a new deployment-wide `identity` for each new submission; the recommendation is a zero-based index.

```sh
./target/debug/aviary call 127.0.0.1:7432 '{"op":"submit","request":{"identity":"example-decision-1","agent":"agent-1","question":"Proceed?","options":["No","Yes"],"recommendation":1,"reason":"Checks passed"}}'
./target/debug/aviary tui 127.0.0.1:7432
```

The first command returns a JSON `id`. Replace `1` below with that ID to wait for an answer or deferral, or retrieve the current answer later:

```sh
./target/debug/aviary wait 127.0.0.1:7432 1
./target/debug/aviary call 127.0.0.1:7432 '{"op":"get","id":1}'
```

The interface presents a recommendation first and preselects it, marks that choice `[recommended]`, and shows its reason separately. Without a recommendation, it preselects the first suggestion, or the custom choice when there are no suggestions, without a recommendation marker. Selection never submits an answer; Enter explicitly confirms a suggestion or opens the custom editor. `o` opens the full selected answer and reason. Enter submits custom text and Esc cancels editing. Ctrl-O suspends the answer for navigation and resumes it on its original decision; one answer draft can be held at a time. If that decision is no longer on the refreshed page, the terminal retains the draft and warns before any explicit submission. The draft remains in memory only. The response distinguishes suggested and custom answers. A second decision is rejected.

An answered decision can receive a separate linked correction through the [CLI operations](docs/cli.md) or from decision history in the terminal: press `C`, inspect the original and recipient, enter the correction and press Enter to send. Section `4` of decision history shows corrections and recorded receipt states. If sending is unconfirmed, Enter retries the unchanged draft and identity; Esc offers to discard it. The requester can discover retained corrections with `wait-correction` and explicitly acknowledge them; the original answer is unchanged. An acknowledgment is a client claim and does not establish that an earlier action was prevented or reversed. The terminal workflow still needs live verification.

In history, `5` opens a related-activity timeline. New decisions, messages, notices, answers, supersessions, dismissals and correction events have service timestamps and stable sequence ordering; earlier outcomes or corrections have no reconstructed event time. Direct links and shared activity bring records together, and answer or dismissal state on a creation record is current state.

| Key | Action |
| --- | --- |
| Tab | Switch focus between the item list and details |
| `h` / `l`, left / right | Navigate requests, messages or notices |
| `j` / `k`, up / down | Move through the focused list, select an answer, or scroll message and notice details |
| Page Up / Page Down | Scroll the focused details |
| `1`–`9`, Enter | Select one of the first nine choices; confirm the selection |
| `c` / `o` | Open request context / selected answer detail |
| `H` / `g` | Open history for the current request or inbox message / look up history by kind and ID |
| `V` / `S` | In history, inspect the root record snapshot / mark that revision seen; `S` also marks the selected inbox, notice or group member |
| `G` | Inspect the original requesters and answer states in the selected decision group |
| `/` | Search retained records; Enter opens the selected result |
| `v` | Show the operator overview; press `p` for projects, `a` for agent statuses, or `b` for client and service build identities |
| `r` | Open or leave the resurfacing view from Decisions; `a` acknowledges a due item and `A` retries an unconfirmed acknowledgment |
| `d`, `p` then `0`–`5` | Defer to the bottom of this priority; override importance |
| `F` then `0`–`5` or `a` | Show decisions at or below that effective importance, or show all; Esc cancels |
| `f` | Compose a follow-up to the originating agent from a decision or notice |
| `n`, `i`, `m`, `w` | Switch to notices or inbox, compose an instruction, or compose shared work; `n` and `i` also return from their respective views |
| `q`, Escape | Return from a view or quit; Escape cancels editing |

The focused region is labeled and the selected item is marked with `>`. The list and details appear side by side in wider terminals and stack in narrower panes. The interface asks for at least 40 × 12; other size and terminal support remains under verification. Details scroll by visible lines, and the selected answer follows navigation. On resize, the interface maps the first visible text position into the newly wrapped details; a wider pane can show earlier text, and grapheme clusters are kept together, but terminal-specific widths need broader verification. Importance defaults to 0; higher values appear first and ties begin in submission order. Deferring keeps the decision pending, moves it to the bottom of its priority, and records a notice retrievable by the requesting agent. An agent can swap two decisions at equal importance using the documented queue operation. The list abbreviates long questions; `c` pages through the full question and context, and `o` pages through the selected answer and recommendation reason. Optional exact action details are displayed with control characters escaped; Aviary never executes them. Other terminal control characters are rendered as spaces.

The filter uses the effective priority after project inheritance and overrides. For a duplicate group it selects an eligible original request; the group counts still include all members. It changes only the view. Upgrade the service before using the filter: an older service cannot serve the filtered read.

The decision queue groups requests only when their decision content matches exactly, including supplied context and activity. It shows the number pending and total originals, and `G` opens a paged list of requesters and their answer states; Enter opens the selected original's history. The displayed decision ID is the individual target: confirming an answer affects that request only, and other requesters remain pending. The highest-priority pending member determines a group's queue position. Decision counts report original pending requests, so they can exceed the number of displayed groups. Upgrade the service before using a terminal with grouped decisions; the individual CLI queue remains available.

Decision-list seen cues are `U` for unseen, `S` for seen, `C` for changed and `?` for unavailable; `?` help also lists these meanings. Seen records that an operator opened or explicitly marked a particular version, not that it was understood or acted upon.

Click the list or detail pane to focus it, click a list row to select it, or click the inbox and notices labels to navigate. Mouse clicks do not submit actions.

Decisions and notices show their service receipt time and an advancing age. Records created before receipt-time recording, future timestamps, and unavailable clocks display an unknown age; age does not alter queue ordering.

Open notices appear by priority, from 5 through 0, followed by unspecified priority. Agents can inspect ordering revisions and swap two open notices within the same priority; see the CLI reference for the retry and stale-update contract.

Resurfacing is disabled until configured with the [CLI policy operations](docs/cli.md). The `r` view groups exact matches and shows the policy, due and pending counts, and the oldest due original. It uses the same answer controls as the decision queue. Acknowledging with `a` schedules the displayed original's next interval without answering it or changing the ordinary queue order; other due originals remain visible. If its outcome is unconfirmed, `A` retries the same action while the terminal remains open. Unknown and future timestamps are counted in the view rather than treated as old. The view refreshes when the service reports the next time boundary and after change hints or reconnect; clock adjustments may affect timing.

A brief `New decision received` notification can appear even if the decision belongs on another queue page; it does not move the current selection or draft. It is local to the open interface and can be delayed while reads pause or fail.

An instruction defaults to the `all` group. In its composer, Ctrl-T opens the recipient editor; enter a channel member's name and press Enter to select it, or use Ctrl-D there to select the group. The destination is displayed before Enter sends. Long names are abbreviated in the composer; Ctrl-R opens the complete escaped recipient in pages, and Esc returns without sending. An unknown recipient is rejected rather than sent to the group. A failed or unconfirmed submission retains its destination, identity and text for an explicit unchanged retry.

From a decision or completion notice, `f` composes a follow-up to its originating agent. The composer displays the agent and source before Enter sends. Both `operator` and the originating label must be members of `all`; an unavailable route is rejected. The retained source link is available through history and `get_followup`.

From a pending decision, `X` composes a linked message that explicitly supersedes it; the composer states that Enter sends the message and resolves the decision. The message and distinct supersession outcome commit together. A normal `f` follow-up leaves the decision pending. Upgrade service and clients together: schema 24 prevents older services from opening the upgraded database, and older wait or get calls receive an explicit error for superseded decisions.

## Messages and notices

Create a channel with its participant labels, then send a direct message:

```sh
./target/debug/aviary call 127.0.0.1:7432 '{"op":"create_channel","channel":{"name":"team","members":["agent-a","agent-b"]}}'
./target/debug/aviary call 127.0.0.1:7432 '{"op":"send_message","message":{"identity":"example-message-1","channel":"team","sender":"agent-a","target":{"kind":"participant","name":"agent-b"},"body":"Please review","context":"Work description","activity":"task-1"}}'
./target/debug/aviary call 127.0.0.1:7432 '{"op":"inbox","participant":"agent-b"}'
```

Ordinary channel membership is immutable. The service creates reserved group `all` with `operator` at startup and retains any existing members. Agents run `aviary join-all ADDRESS PARTICIPANT` before reading or waiting on their inbox. Repeating enrollment is safe and keeps the label enrolled across disconnects and restarts. Replace legacy `create_channel` setup scripts for `all` with enrollment for each intended label. A group target, `{"kind":"group"}`, addresses every member except the sender; recipient membership is captured at acceptance. Inbox reads are non-destructive. For large inboxes use `{"op":"inbox_page","participant":"agent-b","offset":0}` and follow `next_offset` until it is null. For history, call `history_page` with the root `kind` (`decision`, `message` or `notice`), `id`, `section` (`decisions`, `messages`, or `outcomes`) and an initial `offset` of 0; follow `next_offset` separately for each section. A direct message can set `"expects_reply":true`; its recipient uses `reply_message`, and the requester can retrieve the response with `get_message_response` or `aviary wait-message ADDRESS ID`.

Press `i` in the terminal to open the non-destructive `operator` inbox. Use `h`/`l` to move between messages and `j`/`k` to scroll their details, including sender, work context, message and activity; `i` or `q` returns. For a direct message requesting a response, press `r`, enter a deployment-unique reply identity and text, then review and confirm. Both fields support grapheme-aware cursor movement and selection; Ctrl-N inserts a newline in reply text. After a failed or uncertain send, retry the unchanged draft with the same identity; the draft lasts only while the interface remains open. A request may already have been answered even if the reply control is shown. Press `U` to toggle a server-filtered view of messages without a recorded handled state; read messages remain in that view. Each page is a separate snapshot, so concurrent changes can shift results. Press `R` to record the operator recipient as read or `D` to record it as handled. The selected message shows the recorded state, or unknown when unavailable; no state recorded does not mean it was not read. These explicit states only move forward; retrying is safe and does not change other recipients. They are separate from the `S` seen marker and do not send a reply. Press `A` to review and atomically mark the selected message handled with a linked reply to its sender; retain the identity and unchanged text for an uncertain retry. For a supported tmux origin reference in the message context, `O` in the inbox, Awaiting responses view, or message-rooted history can switch to that existing pane; see the CLI reference for the format and same-session checks. The inbox has no unread marker and loads one response page at a time; moving across a page boundary may briefly show a loading state. The list indicates when more records are available without claiming a total.

Press `m` to compose an instruction to group channel `all`, or `w` to compose a shared-work item. The destination is shown before sending; press Enter to send. After acceptance the terminal reports the audience size. It can also report participant-labeled listener connections observed among the retained audience; otherwise presence is unknown. This is transient, unauthenticated connection evidence, not a read receipt. The recipient editor supports cursor movement and Shift-selection; Escape cancels its changes. Left and right arrows move by Unicode grapheme, and Backspace/Delete remove a whole grapheme. Shift with the arrows or Home/End selects text; typing, pasting, Backspace, or Delete replaces or removes the selection. Home/Ctrl-A and End/Ctrl-E move to the start or end of the current line. Ctrl-N inserts a newline, displayed as `↵` in the compact draft preview. Bracketed paste is inserted as text, including newlines, without sending; Enter sends explicitly. This depends on the terminal sending bracketed paste sequences. Enroll at least one agent before sending to the default group. Group delivery addresses the other members at acceptance and does not establish that any agent is monitoring its inbox. If the send is rejected or unconfirmed, the open draft is locked with its exact content and identity for an explicit Enter retry; Esc asks before discarding it. Ctrl-O suspends the draft while navigating, and `m` on the decision screen resumes it. It does not survive terminal exit. Direct and group messages remain available through the CLI. Shared work is a separate durable queue; the service policy selects single or multiple claimants for new items. Agents use the CLI operations in [the reference](docs/cli.md) to discover, claim, release, recover, and resolve items.

For each new `submit_notice`, agents supply an identity, agent, work, result, and explicit integer priority from 0 to 5. Use 2 for ordinary updates and choose by impact. The service still accepts legacy submissions without a priority and displays them as unspecified. The interface shows open notices and retains dismissed ones. It loads one notice response page at a time; a `+` after the count means additional notices exist, and h/l loads adjacent pages.

In the terminal, `v` shows a snapshot of pending decisions, retained operator messages and open completion notices. Retained messages include previously read items; they are not an unread count. In that overview, `s` opens unresolved shared work and `i` opens independently reported work, with explicit reports and freshness; missing fields are unknown, and `n`/`b` traverse bounded pages. `p` opens projects and `a` opens agent reports. In a work or project view, `H` opens the selected item's linked pending decision in history; `q` returns to the overview. The overview refreshes on change hints and displays unavailable while disconnected. `/` searches retained decisions, messages and notices using a literal substring (ASCII case-insensitive), including their text, originating agent and work context. Enter opens the selected result; `n`/`p` change result pages, `e` edits the query, and Esc closes search. Search results and history pages are separate snapshots. `H` opens history for the current decision or inbox message. `g` looks up a decision, message or notice by ID, including completed records. Both the search query and numeric ID fields support cursor movement and Shift-selection. In message history, `4` shows the accepted audience and recorded read, handled or unacknowledged state; `R` refreshes and `[`/`]` change recipient pages. Unacknowledged means no state was recorded. In history, `1`/`2`/`3` select decisions, messages or outcomes; arrow keys and Page Up/Down scroll through records, `R` retries a read, and `q` returns. Records are displayed together as JSON and grouped by section, not a global timeline. Additional bounded pages load when scrolling past a boundary; each is a separate snapshot, so concurrent changes can shift offsets.

Run `aviary watch ADDRESS` to stream agent-facing connection and change hints; reconcile against the durable queue or inbox on connection and after a hint. Hints can coalesce and the local revision is not a durable cursor.

The [CLI and operation reference](docs/cli.md) documents every current operation, result shape and an executable workflow. The [portable agent skill](skills/aviary/SKILL.md) contains CLI examples for decisions and messaging and can be copied to a compatible agent or supplied as instructions. An installed binary provides the matching files without a checkout: `aviary skill` prints the skill and `aviary skill --reference` prints the operation reference. It does not require MCP.

For larger operations, use `aviary call ADDRESS - < operation.json` to read the JSON from standard input instead of passing it as a command-line argument. The input and wire-frame limits are described in the CLI reference.

## Reliability and interface limits

The service uses ZeroMQ ROUTER/DEALER over TCP and SQLite WAL with `synchronous=FULL`. A successful application response follows the durable commit. The service does not wait for a disconnected or full reply queue; a reply may be lost even after commit. On a timeout or disconnect, acceptance is unknown: retry the **same content with the same identity**. An identical retry returns the original ID; conflicting content or a different submission type under that identity is rejected. Keep the ID for later retrieval. The intended durability boundary covers service or OS crash with intact storage and a functioning storage stack; storage loss and backup recovery are outside it. Local process-kill tests do not establish OS-crash or power-loss behavior.

The terminal subscribes to change hints and rereads durable state on a hint or reconnect. A disconnected subscription is shown, and a failed read can be retried with `R`. A failed decision or other action is shown as not confirmed; check current state before retrying, because a lost reply can hide an accepted action. It does not automatically resubmit decisions. Queue refreshes and submissions run in the background. While an action is pending, the interface ignores further actions and shows that the outcome is unknown; Ctrl-C or an external SIGINT or SIGTERM requests exit, which may wait for the transport timeout. The terminal restores its settings on these exits; unsent drafts do not survive exit. The CLI prints JSON on success and exits nonzero on errors. Version-2 requests are limited to 1 MiB and responses to 3 MiB per ZeroMQ frame; version-1 responses remain limited to 1 MiB. Upgrade the service before clients. The terminal loads one decision and notice page at a time; h/l crosses page boundaries. A plus sign indicates more decisions beyond the current page. Offset pages can shift as a queue changes; exceptionally large records imported from older databases can still exceed a response frame. Inbox, decision, notice and history page responses read records incrementally. Legacy unpaged list, inbox and history operations can exceed the frame limit; inbox and history page operations provide bounded wire responses. The transport envelopes and CLI schema are provisional; update service, CLI and skill together. The [architecture](docs/architecture.md) and [decisions](docs/decisions.md) describe the contract and remaining choices.

## Verify

```sh
cargo test --locked
python3 tests/terminal_pty.py
python3 tests/terminal_render.py  # requires tmux
python3 tests/terminal_lost_ack.py  # requires system libzmq
python3 tests/terminal_arrivals.py
python3 tests/terminal_signals.py
python3 tests/decision_slice.py
python3 tests/attention_smoke.py
python3 tests/terminal_reconnect.py
python3 tests/terminal_partial_refresh.py
python3 tests/startup_smoke.py
python3 tests/storage_limit.py  # Linux per-process file-limit fault fixture
python3 tests/default_listener.py  # Linux procfs; skips if port 7432 is occupied
python3 tests/skill_smoke.py
python3 tests/cli_reference.py
python3 tests/cli_stdin.py
python3 tests/zeromq_interop.py  # requires system libzmq
python3 tests/two_machine_smoke.py  # local rehearsal only
python3 tests/tmux_smoke.py  # requires tmux
```

Build first for the Python 3.10+ smoke tests. They use an isolated temporary database and loopback sockets; the terminal test requires a POSIX pseudo-terminal. The tmux smoke test starts its own isolated tmux server; the interoperability test requires a system libzmq shared library. These checks exercise actual client workflows but do not replace the two-machine, OS-crash, platform and operator checks in the [verification plan](docs/verification.md).

Further project documents: [requirements](docs/requirements.md), [architecture](docs/architecture.md), [decisions](docs/decisions.md), [verification](docs/verification.md), and [implementation backlog](docs/tickets.md).

## Projects

Projects are managed labels independent of agents and workspaces. Create and list projects with `create_project` and `list_projects`; update status and default priority with `update_project`. Status is `in_progress`, `blocked` or `completed`; priority is 0–5. Associate an existing decision using `associate_decision` and `project_id` (pass `null` to remove the association). Unoverridden decisions inherit project priority; explicit `set_importance` overrides continue to win when the project default changes. Use `clear_importance` to remove a decision override and return it to inherited priority.

The overview reads active projects using `active_projects_page`, in descending priority and ID order. Upgrade the service before the terminal; older services do not support this operation. Pages are independent snapshots and may shift while projects change.

Agents can report owners and a meaningful update for a project with `report_project_work`. The in-flight project view displays the latest report and a linked pending decision, and shows missing reports as unknown. It currently covers managed projects, not all work in the service; see the [CLI reference](docs/cli.md) for the retry contract.

The project view labels the age of each report fresh, stale or unknown alongside the project's state. The provisional stale threshold is one hour; set `aviary tui --stale-after SECONDS` to change it. The label compares service and terminal wall clocks, and a recent report does not establish health.

```sh
./target/debug/aviary call 127.0.0.1:7432 '{"op":"create_project","id":"launch","description":"Launch work","status":"in_progress","priority":4}'
./target/debug/aviary call 127.0.0.1:7432 '{"op":"list_projects"}'
./target/debug/aviary call 127.0.0.1:7432 '{"op":"associate_decision","id":1,"project_id":"launch"}'
```
