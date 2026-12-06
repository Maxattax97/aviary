# Grouped requester wrapping: local evidence (2026-12-05)

On Linux with loopback, this increment passed `cargo test --locked -- --test-threads=1`
(87 unit and 40 integration tests; the separate primary queue tmux test was
ignored in that run), `cargo fmt --package aviary -- --check`, and Python checks
`tests/group_wrap_terminal.py`, `tests/terminal_pty.py`, `tests/skill_smoke.py`
and `tests/grouped_decisions.py`.

The key-handler test covers empty, single and multiple members, page transitions,
reverse traversal, cancellation, shifted pages and the 1,000-page limit. The
local PTY test forces multiple requester pages, wraps from first to last and
back, and confirms all original decisions remain unanswered. Its first run
passed those checks but timed out while exiting because `q` closes the group
view first; after correcting the exit sequence, the complete test passed.
Independent page snapshots, other lists, physical terminals and representative
operator acceptance remain outside this evidence. P-16.5 remains OPEN.
