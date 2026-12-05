# P-11 and P-12 local workflow checks

On 2026-12-05, an isolated checkout of commit
`6cc4bdfdacdce087e767e51dd66bfcdf716be77a` was built with
`cargo build --locked --bins`. On Linux 7.3.4-202.nobara.fc44.x86_64,
Python 3.14.8 and local loopback, these passed:

```text
python3 tests/message_state.py
python3 tests/handle_message.py
python3 tests/followup_terminal.py
python3 tests/multi_claim.py
python3 tests/single_claim_completion_race.py
python3 tests/shared_work_terminal.py
cargo test --locked shared_work_claim_recovery_and_group_coexistence
```

The message tests exercise independent recipient state and restart, handling
with and without linked replies, an unread acknowledgment and identical retry,
and decision and notice follow-ups with retained source links and no fallback
when a route is unavailable. The shared-work tests exercise single and multiple
claim races, policy snapshots, targeted recovery and generation fencing,
submission and claim retries after unread replies, multiple-claim completion
and recovery races, and single-claim completion/recovery orderings and races.
The final Cargo command passed one matching integration test for single-claim
restart and resolution; its unit-test binary had no matching test. The
single-claim race fixture exercises both ordered cases and six concurrent
attempts; it does not assert that both outcomes occur during those six races.

These are bounded local process, PTY and failure-injection checks. They do not
establish all interleavings, cancellation of external work, representative agent
or operator acceptance, remote behavior, or an OS crash. P-11.1–P-11.3 and
P-12.1–P-12.4 remain open pending complete criterion and broader acceptance
review.
