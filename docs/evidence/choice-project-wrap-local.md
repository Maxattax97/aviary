# Choice and project wrapping: local evidence (2026-12-05)

On Linux with loopback, this increment passed `cargo test --locked -- --test-threads=1`
(83 unit and 40 integration tests), `cargo fmt --package aviary -- --check`, and
`python3` checks `tests/terminal_pty.py`, `tests/skill_smoke.py`,
`tests/tmux_smoke.py`, `tests/terminal_option_wrap.py`, and
`tests/choice_project_wrap.py`.

The key-handler tests cover empty, single and multiple project choices, and
choice boundaries with matching previews. The local PTY workflow wraps from the
first active project to the last and back, and from the first decision choice to
the custom choice and back; it confirms that navigation does not submit an
answer. These results cover only these two unpaged lists. P-16.5 remains OPEN:
other navigable lists, paging, broader terminal behavior and representative
operator acceptance require evidence.
