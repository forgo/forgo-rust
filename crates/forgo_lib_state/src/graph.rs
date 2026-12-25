use crate::{Machine, Outcome, advance, start};
use alloc::collections::VecDeque;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::fmt::{Debug, Write};

/// One transition of a [`Graph`]: indexes into its states and events.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Edge {
    /// The state it is taken in.
    pub from: usize,
    /// The event.
    pub event: usize,
    /// The state it leads to (`from`, if it stayed).
    pub to: usize,
    /// What the step did.
    pub outcome: Outcome,
}

/// A machine explored from a state: every state reached by sending every
/// one of some events, and the transitions between them.
///
/// ```
/// use forgo_lib_state::{Graph, Machine, Step};
///
/// struct Light;
///
/// impl Machine for Light {
///     type State = &'static str;
///     type Event = &'static str;
///     type Effect = ();
///
///     fn on(&self, s: &&'static str, e: &&'static str) -> Step<&'static str, ()> {
///         match (*s, *e) {
///             ("off", "flip") => Step::go("on"),
///             ("on", "flip") => Step::go("off"),
///             ("on", "break") => Step::go("broken"),
///             _ => Step::unhandled(),
///         }
///     }
/// }
///
/// let g = Graph::explore(&Light, "off", &["flip", "break", "fix"], 100);
/// assert_eq!(g.states(), ["off", "on", "broken"]);
/// assert_eq!(g.dead_ends(), [&"broken"]);
/// assert_eq!(g.unhandled_events(), [&"fix"]);
/// assert_eq!(g.unreachable(&["off", "on", "broken", "dimmed"]), [&"dimmed"]);
/// assert!(g.mermaid().contains("s0 --> s1 : \"flip\""));
/// ```
#[derive(Clone, Debug)]
pub struct Graph<S, E> {
    states: Vec<S>,
    events: Vec<E>,
    edges: Vec<Edge>,
    complete: bool,
}

impl<S: Clone + PartialEq, E: Clone> Graph<S, E> {
    /// Explores `machine` from `initial` (entered as [`start`] enters it):
    /// in each state reached, each of `events`, breadth first. Stops
    /// adding states at `limit` (then [`is_complete`](Graph::is_complete)
    /// is false). States are compared with `==`, so states holding data
    /// count once per value.
    pub fn explore<M>(machine: &M, initial: S, events: &[E], limit: usize) -> Graph<S, E>
    where
        M: Machine<State = S, Event = E> + ?Sized,
    {
        let first = start(machine, initial, |_| {});
        let mut g = Graph {
            states: Vec::from([first]),
            events: events.to_vec(),
            edges: Vec::new(),
            complete: true,
        };
        let mut queue = VecDeque::from([0]);
        while let Some(from) = queue.pop_front() {
            for (event, e) in events.iter().enumerate() {
                let mut s = g.states[from].clone();
                let outcome = advance(machine, &mut s, e, |_| {});
                if outcome == Outcome::Unhandled {
                    continue;
                }
                let to = match g.index(&s) {
                    Some(i) => i,
                    None if g.states.len() < limit => {
                        g.states.push(s);
                        queue.push_back(g.states.len() - 1);
                        g.states.len() - 1
                    }
                    None => {
                        g.complete = false;
                        continue;
                    }
                };
                g.edges.push(Edge {
                    from,
                    event,
                    to,
                    outcome,
                });
            }
        }
        g
    }
}

impl<S: PartialEq, E> Graph<S, E> {
    /// The states reached, the first the one explored from.
    pub fn states(&self) -> &[S] {
        &self.states
    }

    /// The events tried in each state.
    pub fn events(&self) -> &[E] {
        &self.events
    }

    /// The transitions: each state's handled events, in order.
    pub fn edges(&self) -> &[Edge] {
        &self.edges
    }

    /// Whether every reachable state was explored (under the limit).
    pub fn is_complete(&self) -> bool {
        self.complete
    }

    /// The index of `state` among [`states`](Graph::states).
    pub fn index(&self, state: &S) -> Option<usize> {
        self.states.iter().position(|s| s == state)
    }

    /// The states of `all` never reached.
    pub fn unreachable<'a>(&self, all: &'a [S]) -> Vec<&'a S> {
        all.iter().filter(|s| self.index(s).is_none()).collect()
    }

    /// The events no state reached handles.
    pub fn unhandled_events(&self) -> Vec<&E> {
        let mut handled = alloc::vec![false; self.events.len()];
        for e in &self.edges {
            handled[e.event] = true;
        }
        self.events
            .iter()
            .zip(handled)
            .filter(|(_, h)| !h)
            .map(|(e, _)| e)
            .collect()
    }

    /// The states that no event leaves: once there, the machine stays.
    pub fn dead_ends(&self) -> Vec<&S> {
        let mut leaves = alloc::vec![false; self.states.len()];
        for e in &self.edges {
            if e.to != e.from {
                leaves[e.from] = true;
            }
        }
        self.states
            .iter()
            .zip(leaves)
            .filter(|(_, l)| !l)
            .map(|(s, _)| s)
            .collect()
    }
}

impl<S: Debug, E: Debug> Graph<S, E> {
    /// The machine as a Mermaid state diagram, states and events named by
    /// their `Debug` forms. Stays are drawn as loops.
    pub fn mermaid(&self) -> String {
        let mut out = String::from("stateDiagram-v2\n");
        for (i, s) in self.states.iter().enumerate() {
            let _ = writeln!(
                out,
                "    state \"{}\" as s{i}",
                quote(&format!("{s:?}"), "#quot;")
            );
        }
        out.push_str("    [*] --> s0\n");
        for e in &self.edges {
            let label = format!("{:?}", self.events[e.event]).replace(':', "#colon;");
            let _ = writeln!(out, "    s{} --> s{} : {}", e.from, e.to, label);
        }
        out
    }

    /// The machine in Graphviz's DOT language.
    pub fn dot(&self) -> String {
        let mut out = String::from("digraph {\n    start [shape=point];\n");
        for (i, s) in self.states.iter().enumerate() {
            let _ = writeln!(
                out,
                "    s{i} [label=\"{}\"];",
                quote(&format!("{s:?}"), "\\\"")
            );
        }
        out.push_str("    start -> s0;\n");
        for e in &self.edges {
            let label = quote(&format!("{:?}", self.events[e.event]), "\\\"");
            let _ = writeln!(out, "    s{} -> s{} [label=\"{label}\"];", e.from, e.to);
        }
        out.push_str("}\n");
        out
    }
}

/// `text` with each `"` written as `with`.
fn quote(text: &str, with: &str) -> String {
    text.replace('"', with)
}
