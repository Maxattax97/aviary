# What survives a retry?

Run the demo from the repository root with `python3 examples/formal/demo.py`.
It checks both correct models and requires the four planted bugs to fail
for the expected reasons. Full solver output goes to `target/formal-tools/*.log`.
The tools run offline after setup.

## Setup on another Linux checkout

Use Rust with rustup, Python 3 and a JDK. The following installs the Kani
launcher locally, downloads its matching nightly via rustup and checks the
TLC download. Cleaning Cargo's target directory removes the local tools.

```sh
tools="$PWD/target/formal-tools"
cargo install --root "$tools" --locked kani-verifier --version 0.68.0
export KANI_HOME="$tools/kani"
"$tools/bin/kani" setup
curl -fL https://github.com/tlaplus/tlaplus/releases/download/v1.7.4/tla2tools.jar -o "$tools/tla2tools.jar"
echo "936a262061c914694dfd669a543be24573c45d5aa0ff20a8b96b23d01e050e88  $tools/tla2tools.jar" | sha256sum -c -
python3 examples/formal/demo.py
```

## 1. Can a slow tab undo a newer acknowledgment?

Start with [seen.rs](seen.rs). Ask what happens if we simply store the last
arrival. Open `target/formal-tools/broken.log` and look for the concrete
playback values Kani chose. Then show [the shared rule](../seen_model/rule.rs).
The [original checker](../seen_model/README.md) explores histories through
revision four. Kani checks algebraic properties over the full signed 64-bit
domain subject to the stated assumptions.

* `guarded_update` checks which inputs are accepted. A successful result is
  at least as large as both inputs and equals one of them. Together those
  claims uniquely specify the maximum.
* `retry_and_reordering` checks that repeating a valid mark or swapping the
  delivery order leaves the same marker for a fixed current revision.

The standalone harness verifies Rust's model of the SQL rule. To compare it
with the actual SQLite method on a finite set of cases, run
`cargo test --locked --bin aviary seen_model_matches_sqlite`.

## 2. The service committed, then vanished. Is a retry safe?

Open [Submission.tla](Submission.tla). Follow the actions in
`target/formal-tools/forget.log`. Ask the audience to predict the row count
after restart and retry. The first commit survives. In this faulty design
the deduplication key disappears, so the second commit creates another row.

| Configuration | Deliberate change | What TLC checks |
| --- | --- | --- |
| early | Send success before commit | Every success identifies a matching durable row |
| forget | Lose the key at crash and allow another insert | At most one row per identity |
| overwrite | Replace the original on conflict | Preserve the first committed payload |
| none | Normal protocol | All three invariants together |

In [Storage::submit and retry_id](../../src/storage.rs), the identity,
decision and record ID commit together. A matching retry returns the same ID.
A changed payload or kind conflicts. The real requests table also enforces
unique identities. The forget example deliberately omits that second defense.
Run `cargo test --locked --test slice durable_retry_and_single_answer` to
exercise a real local service across restart.

The model covers one identity, two request bodies, serialized transactions
and arbitrary retries. Crashing before commit drops pending work. Crashing
after commit preserves durable state. There is no fairness assumption.
A client may never get a reply. These are safety checks assuming atomic
durable commits. They do not establish eventual delivery, SQLite durability
under power loss, or equivalence between the model and the service.
