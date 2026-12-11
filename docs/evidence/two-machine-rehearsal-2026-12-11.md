# Two-machine procedure rehearsal on one host, 2026-12-11

On Linux 7.3.4 x86_64 and Python 3.14.8 with local loopback and PTY access,
the isolated product source of `2a5c26f7b045d4a7f158a48c66d107aebd2a060a`
was used to rehearse the documented two-machine procedure. The initial
`python3 tests/two_machine_smoke.py` attempt failed twice in its operator
terminal step: the generated question wrapped across bordered detail rows,
while the fixture expected its full text on one line. The screen showed the
intended decision ID and recommended answer; no answer was submitted.

The updated smoke test, Git blob `1cdbcc96c084cf5cce766b237b473169cccfe902`,
checks the exact question via the service and identifies the selected terminal
decision by ID before confirming the recommended answer. It passed all three
local rehearsal variants, including service interruption/restart, requester
waiter restart and a terminal answer. `python3 tests/default_listener.py` also
passed, observing a local listener at `127.0.0.1:7432` and a local request.

Both roles and the service ran on one host. This verifies the rehearsal and
local listener observation only: it does not show remote hosts being unable to
reach the default listener, a non-loopback exchange between two machines,
network partition behavior, or an OS-crash recovery. SL-02 and V1-05 remain
OPEN pending the applicable prerequisite and broader criterion evidence.
