# Recommendation presentation: local evidence (2026-12-05)

On Linux with loopback, this increment passed `cargo test --locked -- --test-threads=1` (80 unit and 40 integration tests),
`cargo fmt --package aviary -- --check`, and `tests/terminal_pty.py`, `tests/skill_smoke.py`,
`tests/decision_slice.py` and `tests/tmux_smoke.py` with `python3`.

The renderer test checks a non-first recommended choice, one recommendation
marker, a separate rationale, a long option, and an unrecommended request with
no marker or redundant recommendation property. The local decision and tmux
workflows verify that the recommendation is shown and remains unanswered until
explicit confirmation. These local PTY and tmux checks do not establish
representative operator acceptance or all physical terminal behavior. P-16.2
remains OPEN pending its complete criterion audit and representative review.
