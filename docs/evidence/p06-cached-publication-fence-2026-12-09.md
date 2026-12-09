# P-06 cached-send publication window experiment

At 09:34–09:36 UTC on 2026-12-09, tested the unintegrated candidate from the
[concurrent shutdown probe](p06-concurrent-shutdown-2026-12-09.md). Its
`peer_connected` updates the peer map under the lifecycle mutex before
refreshing the single-peer cache. The cached fast-send path did not acquire
that mutex. A controlled in-memory test models this intermediate state by
holding lifecycle, replacing the map entry, and starting a send before cache
refresh. Before the change, the sender completed against the old cached
session while replacement was in progress. The first test compile failed due
to a moved join handle; after fixing the test, this negative control failed at
the intended stale-send assertion.

The [relative experiment patch](p06-cached-publication-fence-experiment.patch)
adds a lifecycle lock around the synchronous cache lookup and `try_send`, not
across the subsequent asynchronous send. With that fence, the test passed:
the send waited until publication and then enqueued on the replacement; the
old queue was empty. The test uses a 100 ms wait as an observation window and
models the publication step directly; it is not a live handshake or exhaustive
scheduler proof. It does not establish the correct outcome for sends already
in flight when replacement begins.

The targeted test and five related tests passed offline (bounded shared queue,
blocked-writer retirement, two sequential shutdown orderings and the 200-run
concurrent shutdown probe), using the same command with the relevant filter:

```text
CCACHE_DISABLE=1 CARGO_TARGET_DIR=/tmp/aviary-vendored-test/target cargo test --locked --offline --manifest-path /tmp/aviary-success-fence/zeromq/Cargo.toml --no-default-features --features tokio-runtime,tcp-transport --lib cached_publication_probe_20261209 -- --test-threads=1
```

The lock-order audit is incomplete. Busy/full send waiters, partial writes,
old receive events, callbacks, cancellation, shutdown, other socket types,
service integration, real sockets, remote and representative acceptance remain
unverified. Earlier known writer-failure test incompatibility was not resolved
or run. This patch is relative to the earlier experimental candidate and is not
an accepted product fix. P-06 and T-070/T-071 remain OPEN.
