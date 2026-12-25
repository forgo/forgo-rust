use crate::{Machine, Outcome, advance, start};
use alloc::vec::Vec;

/// A machine and the state it is in.
///
/// ```
/// use forgo_lib_state::{Machine, Outcome, Runner, Step};
///
/// struct Counter;
///
/// impl Machine for Counter {
///     type State = u32;
///     type Event = ();
///     type Effect = u32;
///
///     fn on(&self, n: &u32, _: &()) -> Step<u32, u32> {
///         if *n < 3 { Step::update(n + 1).emit(n + 1) } else { Step::unhandled() }
///     }
/// }
///
/// let mut c = Runner::new(Counter, 0);
/// let mut seen = Vec::new();
/// while c.send(&(), |n| seen.push(n)) != Outcome::Unhandled {}
/// assert_eq!(seen, [1, 2, 3]);
/// ```
#[derive(Clone, Debug)]
pub struct Runner<M: Machine> {
    machine: M,
    state: M::State,
}

impl<M: Machine> Runner<M> {
    /// The machine, in `state` as it is (nothing entered).
    pub fn new(machine: M, state: M::State) -> Self {
        Runner { machine, state }
    }

    /// The machine, entering `state` and the states it is inside of (see
    /// [`start`]), with the entry effects given to `effects`.
    pub fn start(machine: M, state: M::State, effects: impl FnMut(M::Effect)) -> Self {
        let state = start(&machine, state, effects);
        Runner { machine, state }
    }

    /// Performs `event` (see [`advance`]), giving each effect to `effects`.
    #[inline]
    pub fn send(&mut self, event: &M::Event, effects: impl FnMut(M::Effect)) -> Outcome {
        advance(&self.machine, &mut self.state, event, effects)
    }

    /// Performs `event`, and returns its effects.
    pub fn collect(&mut self, event: &M::Event) -> Vec<M::Effect> {
        let mut out = Vec::new();
        self.send(event, |fx| out.push(fx));
        out
    }

    /// The current state.
    #[inline]
    pub fn state(&self) -> &M::State {
        &self.state
    }

    /// Whether the machine is in `state`: the current state or one it is
    /// inside of.
    pub fn is_in(&self, state: &M::State) -> bool {
        if &self.state == state {
            return true;
        }
        let mut up = self.machine.parent(&self.state);
        while let Some(s) = up {
            if &s == state {
                return true;
            }
            up = self.machine.parent(&s);
        }
        false
    }

    /// The machine.
    pub fn machine(&self) -> &M {
        &self.machine
    }

    /// The machine and its state, apart.
    pub fn into_parts(self) -> (M, M::State) {
        (self.machine, self.state)
    }
}
