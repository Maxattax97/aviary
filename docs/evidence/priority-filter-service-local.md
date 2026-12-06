# Priority-filter service prototype

On 2026-12-06, on a checkout based on
`2e2122c77c22a19bf3da8be0652a8bed604c97e6`, two new integration tests exercised
the read-only filtered grouped queue. They cover a mixed-priority duplicate
group, project-inherited and explicitly overridden priority, full-group counts,
invalid threshold rejection, unchanged ordinary queue reads, and a result set
spanning pages. The ordinary queue remains a separate operation; the new
operation uses a distinct name so an older service cannot silently interpret it
as an unfiltered request. See [the design](../priority-filter-design.md) for
its semantics and remaining work.

`cargo test --locked -- --test-threads=1` passed 93 unit and 44 integration
tests; three opt-in tmux paging tests were ignored. `cargo build --locked
--bins` passed. `python3 tests/terminal_pty.py` and `python3 tests/skill_smoke.py`
failed before service startup because Python socket creation returned EPERM.
This is a local service prototype, not an implemented terminal filter or a
T-124 demonstration. Old-service interoperability, concurrent mutations, remote
behavior and representative operator acceptance remain open. L-05.2 remains
OPEN.
