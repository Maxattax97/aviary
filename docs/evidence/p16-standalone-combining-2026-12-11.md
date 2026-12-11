# Standalone combining character in an editor, 2026-12-11

With local loopback and tmux at 40×12, the clean baseline
`ad1707723a10d70ce28fceb669ee5ab31e3e423d` displayed a combining mark after
a newline attached to the newline symbol, instead of as a separately visible
editable grapheme. `tests/combining_after_newline_terminal.py` reproduced the
issue through the instruction composer.

The isolated candidate renders each original grapheme separately and gives a
standalone zero-width mark a visible dotted-circle base; the submitted draft
is unchanged. Its `src/client.rs` Git blob is
`255f5e4ddf4a01d5d91215da34341c30ebd88a74` and its live test blob is
`2a4cd913f955030831ba74bfe1bcd0ff2607dfcf`. On Linux 7.3.4 x86_64,
rustc 1.90.0, Python 3.14.8 and tmux 3.8:

- `python3 tests/combining_after_newline_terminal.py` passed: the block cursor
  reaches the distinct mark; Delete and reinsertion work; the delivered body
  retains the original newline and combining mark.
- `CCACHE_DISABLE=1 cargo test --locked --offline -- --test-threads=1` passed
  112 binary and 45 integration tests; seven terminal integration tests were
  ignored by default. A subsequent focused rerun of
  `draft_previews_preserve_grapheme_positions_across_newlines` also passed
  after adding an explicit selection-column assertion to the test.
- `cargo fmt -p aviary -- --check` and the local instruction, recipient,
  reply, search/lookup, selection, signal, long-recipient and general terminal
  regression scripts passed.

These results cover this local Unicode case and the listed regressions, not
the full P-16.9 editor, platform or representative-operator acceptance matrix.
P-16.9 remains OPEN; local process and PTY behavior is not remote or OS-crash
evidence.
