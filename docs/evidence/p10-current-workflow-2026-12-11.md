# P-10 local workflow and acceptance audit, 2026-12-11

On Linux 7.3.4 Nobara x86_64, rustc 1.90.0 and Python 3.14.8, with local
IPv4 loopback and PTYs, revision `e27f8e033352b9cca33281f347e83ac8e3546871`
passed `CCACHE_DISABLE=1 cargo build --locked --offline --bins` followed by
`tests/default_instruction_terminal.py`, `tests/terminal_lost_ack.py`,
`tests/wait_inbox.py`, `tests/wait_inbox_boundary.py`,
`tests/agent_inbox_restart.py`, `tests/named_recipient_terminal.py` and
`tests/skill_restart.py` with Python 3. The accompanying test change then
passed `python3 tests/skill_restart.py` again: a fresh shell repeats the
actual documented single-pass recovery example with each processed inbox ID,
retrieves both retained messages and observes the empty result, in addition to
the retained decision event, answer and response. It does not use the test
service helper for the inbox drain.

Acceptance audit:

- P-10.1 / SYS-087, T-096: the live waiter sees direct and group arrivals,
  excludes unrelated traffic and the idle test counts list reads. SYS-014 is
  also exercised for individual and group routing. P-06, including its full
  SYS-070 notification scope, remains an open prerequisite.
- P-10.2 / SYS-088, T-097: local ordered replay, initial read/subscription
  boundary, client progress, disconnection and service-process restart passed.
  P-10.1 remains open.
- P-10.3 / SYS-086, T-095: fresh default and named messages reach their
  intended audiences and an invalid name does not fall back. SYS-045 is
  exercised by generated identities and the lost-receipt retry. The scoped
  composer check does not alone establish all of SYS-057's decision and queue
  actions; V1-09 remains open.
- P-10.4 / SYS-089, T-098: the portable example recovered retained work from
  a fresh shell after a service-process restart, including repeated inbox
  draining. P-10.2, P-10.3 and V1-14 remain open prerequisites.

These are automated local results. They are not actual remote-machine,
OS-crash or representative agent/operator evidence. All four tickets remain
OPEN; the checks do not resolve their open prerequisites or the full shared
acceptance criteria.
