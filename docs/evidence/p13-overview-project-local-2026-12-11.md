# In-flight overview and project lifecycle, 2026-12-11

On Linux 7.3.4 x86_64 with Python 3.14.8 and local loopback/PTY access,
ran the following against an isolated archive whose source, tests, skill and
dependencies match `68c40db7041542e1ff56839da55272b289488f7c`. Commits
through `45e3c61e071541867fbfd60d04115111004311bc` changed only evidence
registration and do not alter those paths. The project lifecycle test added
to that archive has Git blob ID `933584cd76875d69f6dd6574444e006c2b053817`.

- `python3 tests/project_work.py`: project state, owners, latest update,
  pending decision, completed-project omission, retry and restart.
- `python3 tests/project_freshness.py`: blocked/fresh and unknown project
  states, elapsed-time transition to stale, and a fresh meaningful update.
- `python3 tests/shared_work_overview.py`: shared work owners, state, update,
  pending decision, unknown fields, stale transition and fresh update.
- `python3 tests/independent_work_overview.py`: independent work state and
  owners, unknown state, pending decision, stale transition, resumed update,
  and screen reconciliation after completed work is removed.
- `python3 tests/project_lifecycle.py`: CLI project create/update and priority
  endpoints, associated-decision count and queue link, persistence after
  service process restart, removal of the link, and unchanged activity across
  association and disassociation.

All five passed. These terminal tests use elapsed real time, not an injected
clock. The `freshness_boundary_and_unknown_clock_are_explicit` unit test in
the earlier [full-suite result](p13-p10-regression-2026-12-11.md) separately
checks the exact threshold and unknown/future timestamps. Process restart is
not OS-crash evidence. The procedures are local and do not establish
representative operator acceptance, remote behavior or the supported-platform
matrix. P-13.2 and P-13.3 remain OPEN; their cited project prerequisites,
complete criteria and dependencies still require audit.
