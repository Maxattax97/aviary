# Notice authors in agent status, 2026-12-11

On Linux 7.3.4 Nobara x86_64, rustc 1.90.0 and Python 3.14.8 with local
loopback and a PTY, the `tests/agent_status.py` addition failed against
`2631cf60cbf13408a86f7666bee39297a77e3128`: an agent known only as the author
of a completion notice was absent from the status page. After the change it
passed, showing that author as unknown in the service result and terminal,
then retaining it after notice dismissal and service-process restart. Existing
checks also exercised distinct reports and timestamps, update, retry, migration,
known sources, paging and terminal display.

`CCACHE_DISABLE=1 cargo test --locked --offline -- --test-threads=1` passed
124 binary and 45 integration tests. Seven terminal tests were ignored by
default. `cargo fmt -p aviary -- --check` and `git diff --check` passed.
The tested source and test Git blobs were respectively
`90a4cb97f99583f5f7d0fc7f6cf838ae46a7d985` and
`142f0d7d55b4eb22a0a32b8df3d1bcc9ce619c73` atop the revision above.
The local check is not representative operator, remote, physical-terminal or
OS-crash evidence. A known label does not imply current presence or health.
