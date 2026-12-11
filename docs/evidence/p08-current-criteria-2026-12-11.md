# P-08 current local acceptance, 2026-12-11

On Linux 7.3.4 Nobara x86_64, rustc 1.90.0 and Python 3.14.8, with local
loopback and a PTY, revision `56397d5` passed:

- `python3 tests/project_lifecycle.py`: documented CLI operations create and
  update project fields, preserve them and the decision count across service
  restart, and associate and disassociate a decision independently of its
  activity reference.
- `python3 tests/overview_terminal.py`: the independent in-flight project
  view, live overview updates and service-process recovery.
- `CCACHE_DISABLE=1 cargo test --locked --offline --test slice
  project_priority_inheritance_and_decision_override -- --test-threads=1`:
  inheritance, default-priority change, explicit override, clearing it and
  an unassociated decision retaining its own submitted importance.
- `CCACHE_DISABLE=1 cargo test --locked --offline --bin aviary
  opens_existing_prototype_database -- --test-threads=1`: opening a synthetic
  old store preserves decision and notice payloads and allows a decision to
  be answered after migration.

The migration fixture is a synthetic older database, not an observed live
upgrade or OS-crash test. The local terminal result is not representative
operator or remote acceptance. P-08 remains OPEN: its V1-24, V1-20 and P-01
prerequisites are not verified complete.
