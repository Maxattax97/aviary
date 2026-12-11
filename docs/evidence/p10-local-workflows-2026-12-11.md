# P-10 local workflow checkpoint, 2026-12-11

On Linux 7.3.4 x86_64, Python 3.14.8 and rustc 1.90.0, TCP
loopback bind, connection and data exchange worked. `cargo build --locked`
passed, followed by these commands against the resulting binary:

- `python3 tests/wait_inbox.py` — PASS: addressed direct and group wait,
  cursor replay and service restart.
- `python3 tests/wait_inbox_boundary.py` — PASS: idle read count and the
  read-before-subscription race.
- `python3 tests/agent_inbox_restart.py` — PASS: saved agent cursor,
  offline delivery and replay across restart.
- `python3 tests/named_recipient_terminal.py` — PASS: default group and
  named routing, invalid target rejection, and a terminal instruction delivered
  to a waiter resumed after a prior message. The test also checks that typing
  the directed instruction has not submitted it before confirmation.
- `python3 tests/terminal_lost_ack.py` — PASS: a lost committed receipt stays
  unconfirmed; an explicit identical retry produces one retained instruction.
- `python3 tests/skill_restart.py` — PASS: the portable fresh-session example
  recovers an inbox item, decision event, answer and reply without direct DB access.

These are results from a dirty checkout based on
`9470f02848f693ad0720dce068f5d9db8e05c1ba`, not a clean revision-bound
certification. The tracked worktree diff before adding this record had SHA-256
`af2b91ad16489776e3918eb5b8731040b71e69e19150e7a8409a00d4857053bf`
as produced by `git diff --binary | sha256sum`; untracked files are not
included in that digest. Preserve the pre-existing work and rerun against a
committed candidate before registering current evidence.

The local checks support portions of T-095 through T-098 and the instruction
retry and confirmation obligations, but do not by themselves establish all
of SYS-045 or SYS-057: distinct generated identities for new default messages,
the full default workflow and concurrent action changes need a separate audit.
They do not establish representative operator or agent acceptance, a trusted
two-machine exchange, other supported platforms, or OS-crash recovery. P-10.1
through P-10.4 remain OPEN; the P-06 prerequisite also remains open.
