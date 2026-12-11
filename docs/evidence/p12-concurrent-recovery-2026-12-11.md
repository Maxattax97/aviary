# P-12.3 concurrent recovery storage check

On 2026-12-11, a clean `git archive` of parent revision
`7b7f29e9e0d5a97c94db8d2cdb9a7a3a7fc67be7`, plus the accompanying test,
passed `CCACHE_DISABLE=1 CARGO_TARGET_DIR=/home/max/src/aviary/target cargo test
--locked --offline --bin aviary
concurrent_recovery_and_replacement_preserve_other_claims -- --test-threads=1`
on Linux. Sixteen multiple-policy items each started with two claimants. For
one claimant, the test concurrently polled recovery and a third participant's
replacement claim, checked both results and identical retries, stale claimant
fencing, the unaffected active claim and work-page discoverability. It then
reopened the database and compared the retained work records.

This does not force every database interleaving or establish service-level
concurrency, network failure, remote operation, operator acceptance or
OS-crash recovery. P-12.3 remains OPEN pending its full criteria and live
verification.
