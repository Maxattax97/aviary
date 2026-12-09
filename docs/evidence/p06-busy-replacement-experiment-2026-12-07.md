# P-06 busy subscriber replacement experiment

At 10:17–10:19 UTC on 2026-12-07, extended the temporary service/transport
candidate at `/tmp/aviary-service-session`. A controlled in-memory test holds
one subscriber's sender lock, schedules its hint retry, and verifies an
independent subscriber's encoded hint reaches its writer. It then registers a
replacement under the busy subscriber's identity, simulates a delayed old
retry after the new session is recorded, and verifies that the replacement is
neither removed nor sent the old hint; a new-session hint reaches its writer.
Removing the service helper's session comparison made the test fail because
the stale error removed the replacement subscriber. Restoring it passed.

A separate controlled check drops the pending-hint map while the sender is
locked and verifies that its session references are released. This checks local
future ownership, not process shutdown or transport closure. All 101 isolated
Aviary binary unit tests passed:

```text
CCACHE_DISABLE=1 CARGO_TARGET_DIR=/tmp/aviary-20261207-snapshot-target cargo test --locked --offline --manifest-path /tmp/aviary-service-session/Cargo.toml --bin aviary -- --test-threads=1
```

The temporary network source SHA-256 was
`2d72129e5bfdb131f6ec2a411424209bac23bbf1007fef8057c3191a0bd24db3`.
The cumulative [review patch](p06-busy-replacement-experiment.patch) is
relative to dirty vendor files, the unchanged working-tree network file and
HEAD's Cargo manifest. It contains test-only in-memory peer hooks and is **not
an accepted production patch**.

The test invokes the service hint helper directly and uses in-memory writers;
it does not run the listener, normal client protocol, a real disconnect,
process shutdown, remote operation or OS-crash recovery. More concurrency,
notification coalescing, unfair or indefinitely held locks, delayed or lost
monitor events, all receive and send session paths, round-robin churn,
compatibility, total memory and representative acceptance remain unproven.
The preceding combined SQLite test and this multi-peer test are distinct;
this one does not itself perform a durable mutation. P-06 remains OPEN.
