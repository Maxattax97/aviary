# Custom-answer cursor at narrow widths, 2026-12-11

In a clean archive of `c386a100b3e3055b72bd8ec3d866364ab429b4e9`, the
extended `tests/instruction_unicode_terminal.py` reproduced a wrong cursor
position: in a long custom answer at 40×12 the character at the insertion
point was not under the visible block cursor. The extended test had Git blob
ID `c523daa64706fe03a38638ee60e01d0b5a5a7fc6`.

An isolated candidate used the actual queue detail width for its custom
answer preview, preserved the original grapheme positions during rendering,
and kept the insertion character inside the visible preview. Its formatted
`src/client.rs` has Git blob ID `253517ccfd7482f9f578a1da06c85df1ca097e84`.
On Linux 7.3.4 x86_64, rustc 1.90.0, Python 3.14.8 and tmux 3.8 with local
loopback, these passed:

- `cargo fmt -p aviary -- --check`.
- `CCACHE_DISABLE=1 cargo test --locked --offline -- --test-threads=1`:
  108 binary tests and 45 integration tests passed; seven terminal integration
  tests were ignored by the normal suite. The new renderer test covers
  insertion positions in ASCII and wide-character drafts at 40×12 and 100×24.
- `python3 tests/instruction_unicode_terminal.py`: the formerly failing
  long-answer insertion point is covered after 40×12 and 80×24 resizes, along
  with the existing Unicode editor and cursor visibility checks.
- `python3 tests/terminal_signals.py`, `tests/selection_terminal.py`,
  `tests/decision_slice.py`, `tests/terminal_pty.py`, and `tests/tmux_smoke.py`:
  signal restoration, selection, decision handling and broader local terminal
  workflows passed.

This is a focused custom-answer fix. Other editors, wrap and resize cases,
physical terminals, supported platforms and representative operator acceptance
still require their own checks; P-16.9 remains OPEN. Local process and PTY
results are not remote or OS-crash evidence.
