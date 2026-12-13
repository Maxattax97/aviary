# Can a slow tab hide an unread edit?

Open a decision in one tab. Before its “seen” acknowledgment reaches Aviary,
someone edits the decision. **Which revision should Aviary mark as seen?**

Run this from the repository root. The first two failures are intentional.

```sh
cargo run --locked --example seen_model
```

1. **Mark the current revision.** Read the first trace aloud. The tab displayed
   revision 1, the record changed, then the acknowledgment arrived. Marking
   revision 2 hides an edit nobody saw.
2. **Store the revision the tab sent.** Ask whether that fixes it. In the
   second trace, another tab has already acknowledged revision 2. A late
   acknowledgment for revision 1 makes the decision look changed again.
3. **Keep the highest acknowledged revision.** Open [rule.rs](rule.rs).
   The guard rejects zero and future revisions. The maximum handles both
   races, including duplicate deliveries.

## What makes this model checking?

In [main.rs](main.rs), the specification keeps a set of acknowledged revisions.
The implementation keeps one number. The invariant after every event is

```text
seen = max({0} ∪ acknowledged)
```

Zero means no acknowledgment. Displaying a revision permits its acknowledgment
at any later time, any number of times. An edit creates a new revision.
The checker chooses every legal next event, including events that return to
the same state. Breadth-first search gives a shortest failing trace.

With four revisions there are 3 + 9 + 27 + 81 = 120 correct states. Each
revision is undisplayed, displayed only, or acknowledged. Once two histories
reach the same state they have identical possible futures. Exploring each
state once covers arbitrarily long retry sequences within this bound.
Try replacing `seen.max(incoming)` with `incoming` in the example and rerun.
Restore the expression before running the checks below.

The same rule has a short hand proof for arbitrary positive revision numbers.
Initially the set is empty and the marker is zero. Display and edit leave
both unchanged. Adding revision r to the set changes its maximum to the
larger of the old maximum and r, exactly the update in Rust. Rejection
leaves both unchanged. This argument assumes atomic events.

## Does the model match Aviary?

```sh
cargo test --locked --example seen_model
cargo test --locked --bin aviary seen_model_matches_sqlite
```

The second test calls [Storage::mark_operator_seen](../../src/storage/seen.rs)
on a disposable SQLite decision for every current revision 1 through 4,
every legal prior marker, and incoming values from 0 through current + 1.
It compares acceptance, returned data and stored revisions with the model.

The model assumes clients acknowledge displayed revisions honestly. Aviary
cannot tell what a person actually read. The checks do not establish database
isolation, trigger coverage, crash recovery, or correctness of the UI.
