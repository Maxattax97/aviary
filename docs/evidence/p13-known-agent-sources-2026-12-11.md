# P-13.1 known-agent source check

On 2026-12-11, an isolated `git archive` of parent revision
`779dbc22be4e38bd4f8f0e3818f99f88f7994ec4` with the accompanying storage test
passed `CCACHE_DISABLE=1 CARGO_TARGET_DIR=/home/max/src/aviary/target cargo test
--locked --offline --bin aviary
known_agent_status_includes_documented_sources_without_duplicates --
--test-threads=1` on Linux. The test uses storage operations to create a channel,
decision, project work reports and status reports; checks the documented known
label sources, duplicate elimination, null status for unreported labels and
exclusion of the operator channel member; then reopens the database and checks
that the page is retained.

This is storage-level evidence only. It does not exercise the portable CLI,
terminal, remote service, OS-crash recovery or representative agent/operator
acceptance. P-13.1 remains OPEN; the known-agent scope should be reviewed
against the approved requirement, including whether owners appearing only in
shared or independent work should be included.
