# P-06 send-path and replacement-retirement experiment

At 09:37–09:39 UTC on 2026-12-08, extended the isolated
[cached-send experiment](p06-cached-send-success-2026-12-08.md). The new
[relative review patch](p06-send-paths-retirement-experiment.patch) applies to
the same unintegrated `/tmp/aviary-service-session` candidate; it is not a
production patch. A standalone vendored crate runs four controlled orderings:
targeted and round-robin sends, each with the single-peer cache enabled and
with two peers forcing the non-cached path. Each fills the old queue, polls the
send pending, registers a replacement for its identity, and then drains the
old queue. Each observed an unknown outcome with the experimental current-session
check and confirmed the payload nevertheless entered the old queue. The
non-cached round-robin branch already had such a check in the earlier candidate.

A fifth test keeps the old queue full after replacement. The pending cached send
remains pending when manually repolled; dropping the old receiver subsequently
unblocks it with an error and the replacement stays registered. This is one
controlled no-drain schedule: it does not establish how long an actual peer
remains stalled or bound the number of callers. It demonstrates that merely
checking the session after a successful enqueue does not retire a blocked send.
Retirement/cancellation, bounded waiters and the ordering of enqueue against
replacement remain necessary design and verification work.

With the check present, all 16 backend unit tests passed using:

```text
CCACHE_DISABLE=1 CARGO_TARGET_DIR=/tmp/aviary-vendored-test/target cargo test --locked --offline --manifest-path /tmp/aviary-success-fence/zeromq/Cargo.toml --no-default-features --features tokio-runtime,tcp-transport --lib backend:: -- --test-threads=1
```

For a negative control, removing only the new non-cached targeted success check
caused `backend::success_after_replacement_probe::uncached_targeted` to fail:
the send returned `Ok(())` instead of unknown. An initial `--exact` invocation
used an incomplete name and ran zero tests; the correctly qualified invocation
ran one and failed as expected. The candidate was restored before the 16-test
run. As before, the patch includes test-only visibility for `RoundRobin::len`
so this candidate's vendored tests compile separately.

The checks are in-memory and do not prove no payload reaches an old peer, a
live socket workflow, safe cancellation in all races, end-to-end acceptance,
remote operation or OS-crash recovery. They do not establish a complete
linearization contract. P-06 and T-070/T-071 remain OPEN.
