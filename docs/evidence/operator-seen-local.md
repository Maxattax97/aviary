# Operator seen state: local evidence (2026-12-05)

On Linux with loopback, the product and test sources in this commit passed
`cargo test --locked -- --test-threads=1` (76 unit and 39 integration tests),
`cargo fmt --package aviary -- --check`, `tests/terminal_pty.py`,
`tests/skill_smoke.py`, `tests/correction_terminal.py`,
`tests/correction_terminal_lost_ack.py`, `tests/seen_decision_terminal.py`,
`tests/seen_history_terminal.py`, `tests/seen_inbox_notice_terminal.py`,
`tests/resurfacing_terminal.py`, `tests/grouped_resurfacing_terminal.py`,
`tests/terminal_partial_refresh.py` and `tests/terminal_reconnect.py` (Python
checks invoked with `python3`). The decision test opens one record, leaves a
second unseen, changes the first and reopens the terminal; history and explicit
inbox/notice marking are exercised separately. The Rust suite covers delayed
marks, migration rollback and retained records, and snapshot behavior.

The first formatting check reported unformatted staged source; formatting was
applied before the final build and terminal refresh checks. The earlier Rust and
other live checks ran on the same source before whitespace formatting. These are
local process and PTY results, not proof of remote or OS-crash behavior or
representative operator acceptance. L-17 remains OPEN pending its complete
criterion-level audit and broader acceptance.
