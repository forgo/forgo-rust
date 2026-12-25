//! State machines in plain Rust: your own enums for states, events and
//! effects, one trait to implement, and steps that return what to do
//! instead of doing it.
//!
//! ```
//! use forgo_lib_state::{Machine, Runner, Step};
//!
//! #[derive(Clone, Debug, PartialEq)]
//! enum Door { Closed, Open, Locked }
//! enum Input { Push, Pull, Lock, Unlock }
//! #[derive(Debug, PartialEq)]
//! enum Sound { Creak, Click }
//!
//! struct Rules;
//!
//! impl Machine for Rules {
//!     type State = Door;
//!     type Event = Input;
//!     type Effect = Sound;
//!
//!     fn on(&self, door: &Door, input: &Input) -> Step<Door, Sound> {
//!         match (door, input) {
//!             (Door::Closed, Input::Push) => Step::go(Door::Open).emit(Sound::Creak),
//!             (Door::Open, Input::Pull) => Step::go(Door::Closed),
//!             (Door::Closed, Input::Lock) => Step::go(Door::Locked).emit(Sound::Click),
//!             (Door::Locked, Input::Unlock) => Step::go(Door::Closed).emit(Sound::Click),
//!             _ => Step::unhandled(),
//!         }
//!     }
//! }
//!
//! let mut door = Runner::new(Rules, Door::Closed);
//! assert_eq!(door.collect(&Input::Push), [Sound::Creak]);
//! assert_eq!(door.state(), &Door::Open);
//! assert!(door.collect(&Input::Lock).is_empty()); // not while open
//! ```
//!
//! - [`Machine`]: what a machine is. [`Machine::on`] says what an event
//!   does in a state, as a [`Step`]: go to another state, stay, update
//!   the state's data, or not handled, each with an effect if wanted.
//!   Guards are `if`s, and `match` checks that every case is covered.
//! - Hierarchy, when wanted: [`Machine::parent`] nests states, and an
//!   event a state doesn't handle goes to its parent. Entry and exit
//!   effects ([`Machine::enter`], [`Machine::exit`]) run in statechart
//!   order, and [`Machine::initial`] gives a parent's first child.
//! - [`Runner`] holds a machine and its state and performs steps;
//!   [`advance`] is the same step as a plain function.
//! - [`Graph`]: the machine explored from a state. Lists unreachable
//!   states, events nothing handles and dead ends, and draws the machine
//!   as Mermaid or Graphviz.
//! - [`testing`]: traces recorded and replayed, random walks checked
//!   against invariants, and which transitions they covered.
//! - [`table!`]: the trait written for you, for machines that are only a
//!   table.
//!
//! No dependencies, no `unsafe`, `no_std` (with `alloc`).

#![no_std]
#![forbid(unsafe_code)]
#![warn(missing_docs)]
#![cfg_attr(docsrs, feature(doc_cfg))]

extern crate alloc;

/// The README's examples, compiled and run as doctests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
pub struct ReadmeDoctests;

mod graph;
mod runner;
mod table;
pub mod testing;

pub use graph::{Edge, Graph};
pub use runner::Runner;
pub use table::Row;

/// A state machine: what each event does in each state.
///
/// Only [`on`](Machine::on) is required. The rest add hierarchy and entry
/// and exit effects, and do nothing unless written.
pub trait Machine {
    /// The states. Usually an enum, whose variants can hold data.
    type State: Clone + PartialEq;
    /// The events.
    type Event;
    /// What a step asks to be done: output, I/O, timers. The machine only
    /// says so, and whoever runs it does it. Use a list type for several
    /// effects in one step.
    type Effect;

    /// What `event` does in `state`.
    fn on(&self, state: &Self::State, event: &Self::Event) -> Step<Self::State, Self::Effect>;

    /// The state that `state` is inside of, if any. An event that `state`
    /// doesn't handle is tried in its parent, then the parent's parent.
    fn parent(&self, state: &Self::State) -> Option<Self::State> {
        let _ = state;
        None
    }

    /// The state entered inside `state` when it is entered, if any (a
    /// parent's first child).
    fn initial(&self, state: &Self::State) -> Option<Self::State> {
        let _ = state;
        None
    }

    /// The effect of entering `state`.
    fn enter(&self, state: &Self::State) -> Option<Self::Effect> {
        let _ = state;
        None
    }

    /// The effect of leaving `state`.
    fn exit(&self, state: &Self::State) -> Option<Self::Effect> {
        let _ = state;
        None
    }
}

impl<M: Machine + ?Sized> Machine for &M {
    type State = M::State;
    type Event = M::Event;
    type Effect = M::Effect;

    #[inline]
    fn on(&self, state: &M::State, event: &M::Event) -> Step<M::State, M::Effect> {
        (**self).on(state, event)
    }

    #[inline]
    fn parent(&self, state: &M::State) -> Option<M::State> {
        (**self).parent(state)
    }

    #[inline]
    fn initial(&self, state: &M::State) -> Option<M::State> {
        (**self).initial(state)
    }

    #[inline]
    fn enter(&self, state: &M::State) -> Option<M::Effect> {
        (**self).enter(state)
    }

    #[inline]
    fn exit(&self, state: &M::State) -> Option<M::Effect> {
        (**self).exit(state)
    }
}

/// What an event does: a [`Kind`] of step, and the effect of taking it.
#[must_use]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Step<S, Fx> {
    kind: Kind<S>,
    effect: Option<Fx>,
}

/// The kinds of [`Step`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Kind<S> {
    /// The state doesn't handle the event: its parent is asked next.
    Unhandled,
    /// Handled, and the state stays as it is.
    Stay,
    /// Handled, and the current state's value replaced, without leaving
    /// or entering it: for changing a state's data.
    Update(S),
    /// Handled, and to this state: the states left are exited, then the
    /// step's effect, then the states entered are entered.
    Go(S),
}

impl<S, Fx> Step<S, Fx> {
    /// The event isn't handled here.
    #[inline]
    pub fn unhandled() -> Self {
        Step {
            kind: Kind::Unhandled,
            effect: None,
        }
    }

    /// Handled; the state stays.
    #[inline]
    pub fn stay() -> Self {
        Step {
            kind: Kind::Stay,
            effect: None,
        }
    }

    /// Handled; the current state becomes `state` with no exit or entry.
    #[inline]
    pub fn update(state: S) -> Self {
        Step {
            kind: Kind::Update(state),
            effect: None,
        }
    }

    /// Handled; to `state`.
    #[inline]
    pub fn go(state: S) -> Self {
        Step {
            kind: Kind::Go(state),
            effect: None,
        }
    }

    /// This step, with `effect` (replacing any it had).
    #[inline]
    pub fn emit(mut self, effect: Fx) -> Self {
        self.effect = Some(effect);
        self
    }

    /// What kind of step.
    #[inline]
    pub fn kind(&self) -> &Kind<S> {
        &self.kind
    }

    /// The step's effect.
    #[inline]
    pub fn effect(&self) -> Option<&Fx> {
        self.effect.as_ref()
    }

    /// Whether the event was handled.
    #[inline]
    pub fn is_handled(&self) -> bool {
        !matches!(self.kind, Kind::Unhandled)
    }

    /// The kind and the effect.
    #[inline]
    pub fn into_parts(self) -> (Kind<S>, Option<Fx>) {
        (self.kind, self.effect)
    }
}

/// What a step did.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Outcome {
    /// No state handled the event; nothing changed.
    Unhandled,
    /// Handled, and the state stayed.
    Stayed,
    /// Handled, and the state's value replaced.
    Updated,
    /// Handled, and the machine went to a state (perhaps the same one,
    /// left and entered again).
    Moved,
}

/// Performs one step: `event` in `*state`, with each effect given to
/// `effects` in order.
///
/// The current state is asked first, then its parents. For a
/// [`Kind::Go`] from the state `source` that handled the event, the
/// states from the current one up to (not including) the nearest state
/// containing both `source` and the target are exited, innermost first;
/// then the step's own effect; then the states down to the target are
/// entered, outermost first, and its [`initial`](Machine::initial)
/// children after it. Going to the current state leaves and enters it
/// again; [`Kind::Stay`] and [`Kind::Update`] don't.
#[inline]
pub fn advance<M: Machine + ?Sized>(
    machine: &M,
    state: &mut M::State,
    event: &M::Event,
    mut effects: impl FnMut(M::Effect),
) -> Outcome {
    let mut step = machine.on(state, event);
    // The ancestor that handled it, if not the state itself.
    let mut source = None;
    if !step.is_handled() {
        let mut up = machine.parent(state);
        loop {
            let Some(s) = up else {
                return Outcome::Unhandled;
            };
            step = machine.on(&s, event);
            if step.is_handled() {
                source = Some(s);
                break;
            }
            up = machine.parent(&s);
        }
    }
    let (kind, effect) = step.into_parts();
    match kind {
        Kind::Unhandled => Outcome::Unhandled,
        Kind::Stay => {
            if let Some(fx) = effect {
                effects(fx);
            }
            Outcome::Stayed
        }
        Kind::Update(new) => {
            *state = new;
            if let Some(fx) = effect {
                effects(fx);
            }
            Outcome::Updated
        }
        Kind::Go(target) => {
            let domain = common_ancestor(machine, source.as_ref().unwrap_or(&*state), &target);
            // Out, innermost first.
            if let Some(fx) = machine.exit(state) {
                effects(fx);
            }
            let mut up = machine.parent(state);
            while let Some(s) = up {
                if Some(&s) == domain.as_ref() {
                    break;
                }
                if let Some(fx) = machine.exit(&s) {
                    effects(fx);
                }
                up = machine.parent(&s);
            }
            if let Some(fx) = effect {
                effects(fx);
            }
            *state = enter_down(machine, target, domain.as_ref(), &mut effects);
            Outcome::Moved
        }
    }
}

/// Enters `state` and the states above it, outermost first, as
/// [`advance`] does when going to it from outside every state, and returns
/// the state the machine is then in (after the
/// [`initial`](Machine::initial) children).
pub fn start<M: Machine + ?Sized>(
    machine: &M,
    state: M::State,
    mut effects: impl FnMut(M::Effect),
) -> M::State {
    enter_down(machine, state, None, &mut effects)
}

/// Enters the states from just inside `domain` down to `target`, then
/// `target`'s initial children; returns the innermost.
fn enter_down<M: Machine + ?Sized>(
    machine: &M,
    target: M::State,
    domain: Option<&M::State>,
    effects: &mut impl FnMut(M::Effect),
) -> M::State {
    enter_path(machine, &target, domain, effects);
    let mut leaf = target;
    while let Some(child) = machine.initial(&leaf) {
        if let Some(fx) = machine.enter(&child) {
            effects(fx);
        }
        leaf = child;
    }
    leaf
}

fn enter_path<M: Machine + ?Sized>(
    machine: &M,
    state: &M::State,
    domain: Option<&M::State>,
    effects: &mut impl FnMut(M::Effect),
) {
    if let Some(p) = machine.parent(state)
        && Some(&p) != domain
    {
        enter_path(machine, &p, domain, effects);
    }
    if let Some(fx) = machine.enter(state) {
        effects(fx);
    }
}

/// The innermost state strictly containing both `a` and `b` (`None`: the
/// top).
fn common_ancestor<M: Machine + ?Sized>(
    machine: &M,
    a: &M::State,
    b: &M::State,
) -> Option<M::State> {
    let depth = |mut s: Option<M::State>| {
        let mut d = 0usize;
        while let Some(x) = s {
            d += 1;
            s = machine.parent(&x);
        }
        d
    };
    let mut x = machine.parent(a);
    let mut y = machine.parent(b);
    // The common cases: a flat machine (nothing above either), and
    // siblings.
    if x == y {
        return x;
    }
    let (mut dx, mut dy) = (depth(x.clone()), depth(y.clone()));
    while dx > dy {
        x = x.and_then(|s| machine.parent(&s));
        dx -= 1;
    }
    while dy > dx {
        y = y.and_then(|s| machine.parent(&s));
        dy -= 1;
    }
    while x != y {
        x = x.and_then(|s| machine.parent(&s));
        y = y.and_then(|s| machine.parent(&s));
    }
    x
}
