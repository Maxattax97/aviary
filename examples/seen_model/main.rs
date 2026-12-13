//! Explicit-state model checker for one Aviary record. Run with
//! cargo run --locked --example seen_model
mod rule;
use rule::{mark, LIMIT};
use std::collections::{HashSet, VecDeque};

type Rule = fn(u8, u8, u8) -> Option<u8>;

#[derive(Clone, Copy, Debug, Hash, Eq, PartialEq)]
struct State {
    current: u8,
    seen: u8,
    // Bit r means revision r was displayed. A client may retry forever.
    displayed: u16,
    // Specification only. Keep the history that the database compresses.
    acknowledged: u16,
}

#[derive(Clone, Copy, Debug)]
enum Event {
    Display(u8),
    Edit,
    Ack(u8),
}

impl State {
    fn events(self) -> impl Iterator<Item = Event> {
        std::iter::once(Event::Display(self.current))
            .chain((self.current < LIMIT).then_some(Event::Edit))
            .chain(
                (1..=self.current)
                    .filter_map(move |r| (self.displayed & (1 << r) != 0).then_some(Event::Ack(r))),
            )
    }

    fn step(mut self, event: Event, update: Rule) -> Self {
        match event {
            Event::Display(r) => self.displayed |= 1 << r,
            Event::Edit => self.current += 1,
            Event::Ack(r) => {
                self.acknowledged |= 1 << r;
                self.seen = update(self.current, self.seen, r)
                    .expect("a displayed revision must be accepted");
            }
        }
        self
    }

    // Independent specification: search the history from newest to oldest.
    fn expected(self) -> u8 {
        (1..=self.current)
            .rev()
            .find(|r| self.acknowledged & (1 << r) != 0)
            .unwrap_or(0)
    }
}

type Trace = Vec<(Event, State)>;

fn check(update: Rule) -> Result<(usize, usize), Trace> {
    let start = State {
        current: 1,
        seen: 0,
        displayed: 0,
        acknowledged: 0,
    };
    let mut visited = HashSet::from([start]);
    let mut queue = VecDeque::from([(start, Trace::new())]);
    let mut transitions = 0;
    while let Some((state, path)) = queue.pop_front() {
        for event in state.events() {
            transitions += 1;
            let next = state.step(event, update);
            if visited.insert(next) {
                let mut trace = path.clone();
                trace.push((event, next));
                if next.seen != next.expected() {
                    return Err(trace);
                }
                queue.push_back((next, trace));
            }
        }
    }
    Ok((visited.len(), transitions))
}

fn main() {
    println!("One record, revisions 1..={LIMIT}, arbitrary retries and delivery order");
    for (name, rule) in [
        (
            "Mark the current revision",
            (|current, _, _| Some(current)) as Rule,
        ),
        ("Last delivery wins", |_, _, incoming| Some(incoming)),
        ("Aviary model: keep the highest acknowledged revision", mark),
    ] {
        println!("\n{name}");
        match check(rule) {
            Ok((states, edges)) => println!("PASS  {states} reachable states, {edges} transitions"),
            Err(trace) => {
                println!("FAIL  shortest counterexample (0 means unseen)");
                for (event, s) in trace {
                    let action = format!("{event:?}");
                    println!(
                        "  {action:12} current={}  seen={}  expected={}",
                        s.current,
                        s.seen,
                        s.expected()
                    );
                }
            }
        }
    }
}

#[test]
fn detects_both_bugs_and_exhausts_the_correct_model() {
    assert_eq!(
        check(|current, _, _| Some(current))
            .expect_err("false seen")
            .len(),
        3
    );
    assert_eq!(check(|_, _, r| Some(r)).expect_err("regression").len(), 5);
    // Each revision is undisplayed, displayed, or acknowledged.
    let states: usize = (1..=LIMIT).map(|r| 3usize.pow(u32::from(r))).sum();
    assert_eq!(check(mark).expect("invariant holds").0, states);
}
