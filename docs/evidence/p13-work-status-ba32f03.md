# P-13 local status and in-flight checks

On 2026-12-05, an isolated checkout of commit
`ba32f03b23199c7bac2eade1ee1d2d04991def91` was built with
`cargo build --locked --bins`. On Linux 7.3.4-202.nobara.fc44.x86_64,
Python 3.14.8, local loopback and PTYs, the following passed:

```text
python3 tests/agent_status.py
Independent status reports, unknown state, retry and restart passed
python3 tests/project_work.py
Project owners, updates, pending decision, retries and restart passed
python3 tests/project_freshness.py
Blocked, unknown, time-driven stale and fresh update passed
python3 tests/shared_work_overview.py
Shared-work reports, freshness, unknown fields and linked decision passed
python3 tests/independent_work_overview.py
Independent work, unknown state, freshness, completion and retry passed
```

`cargo test --locked freshness_boundary_and_unknown_clock_are_explicit` also
passed the one matching unit test, checking the exact threshold, missing and
future timestamps, and an unavailable clock. The status workflow checked two
agents, an unknown status and the changed report's distinct displayed time.
The work workflows exercised project, shared and independent reports, owners,
pending decisions, unknown fields, completion and live transitions to stale
and back to fresh. The live checks use elapsed wall time; only the unit test
supplies controlled timestamps.

These automated local results do not establish clock synchronization, all
platforms, remote operation, OS-crash recovery, or representative agent and
operator acceptance. P-13.1 through P-13.3 remain open pending complete
criterion review and any applicable broader evidence.
