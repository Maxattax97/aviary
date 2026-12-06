# Detail property layout: local evidence (2026-12-05)

On Linux with loopback, the increment passed `cargo test --locked -- --test-threads=1` (81 unit and 40 integration tests),
`cargo fmt --package aviary -- --check`, and the terminal, skill, redraw, capability and receipt-age checks
in `tests/`. `python3 tests/detail_layout_terminal.py` inspected decision and
notice fields at widths 40 and 100 in color and `NO_COLOR` tmux sessions,
including a long multiline decision. `terminal_capabilities.py` separately
checks basic color and monochrome output in direct PTY and tmux workflows.

The renderer test checks value alignment and verifies that supplied text
resembling a UI label is not emphasized. An initial live fixture looked for a
whole word split by narrow wrapping; it was revised to check an unambiguous end
marker and passed. These automated local checks do not establish representative
operator or physical-terminal acceptance. P-16.1 remains OPEN pending its full
criterion audit and representative review.
