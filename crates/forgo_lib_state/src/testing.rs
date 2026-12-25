//! Testing machines: record what they do, replay it, walk them at random
//! checking invariants, and see which transitions the walks covered.
//!
//! ```
//! use forgo_lib_rand::{Rng, Xoshiro256};
//! use forgo_lib_state::testing::{replay, walk};
//! use forgo_lib_state::{Graph, Machine, Step};
//!
//! struct Gauge; // 0 to 3, up and down
//!
//! impl Machine for Gauge {
//!     type State = u8;
//!     type Event = i8;
//!     type Effect = ();
//!
//!     fn on(&self, n: &u8, d: &i8) -> Step<u8, ()> {
//!         match n.checked_add_signed(*d) {
//!             Some(m) if m <= 3 => Step::go(m),
//!             _ => Step::unhandled(),
//!         }
//!     }
//! }
//!
//! let events = [1, -1];
//! let mut rng = Xoshiro256::seed(1);
//! let trace = walk(&Gauge, 0, &events, 200, |n| rng.index(n), |r| {
//!     if r.state <= 3 { Ok(()) } else { Err("past the top".into()) }
//! })
//! .unwrap();
//! assert_eq!(replay(&Gauge, &trace), Ok(()));
//!
//! let graph = Graph::explore(&Gauge, 0, &events, 100);
//! let covered = graph.coverage([&trace]);
//! assert!(covered.missing.is_empty(), "{:?}", covered.missing);
//! ```

use crate::{Edge, Graph, Machine, Outcome, advance};
use alloc::string::String;
use alloc::vec::Vec;

/// A [`Trace`] of machine `M`.
pub type TraceOf<M> = Trace<<M as Machine>::State, <M as Machine>::Event, <M as Machine>::Effect>;
/// A [`Record`] of machine `M`.
pub type RecordOf<M> = Record<<M as Machine>::State, <M as Machine>::Event, <M as Machine>::Effect>;
/// A [`Divergence`] of machine `M`.
pub type DivergenceOf<M> =
    Divergence<<M as Machine>::State, <M as Machine>::Event, <M as Machine>::Effect>;
/// A [`Violation`] of machine `M`.
pub type ViolationOf<M> =
    Violation<<M as Machine>::State, <M as Machine>::Event, <M as Machine>::Effect>;

/// One step of a [`Trace`]: the event, what it did, the state after, and
/// the effects in order.
#[derive(Clone, Debug, PartialEq)]
pub struct Record<S, E, Fx> {
    /// The event sent.
    pub event: E,
    /// What it did.
    pub outcome: Outcome,
    /// The state after it.
    pub state: S,
    /// Its effects, in order.
    pub effects: Vec<Fx>,
}

/// What a machine did from a state: its steps, in order.
#[derive(Clone, Debug, PartialEq)]
pub struct Trace<S, E, Fx> {
    /// The state it started in (as it was, nothing entered).
    pub start: S,
    /// The steps.
    pub steps: Vec<Record<S, E, Fx>>,
}

/// Where a [`replay`] went differently.
#[derive(Clone, Debug, PartialEq)]
pub struct Divergence<S, E, Fx> {
    /// The index of the step.
    pub step: usize,
    /// What the trace says.
    pub expected: Record<S, E, Fx>,
    /// What the machine did.
    pub got: Record<S, E, Fx>,
}

/// A random walk that broke an invariant: the trace up to and including
/// the step that did, and the invariant's message.
#[derive(Clone, Debug, PartialEq)]
pub struct Violation<S, E, Fx> {
    /// The steps taken, the last the one that broke it.
    pub trace: Trace<S, E, Fx>,
    /// What the invariant said.
    pub message: String,
}

/// Which of a [`Graph`]'s transitions some traces took.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Coverage {
    /// How many distinct transitions were taken.
    pub covered: usize,
    /// How many the graph has.
    pub total: usize,
    /// The ones not taken.
    pub missing: Vec<Edge>,
}

/// Sends `events` to `machine` from `start`, recording each step.
pub fn record<M>(
    machine: &M,
    start: M::State,
    events: impl IntoIterator<Item = M::Event>,
) -> TraceOf<M>
where
    M: Machine + ?Sized,
{
    let mut state = start.clone();
    let steps = events
        .into_iter()
        .map(|event| one(machine, &mut state, event))
        .collect();
    Trace { start, steps }
}

/// Sends the trace's events again, checking every step does the same.
pub fn replay<M>(machine: &M, trace: &TraceOf<M>) -> Result<(), DivergenceOf<M>>
where
    M: Machine + ?Sized,
    M::Event: Clone,
    M::Effect: PartialEq + Clone,
{
    let mut state = trace.start.clone();
    for (step, expected) in trace.steps.iter().enumerate() {
        let got = one(machine, &mut state, expected.event.clone());
        if got.outcome != expected.outcome
            || got.state != expected.state
            || got.effects != expected.effects
        {
            return Err(Divergence {
                step,
                expected: expected.clone(),
                got,
            });
        }
    }
    Ok(())
}

/// Walks `machine` from `start` for `steps` steps, each sending the event
/// of `events` at the index `pick(events.len())` gives (below it: a random
/// number generator's, as `|n| rng.index(n)`), and checks `invariant`
/// after each.
pub fn walk<M>(
    machine: &M,
    start: M::State,
    events: &[M::Event],
    steps: usize,
    mut pick: impl FnMut(usize) -> usize,
    mut invariant: impl FnMut(&RecordOf<M>) -> Result<(), String>,
) -> Result<TraceOf<M>, ViolationOf<M>>
where
    M: Machine + ?Sized,
    M::Event: Clone,
{
    let mut trace = Trace {
        start: start.clone(),
        steps: Vec::new(),
    };
    let mut state = start;
    if events.is_empty() {
        return Ok(trace);
    }
    for _ in 0..steps {
        let event = events[pick(events.len()) % events.len()].clone();
        let record = one(machine, &mut state, event);
        let checked = invariant(&record);
        trace.steps.push(record);
        if let Err(message) = checked {
            return Err(Violation { trace, message });
        }
    }
    Ok(trace)
}

impl<S: PartialEq, E: PartialEq> Graph<S, E> {
    /// Which of this graph's transitions `traces` took.
    pub fn coverage<'a, Fx: 'a>(
        &self,
        traces: impl IntoIterator<Item = &'a Trace<S, E, Fx>>,
    ) -> Coverage
    where
        S: 'a,
        E: 'a,
    {
        let mut taken = alloc::vec![false; self.edges().len()];
        for t in traces {
            let mut from = self.index(&t.start);
            for r in &t.steps {
                let to = self.index(&r.state);
                if let (Some(f), Some(event)) =
                    (from, self.events().iter().position(|e| *e == r.event))
                    && let Some(k) = self
                        .edges()
                        .iter()
                        .position(|e| e.from == f && e.event == event)
                {
                    taken[k] = true;
                }
                from = to;
            }
        }
        let missing: Vec<Edge> = self
            .edges()
            .iter()
            .zip(&taken)
            .filter(|(_, t)| !**t)
            .map(|(e, _)| *e)
            .collect();
        Coverage {
            covered: taken.len() - missing.len(),
            total: taken.len(),
            missing,
        }
    }
}

fn one<M: Machine + ?Sized>(machine: &M, state: &mut M::State, event: M::Event) -> RecordOf<M> {
    let mut effects = Vec::new();
    let outcome = advance(machine, state, &event, |fx| effects.push(fx));
    Record {
        event,
        outcome,
        state: state.clone(),
        effects,
    }
}
