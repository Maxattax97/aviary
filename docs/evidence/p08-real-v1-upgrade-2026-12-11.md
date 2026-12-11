# Real schema-1 project upgrade, 2026-12-11

On Linux 7.3.4 Nobara x86_64 with local loopback, an actual pre-project
service was built from Git revision `4c5aa35b71a236d76b9e6ab3db2f06412e6e9153`
(the parent of the project migration), using `git archive`, followed by
`CCACHE_DISABLE=1 cargo build --locked --offline --bins` in the archive and a
separate target directory. The current service was built from
`1b21a0781edee6f4e8b6d197cb5191ec35364c16`.

`AVIARY_V1_BINARY=/path/to/old/aviary python3 tests/project_v1_upgrade.py`
passed. The old service created an actual schema-1 store with an answered
and a deferred decision, priority override and deferral event, a channel,
direct request and reply, and a completion notice. After graceful shutdown,
the current service opened and migrated the same database. The test compared
all old tables' original columns and rows, then retried the original decision,
message, reply and notice identities and retrieved the preserved answer,
response and deferral event through the current CLI. The message response
has additional fields in the newer protocol, so retry identity is compared by
ID rather than requiring identical response envelopes.

This is a local real-version upgrade of a disposable fixture, not an operator
upgrade, remote test or OS-crash test. It exercises populated examples, not
all possible legacy data or migration failures. P-08 remains open pending
V1-24, V1-20 and P-01.
