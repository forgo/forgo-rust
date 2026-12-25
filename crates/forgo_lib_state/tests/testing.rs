//! The testing kit: traces, replay against a changed machine, random walks
//! that find a broken invariant, and coverage.

use forgo_lib_rand::{Rng, Xoshiro256};
use forgo_lib_state::testing::{record, replay, walk};
use forgo_lib_state::{Graph, Machine, Outcome, Step};

/// A bounded counter; `buggy` lets it pass its top.
struct Counter {
    top: u32,
    buggy: bool,
}

impl Machine for Counter {
    type State = u32;
    type Event = i32;
    type Effect = u32;

    fn on(&self, n: &u32, d: &i32) -> Step<u32, u32> {
        let Some(m) = n.checked_add_signed(*d) else {
            return Step::unhandled();
        };
        if m > self.top && !self.buggy {
            return Step::unhandled();
        }
        Step::go(m).emit(m)
    }
}

#[test]
fn traces_record_and_replay() {
    let good = Counter {
        top: 3,
        buggy: false,
    };
    let t = record(&good, 0, [1, 1, -1, -1, -1, 1, 1, 1, 1]);
    let outcomes: Vec<Outcome> = t.steps.iter().map(|r| r.outcome).collect();
    assert_eq!(outcomes[4], Outcome::Unhandled);
    assert_eq!(t.steps.last().unwrap().outcome, Outcome::Unhandled);
    assert_eq!(t.steps[1].effects, [2]);
    assert_eq!(replay(&good, &t), Ok(()));
    // The machine changed: replay says where.
    let changed = Counter {
        top: 2,
        buggy: false,
    };
    let d = replay(&changed, &t).unwrap_err();
    assert_eq!(d.step, 7);
    assert_eq!(d.expected.state, 3);
    assert_eq!(d.got.state, 2);
}

#[test]
fn walks_find_broken_invariants() {
    let check = |r: &forgo_lib_state::testing::Record<u32, i32, u32>| {
        if r.state <= 3 {
            Ok(())
        } else {
            Err(format!("{} is past 3", r.state))
        }
    };
    let mut rng = Xoshiro256::seed(9);
    let ok = walk(
        &Counter {
            top: 3,
            buggy: false,
        },
        0,
        &[1, -1],
        1000,
        |n| rng.index(n),
        check,
    )
    .unwrap();
    assert_eq!(ok.steps.len(), 1000);
    let bad = walk(
        &Counter {
            top: 3,
            buggy: true,
        },
        0,
        &[1, -1],
        1000,
        |n| rng.index(n),
        check,
    )
    .unwrap_err();
    assert_eq!(bad.message, "4 is past 3");
    assert_eq!(bad.trace.steps.last().unwrap().state, 4);
    // The trace reproduces it.
    assert_eq!(
        replay(
            &Counter {
                top: 3,
                buggy: true
            },
            &bad.trace
        ),
        Ok(())
    );
    // No events, no steps.
    assert!(
        walk(
            &Counter {
                top: 3,
                buggy: false
            },
            0,
            &[],
            10,
            |n| rng.index(n),
            check
        )
        .unwrap()
        .steps
        .is_empty()
    );
}

#[test]
fn coverage_counts_the_transitions_taken() {
    let m = Counter {
        top: 3,
        buggy: false,
    };
    let g = Graph::explore(&m, 0, &[1, -1], 100);
    assert_eq!(g.edges().len(), 6);
    let up = record(&m, 0, [1, 1, 1]);
    let c = g.coverage([&up]);
    assert_eq!((c.covered, c.total), (3, 6));
    assert!(c.missing.iter().all(|e| e.event == 1));
    let down = record(&m, 3, [-1, -1, -1]);
    let c = g.coverage([&up, &down]);
    assert_eq!((c.covered, c.total), (6, 6));
    assert!(c.missing.is_empty());
}
