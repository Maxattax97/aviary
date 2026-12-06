# Notice ordering and swap: local evidence (2026-12-05)

On Linux with loopback, this increment passed `cargo test --locked -- --test-threads=1` (77 unit and 39 integration tests)
and `cargo fmt --package aviary -- --check`. The following Python checks also passed: `terminal_pty.py`,
`skill_smoke.py`, `notice_order.py`, `notice_order_terminal.py`,
`notice_priority_terminal.py`, `schema_fixture.py`, `terminal_partial_refresh.py`
and `storage_limit.py`, all under `tests/` and invoked with `python3`.

The notice-order workflow covers mixed and absent priorities, multi-page
ordering, same-priority swaps, stale and conflicting identities, rollback,
unread replies and restart, competing swaps, dismissal races, revision
exhaustion and upgrade from schema 16. The terminal check observes an agent's
swap in an already-open local tmux view; the Rust migration test injects a
failure and checks rollback and retained records. These local process and PTY
checks do not establish actual OS-crash recovery, remote behavior, every possible
race or representative operator acceptance. P-16.4 remains OPEN pending its
criterion-level evidence audit and broader acceptance.
