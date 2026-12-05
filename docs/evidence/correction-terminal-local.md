# Linked correction terminal: local evidence (2026-12-05)

On Linux with loopback, the product and test sources in this commit passed
`cargo test --locked -- --test-threads=1` (68 unit and 38 integration tests),
`cargo fmt --package aviary -- --check`, `python3 tests/terminal_pty.py`,
`python3 tests/skill_smoke.py`, `python3 tests/correction_terminal.py`,
`python3 tests/correction_terminal_lost_ack.py`, and
`python3 tests/terminal_reconnect.py`. The correction tests exercise
an unanswered decision's rejection, the original and recipient, retained answer,
receipt display, process restart, an unread reply and an identical retry.

An initial isolated split omitted the error footer and failed the unanswered
case. The footer and correction-history reconnect handling were restored before
the passing run. The first reconnect run used an older fixture whose eight
identical blocker requests were grouped into one, so it failed to move the draft
off the page. Making their questions distinct produced the intended fixture and
the reconnect check passed. These local PTY and process checks do not establish remote or
OS-crash behavior, recipient comprehension, reversal of prior action, or
representative operator acceptance. L-03 remains open under the ticket completion
workflow.
