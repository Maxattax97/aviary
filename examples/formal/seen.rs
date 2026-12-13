//! Run directly with Kani so the solver only needs the Rust transition.
#[path = "../seen_model/rule.rs"]
mod rule;

#[kani::proof]
fn guarded_update() {
    let current: i64 = kani::any();
    let seen: i64 = kani::any();
    let incoming: i64 = kani::any();
    // SQLite CHECK constraints, with zero standing for a NULL marker.
    kani::assume(current > 0 && seen >= 0 && seen <= current);

    match rule::mark(current, seen, incoming) {
        None => assert!(
            incoming <= 0 || incoming > current,
            "reject only invalid revisions"
        ),
        Some(next) => {
            assert!(
                incoming > 0 && incoming <= current,
                "accept only valid revisions"
            );
            assert!(
                next >= seen,
                "a late acknowledgment cannot move seen backward"
            );
            assert!(next >= incoming, "remember the incoming acknowledgment");
            assert!(next == seen || next == incoming, "never invent a revision");
        }
    }
}

#[kani::proof]
fn retry_and_reordering() {
    let current: i64 = kani::any();
    let seen: i64 = kani::any();
    let a: i64 = kani::any();
    let b: i64 = kani::any();
    kani::assume(current > 0 && seen >= 0 && seen <= current);
    kani::assume(a > 0 && a <= current && b > 0 && b <= current);
    let apply = |s, r| rule::mark(current, s, r).expect("valid acknowledgment");
    let first = apply(seen, a);
    assert_eq!(apply(first, a), first, "duplicate delivery has no effect");
    assert_eq!(
        apply(first, b),
        apply(apply(seen, b), a),
        "order is irrelevant"
    );
}

// Deliberate fault for the demo. Run separately from the passing proofs.
#[kani::proof]
fn broken_last_write_wins() {
    let previous: i64 = kani::any();
    let incoming: i64 = kani::any();
    // Keep the printed counterexample small. Only the broken demo has this bound.
    let limit = i64::from(rule::LIMIT);
    kani::assume(previous > 0 && previous <= limit && incoming > 0 && incoming <= limit);
    let next = incoming;
    assert!(
        next >= previous,
        "a late acknowledgment cannot move seen backward"
    );
}
