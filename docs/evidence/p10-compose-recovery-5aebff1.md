# P-10.3 and P-10.4 local checks

On 2026-12-05, commit `5aebff10ededb83e1fd81fb460214fc54a87096f` was
built with `cargo build --locked --bins` in an isolated checkout. On Linux
7.3.4-202.nobara.fc44.x86_64, Python 3.14.8 and local loopback, these passed:

```text
python3 tests/named_recipient_terminal.py
Default group, selected recipient and invalid recipient routing passed
python3 tests/skill_restart.py
Portable fresh-session recovery of inbox, decision event, answer and reply passed
```

The T-095 fixture sends a fresh default group instruction, opts in to a named
recipient and checks both recipients' retained inboxes, and verifies that an
invalid target is rejected without group fallback. It also delivers a directed
instruction to a running participant waiter. The T-098 fixture extracts the
documented recovery shell example by its section heading, starts a fresh shell
after work has been retained and the service process restarted, and checks the
inbox item, deferral event, answer and reply without direct database access.

These are automated local PTY and process checks. The recovery fixture does
not observe an actual agent going offline or persist that agent's cursors; the
terminal fixture does not establish representative operator use. Neither check
establishes a remote deployment, physical-terminal behavior or an OS crash.
Both tickets remain open pending complete criterion and broader acceptance
review.
