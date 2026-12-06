# Terminal editor cursor: local evidence (2026-12-05)

On Linux with loopback, the product and test sources in this commit passed
`cargo test --locked -- --test-threads=1` (76 unit and 39 integration tests),
`cargo fmt --package aviary -- --check`, and the terminal, skill, Unicode
instruction and correction workflows (`python3 tests/terminal_pty.py`,
`tests/skill_smoke.py`, `tests/instruction_unicode_terminal.py`, and
`tests/correction_terminal.py`).

The Unicode test uses an isolated tmux server to inspect the block cursor and
absence of the redundant caret in the normal composer, cursor movement onto a
wide grapheme, the custom-answer insertion point and hiding the cursor after
leaving that editor. It also submits an edited Unicode instruction and checks
its exact text. This does not cover all reply, recipient, search and history
editors, movement across wrapped lines, every restoration path, physical
terminals or representative operator acceptance. P-16.9 remains OPEN.
