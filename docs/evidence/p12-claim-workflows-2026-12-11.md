# Shared-work claim workflows, 2026-12-11

On Linux 7.3.4 x86_64 with Python 3.14.8 and local loopback, exercised the
isolated source and dependencies of `5c0f59b05989ccf1841ce81947cd06ab960a5847`
with two updated tests. The tested Git blobs were
`351ba4d71f95a4088efed4e5a723f17c9795366a` for `tests/multi_claim.py` and
`eb483a2bb972bfe729a9b384eb3db0e1e9ecb801` for
`tests/single_claim_completion_race.py`.

- `python3 tests/multi_claim.py` passed competing single and multiple claims,
  duplicate prevention, policy snapshots and process restart. The updated
  test explicitly checks the single-mode winner and generation after restart.
  It also passed targeted recovery, unaffected claims, replacement and stale
  generation rejection; partial/final completion and recovery races; lost
  submission, claim, recovery, release and resolution receipts with retry;
  conflict rejection; and a schema-8 upgrade. New assertions check that
  fresh resolve, release and recovery actions cannot mutate a resolved item.
- `python3 tests/single_claim_completion_race.py` passed ordered completion
  and recovery, six races, replacement after recovery, restart and retained
  results. New assertions check that fresh recovery, release and completion
  actions cannot change a resolved item.

These are local process, loopback and controlled concurrency results. A
process restart is not an OS-crash test, and the procedures do not establish
remote or representative operator acceptance. P-12.1 through P-12.4 remain
OPEN pending full criterion and dependency audit and applicable broader
acceptance.
