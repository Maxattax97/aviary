# P-10 and P-13 local recheck after project transaction change

On 2026-12-05, an isolated checkout of commit
`d7f9e4a9b5819f5a1eb533825cd7167c2d49763f` was built using
`cargo build --locked --bins`. On Linux 7.3.4-202.nobara.fc44.x86_64,
Python 3.14.8, local loopback and PTYs, these passed:

```text
python3 tests/wait_inbox.py
python3 tests/wait_inbox_boundary.py
python3 tests/agent_inbox_restart.py
python3 tests/named_recipient_terminal.py
python3 tests/skill_restart.py
python3 tests/agent_status.py
python3 tests/project_work.py
python3 tests/project_freshness.py
python3 tests/shared_work_overview.py
python3 tests/independent_work_overview.py
cargo test --locked freshness_boundary_and_unknown_clock_are_explicit
```

The final command passed one matching unit test with supplied timestamps; the
integration-test binary had no matching test. The other commands used local
service processes and, where applicable, pseudo-terminals. Their scenarios and
limits are described in the earlier [wait](p10-wait-c5bd470.md),
[resume](p10-resume-c5bd470.md), [agent restart](p10-agent-restart-a276c62.md),
[composer and recovery](p10-compose-recovery-5aebff1.md), and
[status and work](p13-work-status-ba32f03.md) records. The agent restart test
uses a purpose-built process and is not representative-agent acceptance. These
rechecks do not establish remote operation, host-crash durability, clock
synchronization, other platforms, or representative operator acceptance.
