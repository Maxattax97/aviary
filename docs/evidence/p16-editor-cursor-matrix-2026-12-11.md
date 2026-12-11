# Editor cursor matrix, 2026-12-11

On Linux 7.3.4 x86_64 with Python 3.14.8, tmux 3.8 and local loopback,
ran the following against the isolated product source of
`aa559eda951959bd7dfb1cc9f553e7d3b7701c28` with updated test blobs
`2da256986056265689a7e473b39b6d537886bfb4` (`editor_cursor_matrix.py`)
and `79e631d0aed83027242cbbd2096da8cddeda212d` (`terminal_signals.py`):

- `python3 tests/editor_cursor_matrix.py` passed at 80×24 and 40×12. In the
  instruction, recipient, custom-answer, search, history-lookup, reply
  identity and reply-body editors, it moved the cursor onto an inserted
  character, checked tmux's visible cursor position and found no redundant
  `^` on screen. The unsent decision and reply remained unsubmitted.
- `python3 tests/terminal_signals.py` passed normal exit, SIGINT and SIGTERM
  restoration checks, including terminal settings, paste-mode disable and
  reset cursor-shape sequence. It also checked that drafts were not submitted;
  the signal cases observe the request for a steady-block cursor sequence.

These checks observe terminal sequences and tmux's cursor position, not the
appearance of a physical terminal or an independent operator's judgment.
They do not individually demonstrate live wrapped input; see the separate
[wrapped renderer record](p16-wrapped-renderer-2026-12-11.md). Exact editing
and delivery in normal workflows are covered by the earlier local editor
regressions, not inferred from the matrix alone. Full T-153 scope,
representative operator and supported-terminal acceptance remain open.
