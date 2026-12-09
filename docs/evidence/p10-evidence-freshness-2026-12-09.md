# P-10 evidence freshness and criterion audit

On 2026-12-09, ran `evidence_current` from `scripts/ticket_report.py` against
all eight recorded evidence items for P-10.1 through P-10.4. All returned
false. A direct comparison of their shared historical revision
`d7f9e4a9b5819f5a1eb533825cd7167c2d49763f` with HEAD
`9003941c6b16ff68705fa9718a3a66cf8ea9444a` found changes in declared affected
paths, including `src/client.rs`, `src/network.rs`, `src/protocol.rs`,
`src/storage.rs`, `src/storage/queue.rs`, `tests/support.py`,
`tests/terminal_reconnect.py`, `docs/requirements.md` and `docs/tickets.md`.
The worktree also contains uncommitted changes. Historical passes remain useful
context but cannot certify the present snapshot.

The P-10.3 ticket cites SYS-045 and SYS-057 as well as SYS-086. Its draft
register contained only the SYS-086 routing criterion. Added draft entries for
generated submission identity and unknown-outcome retry (T-045), and target
and intended effect before confirmation (T-057). P-10.4's ticket also calls
for a directed terminal send to a resumed waiter, which was not represented in
its draft criteria; added a draft entry. These are incomplete inventory
entries with no new PASS evidence. All four review flags remain false.

Next run `tests/wait_inbox.py`, `tests/wait_inbox_boundary.py`,
`tests/agent_inbox_restart.py`, `tests/named_recipient_terminal.py`,
`tests/terminal_lost_ack.py`, and `tests/skill_restart.py` against a committed
candidate with loopback access. Audit each obligation against its actual
procedure and relevant revision, and separately obtain the representative and
cross-machine evidence the backlog requires. This source comparison and prior
local PTY reports do not establish current terminal, remote, crash, or operator
acceptance. P-10.1–P-10.4 remain OPEN.
