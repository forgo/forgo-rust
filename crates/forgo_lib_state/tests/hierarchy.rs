//! Hierarchy: events bubbling to parents, and the order of exits, the
//! step's effect and entries. A hand-checked statechart, then random ones
//! against a reference written from the rules with explicit lists.

use forgo_lib_rand::{Rng, Xoshiro256};
use forgo_lib_state::{Machine, Outcome, Runner, Step, advance, start};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum S {
    A,
    A1,
    A1a,
    A1b,
    A2,
    B,
    B1,
}

#[derive(Debug)]
enum E {
    Next,   // A1a -> A1b, inside A1
    Jump,   // anywhere in A -> B1
    Home,   // handled by A: -> A2
    Again,  // A1a -> A1a, itself
    ToA,    // B -> A, and A's initial children
    Nudge,  // A1a stays, with an effect
    Nobody, // handled nowhere
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Fx {
    In(S),
    Out(S),
    Did(&'static str),
}

struct Chart;

impl Machine for Chart {
    type State = S;
    type Event = E;
    type Effect = Fx;

    fn on(&self, s: &S, e: &E) -> Step<S, Fx> {
        match (s, e) {
            (S::A1a, E::Next) => Step::go(S::A1b).emit(Fx::Did("next")),
            (S::A1a, E::Again) => Step::go(S::A1a).emit(Fx::Did("again")),
            (S::A1a, E::Nudge) => Step::stay().emit(Fx::Did("nudge")),
            (S::A, E::Jump) => Step::go(S::B1).emit(Fx::Did("jump")),
            (S::A, E::Home) => Step::go(S::A2),
            (S::B, E::ToA) => Step::go(S::A),
            _ => Step::unhandled(),
        }
    }

    fn parent(&self, s: &S) -> Option<S> {
        match s {
            S::A | S::B => None,
            S::A1 | S::A2 => Some(S::A),
            S::A1a | S::A1b => Some(S::A1),
            S::B1 => Some(S::B),
        }
    }

    fn initial(&self, s: &S) -> Option<S> {
        match s {
            S::A => Some(S::A1),
            S::A1 => Some(S::A1a),
            S::B => Some(S::B1),
            _ => None,
        }
    }

    fn enter(&self, s: &S) -> Option<Fx> {
        Some(Fx::In(*s))
    }

    fn exit(&self, s: &S) -> Option<Fx> {
        Some(Fx::Out(*s))
    }
}

fn step(from: S, e: E) -> (Outcome, S, Vec<Fx>) {
    let mut s = from;
    let mut fx = Vec::new();
    let outcome = advance(&Chart, &mut s, &e, |f| fx.push(f));
    (outcome, s, fx)
}

#[test]
fn transitions_exit_and_enter_in_statechart_order() {
    use Fx::*;
    // Within A1: only the leaves change.
    assert_eq!(
        step(S::A1a, E::Next),
        (
            Outcome::Moved,
            S::A1b,
            vec![Out(S::A1a), Did("next"), In(S::A1b)]
        )
    );
    // Handled by A, from deep inside it, to another tree.
    assert_eq!(
        step(S::A1a, E::Jump),
        (
            Outcome::Moved,
            S::B1,
            vec![
                Out(S::A1a),
                Out(S::A1),
                Out(S::A),
                Did("jump"),
                In(S::B),
                In(S::B1)
            ]
        )
    );
    // Handled by A, to a child of A: A is left and entered again (an
    // external transition).
    assert_eq!(
        step(S::A1b, E::Home),
        (
            Outcome::Moved,
            S::A2,
            vec![Out(S::A1b), Out(S::A1), Out(S::A), In(S::A), In(S::A2)]
        )
    );
    // To itself: left and entered again.
    assert_eq!(
        step(S::A1a, E::Again),
        (
            Outcome::Moved,
            S::A1a,
            vec![Out(S::A1a), Did("again"), In(S::A1a)]
        )
    );
    // To a parent with initial children: down to the first leaf.
    assert_eq!(
        step(S::B1, E::ToA),
        (
            Outcome::Moved,
            S::A1a,
            vec![Out(S::B1), Out(S::B), In(S::A), In(S::A1), In(S::A1a)]
        )
    );
    // Stays: no exits or entries.
    assert_eq!(
        step(S::A1a, E::Nudge),
        (Outcome::Stayed, S::A1a, vec![Did("nudge")])
    );
    // Handled nowhere: nothing at all.
    assert_eq!(
        step(S::A1b, E::Nobody),
        (Outcome::Unhandled, S::A1b, vec![])
    );
    assert_eq!(step(S::B1, E::Jump), (Outcome::Unhandled, S::B1, vec![]));
}

#[test]
fn starting_enters_from_the_top() {
    let mut fx = Vec::new();
    assert_eq!(start(&Chart, S::A, |f| fx.push(f)), S::A1a);
    assert_eq!(fx, [Fx::In(S::A), Fx::In(S::A1), Fx::In(S::A1a)]);
    let mut fx = Vec::new();
    let r = Runner::start(Chart, S::B1, |f| fx.push(f));
    assert_eq!(fx, [Fx::In(S::B), Fx::In(S::B1)]);
    assert!(r.is_in(&S::B) && r.is_in(&S::B1) && !r.is_in(&S::A));
}

/// A random statechart: states 0..n, each one's parent an earlier state
/// or none, a random initial child for some parents, and for each state
/// and event a random step.
struct Random {
    parent: Vec<Option<usize>>,
    initial: Vec<Option<usize>>,
    table: Vec<Vec<Act>>,
}

#[derive(Clone, Copy)]
enum Act {
    None,
    Stay,
    Go(usize),
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Ev {
    In(usize),
    Out(usize),
    Step(usize, usize),
}

impl Random {
    fn new(rng: &mut Xoshiro256) -> Random {
        let n = 1 + rng.index(12);
        let parent: Vec<Option<usize>> = (0..n)
            .map(|i| {
                if i == 0 || rng.chance(0.3) {
                    None
                } else {
                    Some(rng.index(i))
                }
            })
            .collect();
        let initial = (0..n)
            .map(|i| {
                let kids: Vec<usize> = (0..n).filter(|&k| parent[k] == Some(i)).collect();
                if kids.is_empty() || rng.chance(0.3) {
                    None
                } else {
                    Some(*rng.choose(&kids).unwrap())
                }
            })
            .collect();
        let events = 4;
        let table = (0..n)
            .map(|_| {
                (0..events)
                    .map(|_| match rng.index(5) {
                        0 | 1 => Act::None,
                        2 => Act::Stay,
                        _ => Act::Go(rng.index(n)),
                    })
                    .collect()
            })
            .collect();
        Random {
            parent,
            initial,
            table,
        }
    }
}

impl Machine for Random {
    type State = usize;
    type Event = usize;
    type Effect = Ev;

    fn on(&self, s: &usize, e: &usize) -> Step<usize, Ev> {
        match self.table[*s][*e] {
            Act::None => Step::unhandled(),
            Act::Stay => Step::stay().emit(Ev::Step(*s, *e)),
            Act::Go(t) => Step::go(t).emit(Ev::Step(*s, *e)),
        }
    }

    fn parent(&self, s: &usize) -> Option<usize> {
        self.parent[*s]
    }

    fn initial(&self, s: &usize) -> Option<usize> {
        self.initial[*s]
    }

    fn enter(&self, s: &usize) -> Option<Ev> {
        Some(Ev::In(*s))
    }

    fn exit(&self, s: &usize) -> Option<Ev> {
        Some(Ev::Out(*s))
    }
}

/// `s` and its ancestors, innermost first.
fn chain(m: &Random, s: usize) -> Vec<usize> {
    let mut out = vec![s];
    while let Some(p) = m.parent[*out.last().unwrap()] {
        out.push(p);
    }
    out
}

/// The step as the rules say, with lists: the first of the state's chain
/// that handles the event; for a transition, the innermost state strictly
/// above both the handler and the target; exits up to it, the effect,
/// entries down from it, then initial children.
fn reference(m: &Random, s: usize, e: usize) -> (Outcome, usize, Vec<Ev>) {
    let here = chain(m, s);
    let Some((source, act)) = here
        .iter()
        .map(|&x| (x, m.table[x][e]))
        .find(|(_, a)| !matches!(a, Act::None))
    else {
        return (Outcome::Unhandled, s, vec![]);
    };
    match act {
        Act::None => unreachable!(),
        Act::Stay => (Outcome::Stayed, s, vec![Ev::Step(source, e)]),
        Act::Go(t) => {
            let above_source = &chain(m, source)[1..];
            let above_target = chain(m, t)[1..].to_vec();
            let domain = above_source
                .iter()
                .copied()
                .find(|x| above_target.contains(x));
            let mut out = Vec::new();
            for &x in &here {
                if Some(x) == domain {
                    break;
                }
                out.push(Ev::Out(x));
            }
            out.push(Ev::Step(source, e));
            let mut down: Vec<usize> = chain(m, t)
                .into_iter()
                .take_while(|&x| Some(x) != domain)
                .collect();
            down.reverse();
            out.extend(down.iter().map(|&x| Ev::In(x)));
            let mut leaf = t;
            while let Some(k) = m.initial[leaf] {
                out.push(Ev::In(k));
                leaf = k;
            }
            (Outcome::Moved, leaf, out)
        }
    }
}

#[test]
fn random_statecharts_follow_the_rules() {
    let mut rng = Xoshiro256::seed(5);
    for chart in 0..3000 {
        let m = Random::new(&mut rng);
        let n = m.parent.len();
        let mut s = rng.index(n);
        for _ in 0..30 {
            let e = rng.index(4);
            let want = reference(&m, s, e);
            let mut got_fx = Vec::new();
            let mut t = s;
            let outcome = advance(&m, &mut t, &e, |f| got_fx.push(f));
            assert_eq!(
                (outcome, t, got_fx),
                want,
                "chart {chart}: from {s}, event {e}"
            );
            s = t;
        }
    }
}
