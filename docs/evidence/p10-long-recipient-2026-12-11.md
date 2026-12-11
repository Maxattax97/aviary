# Long named-recipient composition, 2026-12-11

On Linux 7.3.4 x86_64, Python 3.14.8, rustc 1.90.0 and tmux 3.8 with local
loopback, `tests/long_recipient_terminal.py` reproduced the clean baseline
failure at `bee4264d0c0a2d091159b9961cefca3a5aca6201`: a long named
recipient filled a 40×12 composer and hid the draft and confirmation controls.

An isolated candidate with `src/client.rs` Git blob
`dd03013ba7bfc0b54125cb80add16e987bddb173` bounded the destination summary
and added paged inspection of the complete escaped recipient. Its test blob
`8a9ad2ba56662fc55ce0b7638b2989970558cbcc` passed the previously failing
tmux workflow: all seven recipient pages, stable page on resize, retained
draft, no send on inspection, explicit send to the exact target and no delivery
to an unrelated participant. Unit checks cover grapheme-safe abbreviation,
escaping, page reconstruction, draft retention, review keys and retry state.

`CCACHE_DISABLE=1 cargo test --locked --offline -- --test-threads=1` passed
110 binary and 45 integration tests; seven terminal integration tests were
ignored by default. `cargo fmt -p aviary -- --check` passed. The local
`named_recipient_terminal.py`, `default_instruction_terminal.py`,
`followup_terminal.py`, `recipient_edit_terminal.py`,
`instruction_unicode_terminal.py`, and `terminal_signals.py` checks passed,
as did `AVIARY_TEST_DIRECT=1 python3 tests/terminal_lost_ack.py`.
The default-group `python3 tests/terminal_lost_ack.py` also passed on the same
candidate, including explicit identical retry after an unreceived receipt.

These are local terminal and process checks. They do not establish
representative operator or agent acceptance, all supported terminals,
cross-machine operation or OS-crash recovery. P-10.3 and related dependencies
remain OPEN pending their complete criteria and broader acceptance.
