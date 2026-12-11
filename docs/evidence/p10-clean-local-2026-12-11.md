# P-10 clean local verification, 2026-12-11

On Linux 7.3.4 x86_64 with Python 3.14.8 and rustc 1.90.0, created an
isolated `git archive` of `87625dcb7f15213b0848d9fdf9c73045ec74a883` and
copied in `tests/default_instruction_terminal.py`. That file was subsequently
committed unchanged in `01a588974867448806437818545a9ae7015e6d73`, whose only
change from the archived revision is this test. `cmp` confirmed the tested file
matches the committed file. Thus the tested tracked source, test and dependency
contents correspond to `01a588974867448806437818545a9ae7015e6d73`.

The initial offline build failed because ccache could not write under the
read-only home cache. `CCACHE_DISABLE=1 cargo build --locked --offline` passed.
With local loopback and pseudo-terminal access, the following then passed:

- `python3 tests/default_instruction_terminal.py`: two new default instructions
  have distinct nonempty identities, target `all`, reach both members with
  exact text and do not arrive before confirmation. Identical replay returns
  the original ID; conflicting identity reuse is rejected. Absent `all`, an
  operator-only channel and a channel without the operator reject the send
  while retaining the draft and without delivering to participant `a`.
- `python3 tests/terminal_lost_ack.py`: a committed send with a dropped receipt
  remains unconfirmed; the terminal's explicit retry sends the same payload
  and identity and leaves one retained instruction.
- `python3 tests/wait_inbox.py`, `python3 tests/wait_inbox_boundary.py`, and
  `python3 tests/agent_inbox_restart.py`: local direct and group wait, ordered
  replay, idle reads, read/subscription boundary and client/service restart.
- `python3 tests/named_recipient_terminal.py`: default and named audiences,
  invalid target rejection and a directed terminal message to a resumed waiter.
- `python3 tests/skill_restart.py`: fresh-session recovery using the portable
  example, including inbox, decision event, answer and reply.

These procedures provide scoped local evidence for P-10 but do not establish
the entire acceptance scope. In particular, review the full SYS-057 requirement
and concurrent changes, representative agent and operator acceptance, trusted
two-machine operation and broader failure cases. Process restart is not an
OS-crash test. P-06 remains a prerequisite and open. Dirty affected paths in the
working checkout also prevent registering these passes as current evidence until
the candidate work is reviewed, committed and rerun or its effects assessed.
P-10.1 through P-10.4 remain OPEN.
