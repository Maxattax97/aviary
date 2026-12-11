# Wrapped editor renderer, 2026-12-11

On a clean archive of `d1d7af88667306b14a6a5e0d8cef589813d3c318`, the
`cursor_and_selection_follow_wrapped_input` test failed: with an eight-column
Ratatui test backend, the expected insertion point was on the second visual
line but the cursor stayed at the origin. This is a renderer-level
reproduction below the supported terminal minimum, not a live-terminal report.

The isolated candidate, with `src/client.rs` Git blob
`af73be6aaa12a54c83e7b99d183b3a8f65091868`, passed that check for wrapped
text, selection, spaces, a wide grapheme, end-of-text and cursor movement
without leaked internal marker colors. It uses the same wrapped layout for
the cursor, selection and displayed paragraph. On Linux 7.3.4 x86_64, rustc
1.90.0, Python 3.14.8 and tmux 3.8 with local loopback:

- `cargo fmt -p aviary -- --check` passed.
- `CCACHE_DISABLE=1 cargo test --locked --offline -- --test-threads=1` passed
  111 binary and 45 integration tests; seven terminal integration tests were
  ignored by default.
- `tests/instruction_unicode_terminal.py`, `tests/recipient_edit_terminal.py`,
  `tests/reply_edit_terminal.py`, `tests/search_lookup_edit_terminal.py`,
  `tests/selection_terminal.py`, `tests/terminal_signals.py`,
  `tests/long_recipient_terminal.py`, and `tests/terminal_pty.py` passed.
  These exercise normal editing and restoration; they do not independently
  demonstrate a live editor input wrapping at the supported minimum size.

An attempted long numeric history-lookup case did not reproduce wrapping:
that editor deliberately clips its preview before it reaches the line edge.
The checks do not establish physical terminal, platform, remote or
representative operator acceptance. P-16.9 remains OPEN pending the complete
editor and restoration matrix.
