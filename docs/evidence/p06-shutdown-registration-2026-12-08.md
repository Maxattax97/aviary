# P-06 shutdown and peer registration experiment

At 09:43–09:44 UTC on 2026-12-08, examined the unintegrated
[retired-send candidate](p06-retired-send-outcome-2026-12-08.md). A controlled
in-memory test called its backend `shutdown`, then registered a peer. The peer
was present afterward, demonstrating that a late registration can repopulate
the stopped backend in that candidate. This is not evidence that a live Aviary
shutdown encountered the ordering.

The [relative experiment patch](p06-shutdown-registration-experiment.patch)
changes the candidate's lifecycle mutex to contain a shutdown flag. `shutdown`
holds it while marking stopped and clearing peer/writer/scheduler state;
`peer_connected` checks the flag under the same lock before publication. The
late-registration test failed before this change and passed afterward. A
second sequential test registered a peer first, shut down twice, and checked
that the peer, writer handle and scheduler entry were absent. Both tests passed
in the isolated standalone vendored crate:

```text
CCACHE_DISABLE=1 CARGO_TARGET_DIR=/tmp/aviary-vendored-test/target cargo test --locked --offline --manifest-path /tmp/aviary-success-fence/zeromq/Cargo.toml --no-default-features --features tokio-runtime,tcp-transport --lib shutdown_registration_probe -- --test-threads=1
```

Overlaid this backend on `/tmp/aviary-retire-service`; its 104 binary unit
tests passed offline, including synthetic service-loop tests. The shutdown
unit tests check the two sequential orderings, not a coordinated multithreaded
race, blocked peer send, full socket teardown or signal delivery. The mutex's
interaction with all backend locks and shutdown callers still needs a
lock-order audit, as do concurrent shutdown, writer-failure and cancellation.
Other abort-related risks, queued/partial-write outcomes, public error typing,
boundedness, actual transport and compatibility also remain open. This patch
is an experiment relative to another experiment, not an accepted product fix.
P-06 and T-070/T-071 remain OPEN.
