# Known work owners in agent status, 2026-12-11

An isolated archive of `0d4fec80f97fd73aeb1526afe1a0f8cf2fb16263` was
updated with the known-owner portion of the existing storage changes and the
expanded `tests/agent_status.py` and `docs/cli.md`. The tested storage and test
Git blob IDs are `adae6a3d7e005f419a80c818de138b4effd700cb` and
`b6d60486364bc89f6ac85706c1d56a54efa23fc2`; these identify the contents
included with this record. The isolated source did not include the unrelated
dirty terminal or overview changes.

On Linux 7.3.4 x86_64, rustc 1.90.0 and Python 3.14.8, with local loopback
and a PTY, these passed:

- `CCACHE_DISABLE=1 cargo test --locked --offline --bin aviary -- --test-threads=1`:
  107 tests, including historical-owner retention, deduplication, pagination,
  and storage reopen.
- `CCACHE_DISABLE=1 cargo build --locked --offline` and
  `python3 tests/agent_status.py`: status updates and times, unknown status,
  retry, migration, and service/terminal display of channel members, decision
  requesters, reporters and project, shared and independent work owners.

The status list is derived from retained reports, including earlier owners;
it does not assert that a label is a currently connected or healthy agent.
These local results do not establish representative agent or operator review,
cross-machine operation, supported-platform coverage or OS-crash recovery.
P-13.1 remains OPEN pending its complete criterion and dependency audit and
the applicable broader acceptance.
