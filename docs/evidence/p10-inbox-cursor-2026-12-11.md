# P-10.2 inbox cursor storage check

On 2026-12-11, a clean `git archive` of parent revision
`b4f0ef1cff63840a1d926abe2d2704092c6ae5b7`, plus the accompanying test,
passed `CCACHE_DISABLE=1 CARGO_TARGET_DIR=/home/max/src/aviary/target cargo test
--locked --offline --bin aviary
inbox_cursor_replays_addressed_arrivals_after_storage_reopen -- --test-threads=1`
on Linux. Through the storage operation handler, the test creates a channel and
sends direct, unrelated, group and direct messages. After closing and reopening
the database it verifies ordered exclusive cursor lookup, deliberate replay
with an unchanged cursor, exclusion of unrelated traffic and a negative-cursor
error.

This checks storage and database reopen, not the CLI waiter, subscription/read
boundary, process or service restart, remote operation, OS-crash durability,
or representative agent acceptance. P-10.2 remains OPEN pending the complete
live workflow and its full evidence audit.
