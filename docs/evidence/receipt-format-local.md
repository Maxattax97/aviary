# Receipt timestamps and durations: local evidence (2026-12-05)

On Linux with loopback, this increment passed `cargo test --locked -- --test-threads=1` (80 unit and 40 integration tests),
`cargo fmt --package aviary -- --check`, `python3 tests/terminal_pty.py`, `python3 tests/skill_smoke.py`, and
`python3 tests/receipt_age_terminal.py`.

Controlled tests check positive and negative offsets, UTC fallback, unavailable
and unrepresentable times, daylight-saving offsets in a fixed POSIX timezone,
and 850 seconds rendered as `14m 10s`. The local PTY check observes advancing
receipt ages for a decision and a notice, with the database records and decision
order unchanged. These checks do not establish behavior on other supported
platforms or representative operator acceptance. P-16.3 remains OPEN pending
its full criterion audit and those acceptance gaps.
