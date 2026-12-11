# P-13.1 status acceptance, 2026-12-11

At revision `64e9c894b11b0f83dc9100fd5f3e2f6c0a28507d`, on Linux
7.3.4 Nobara x86_64, rustc 1.90.0 and Python 3.14.8, with local IPv4
loopback and a pseudo-terminal:

- `CCACHE_DISABLE=1 cargo build --locked --offline --bins` passed.
- `python3 tests/agent_status.py` passed. Through the `aviary call` portable
  CLI and terminal it reports distinct statuses for two agents, displays both
  and their report time, updates one and observes its later report time, and
  displays a known agent with no report as unknown. It also exercises retry,
  process restart, migration, paging and the documented known-label sources,
  including retained project, shared and independent work owners.
- `CCACHE_DISABLE=1 cargo test --locked --offline --bin aviary agent_status_ -- --test-threads=1`
  passed both focused storage tests: report ordering with a backward clock and
  known-label sources, deduplication and retention on database reopen.

These results cover the observable SYS-097/T-106 service and terminal
criterion on this environment. They do not constitute a cross-machine test,
OS-crash test, physical-terminal test or representative agent/operator review.
Those wider validations remain separate from this ticket's stated criterion.
