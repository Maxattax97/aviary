# Atomic project update local verification

On 2026-12-05, an isolated checkout based on
`0329142d05b346d838055955bfdcacf42e5f7d46` was tested with the project-write
transaction and its rollback test applied. On Linux 7.3.4-202.nobara.fc44
x86_64, with local loopback access:

- `cargo test --locked -- --test-threads=1` passed 65 unit and 36 integration
  tests, including the injected queue-version write failure.
- `cargo build --locked --bins`, `python3 tests/project_work.py`,
  `python3 tests/decision_queue.py`, `python3 tests/terminal_pty.py`, and
  `python3 tests/skill_smoke.py` passed.

The injected failure checks that the project fields and queue version both
remain unchanged; after the trigger is removed, the update succeeds and the
version advances. These are local process and SQLite failure checks. They do
not establish host-crash durability, arbitrary concurrency, remote operation,
or representative operator acceptance.
