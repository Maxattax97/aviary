# P-06 cached send after session replacement

At 09:34–09:37 UTC on 2026-12-08, investigated the unintegrated candidate in
`/tmp/aviary-service-session` described by
[p06-service-shutdown-experiment](p06-service-shutdown-experiment-2026-12-07.md).
In an isolated copy of its vendored crate, an in-memory test filled the only
peer's send queue, polled a targeted send until pending on the cached-sender
path, registered a new session under the same identity, and drained the old
queue. The waiting send returned `Ok(())`, and its payload was found in the old
queue after replacement. The first run hung after draining only one prefilling
message and was interrupted; draining all prefills and adding a two-second
bounded wait produced the stated result. Passing this diagnostic asserts the
undesired observation; it is not a transport acceptance pass.

[The probe patch](p06-cached-send-success-probe.patch) is relative to the
candidate's `vendor/zeromq/src/backend.rs`, not the checkout backend. It also
makes a test-only helper visible within the crate: the candidate vendored unit
suite otherwise fails to compile because `router.rs` tests call its private
`RoundRobin::len`. The standalone crate used the previously prepared offline
manifest and lock at `/tmp/aviary-vendored-test/zeromq`, with the candidate's
complete `src` copied into a separate `/tmp/aviary-success-fence/zeromq`.

A second [experimental patch](p06-cached-send-fence-experiment.patch), also
relative to the same candidate, adds a session-current check after successful
pending cached and targeted sends and changes the test to expect an unknown
outcome. The same controlled interleaving then returned the unknown outcome,
while still placing the payload in the old queue. The check therefore does not
cancel or reverse the old send and does not establish that an old peer cannot
receive it. A session can also change after the check; the appropriate
linearization and external contract require review. The targeted non-cached
branch was changed but was not independently exercised by the new test.

Commands, run against the isolated standalone crate, with the second patch:

```text
CCACHE_DISABLE=1 CARGO_TARGET_DIR=/tmp/aviary-vendored-test/target cargo test --locked --offline --manifest-path /tmp/aviary-success-fence/zeromq/Cargo.toml --no-default-features --features tokio-runtime,tcp-transport --lib success_after_replacement_probe -- --nocapture
CCACHE_DISABLE=1 CARGO_TARGET_DIR=/tmp/aviary-vendored-test/target cargo test --locked --offline --manifest-path /tmp/aviary-success-fence/zeromq/Cargo.toml --no-default-features --features tokio-runtime,tcp-transport --lib backend:: -- --test-threads=1
```

The first command passed one test and the second passed 12 backend tests. The
probe patch before the check separately passed its one diagnostic test. These
are synthetic in-memory observations, not normal service/CLI, real socket,
remote, OS-crash, compatibility or operator evidence. No production transport
was changed. P-06 and T-070/T-071 remain OPEN; the existing loopback restriction
still blocks the required live reconnect and notification checks.
