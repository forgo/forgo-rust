//! The same two machines in each library, and the event streams they run
//! on. `run_*` functions send every event and return the final state and
//! the sum of the effects' codes, so the tests can check they all agree
//! and `quick` can time them.
//!
//! - **Connection** (flat): 5 states, 6 events, 3 effects. Uniform random
//!   events, so about a third are handled.
//! - **Blinky** (statig's own example, hierarchical): two LED states in a
//!   `blinking` superstate, an entry effect on each LED state.

use forgo_lib_rand::{Rng, Xoshiro256};

/// `n` events of `kinds` kinds, uniformly at random.
pub fn stream(n: usize, kinds: usize, seed: u64) -> Vec<u8> {
    let mut rng = Xoshiro256::seed(seed);
    (0..n).map(|_| rng.index(kinds) as u8).collect()
}

pub mod conn {
    //! The flat machine.

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum State {
        Idle,
        Connecting,
        Connected,
        Closing,
        Failed,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum Event {
        Dial,
        Ack,
        Data,
        Close,
        Error,
        Reset,
    }

    pub const EVENTS: [Event; 6] = [
        Event::Dial,
        Event::Ack,
        Event::Data,
        Event::Close,
        Event::Error,
        Event::Reset,
    ];

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum Fx {
        Send = 1,
        Ready = 2,
        Deliver = 3,
    }

    pub fn events(stream: &[u8]) -> Vec<Event> {
        stream.iter().map(|&k| EVENTS[usize::from(k)]).collect()
    }

    /// The final state's index, and the sum of the effects.
    pub type Result = (u8, u64);

    /// By hand: one `match`, the effect added in place.
    pub fn hand(events: &[Event]) -> Result {
        use {Event as E, State as S};
        let mut s = S::Idle;
        let mut sum = 0u64;
        for e in events {
            let (next, fx) = match (s, e) {
                (S::Idle, E::Dial) => (S::Connecting, Some(Fx::Send)),
                (S::Connecting, E::Ack) => (S::Connected, Some(Fx::Ready)),
                (S::Connecting, E::Error) => (S::Failed, None),
                (S::Connected, E::Data) => (S::Connected, Some(Fx::Deliver)),
                (S::Connected, E::Close) => (S::Closing, Some(Fx::Send)),
                (S::Connected, E::Error) => (S::Failed, None),
                (S::Closing, E::Ack) => (S::Idle, None),
                (S::Failed, E::Reset) => (S::Idle, None),
                _ => (s, None),
            };
            s = next;
            if let Some(fx) = fx {
                sum += fx as u64;
            }
        }
        (s as u8, sum)
    }

    /// forgo_lib_state, the trait written out.
    pub struct Trait;

    impl forgo_lib_state::Machine for Trait {
        type State = State;
        type Event = Event;
        type Effect = Fx;

        #[inline]
        fn on(&self, s: &State, e: &Event) -> forgo_lib_state::Step<State, Fx> {
            use forgo_lib_state::Step;
            use {Event as E, State as S};
            match (s, e) {
                (S::Idle, E::Dial) => Step::go(S::Connecting).emit(Fx::Send),
                (S::Connecting, E::Ack) => Step::go(S::Connected).emit(Fx::Ready),
                (S::Connecting, E::Error) => Step::go(S::Failed),
                (S::Connected, E::Data) => Step::stay().emit(Fx::Deliver),
                (S::Connected, E::Close) => Step::go(S::Closing).emit(Fx::Send),
                (S::Connected, E::Error) => Step::go(S::Failed),
                (S::Closing, E::Ack) => Step::go(S::Idle),
                (S::Failed, E::Reset) => Step::go(S::Idle),
                _ => Step::unhandled(),
            }
        }
    }

    pub fn ours_trait(events: &[Event]) -> Result {
        let mut r = forgo_lib_state::Runner::new(Trait, State::Idle);
        let mut sum = 0u64;
        for e in events {
            r.send(e, |fx| sum += fx as u64);
        }
        (*r.state() as u8, sum)
    }

    /// forgo_lib_state, with `table!`.
    pub struct Table;

    forgo_lib_state::table! {
        Table: State, Event => Fx {
            State::Idle, Event::Dial => State::Connecting, Fx::Send;
            State::Connecting, Event::Ack => State::Connected, Fx::Ready;
            State::Connecting, Event::Error => State::Failed;
            State::Connected, Event::Data => stay, Fx::Deliver;
            State::Connected, Event::Close => State::Closing, Fx::Send;
            State::Connected, Event::Error => State::Failed;
            State::Closing, Event::Ack => State::Idle;
            State::Failed, Event::Reset => State::Idle;
        }
    }

    pub fn ours_table(events: &[Event]) -> Result {
        let mut r = forgo_lib_state::Runner::new(Table, State::Idle);
        let mut sum = 0u64;
        for e in events {
            r.send(e, |fx| sum += fx as u64);
        }
        (*r.state() as u8, sum)
    }

    pub mod rust_fsm {
        //! rust-fsm's DSL. Staying is a transition to the same state; an
        //! event with no transition is an error, ignored.
        use rust_fsm::*;

        state_machine! {
            #[derive(Debug, Clone, Copy, PartialEq)]
            pub conn(Idle)

            Idle(Dial) => Connecting [Send],
            Connecting => {
                Ack => Connected [Ready],
                Error => Failed,
            },
            Connected => {
                Data => Connected [Deliver],
                Close => Closing [Send],
                Error => Failed,
            },
            Closing(Ack) => Idle,
            Failed(Reset) => Idle,
        }

        pub use conn::Input;

        pub fn events(events: &[super::Event]) -> Vec<Input> {
            use super::Event as E;
            events
                .iter()
                .map(|e| match e {
                    E::Dial => Input::Dial,
                    E::Ack => Input::Ack,
                    E::Data => Input::Data,
                    E::Close => Input::Close,
                    E::Error => Input::Error,
                    E::Reset => Input::Reset,
                })
                .collect()
        }

        pub fn run(events: &[Input]) -> super::Result {
            let mut m = conn::StateMachine::new();
            let mut sum = 0u64;
            for e in events {
                if let Ok(Some(out)) = m.consume(e) {
                    sum += match out {
                        conn::Output::Send => 1,
                        conn::Output::Ready => 2,
                        conn::Output::Deliver => 3,
                    };
                }
            }
            let s = match m.state() {
                conn::State::Idle => 0,
                conn::State::Connecting => 1,
                conn::State::Connected => 2,
                conn::State::Closing => 3,
                conn::State::Failed => 4,
            };
            (s, sum)
        }
    }

    pub mod statig {
        //! statig's macros; effects are added to the machine's storage.
        use super::{Event as E, Fx};
        use statig::prelude::*;

        #[derive(Default)]
        pub struct Conn {
            pub sum: u64,
        }

        #[state_machine(initial = "State::idle()")]
        impl Conn {
            #[state]
            fn idle(&mut self, event: &E) -> Outcome<State> {
                match event {
                    E::Dial => {
                        self.sum += Fx::Send as u64;
                        Transition(State::connecting())
                    }
                    _ => Handled,
                }
            }

            #[state]
            fn connecting(&mut self, event: &E) -> Outcome<State> {
                match event {
                    E::Ack => {
                        self.sum += Fx::Ready as u64;
                        Transition(State::connected())
                    }
                    E::Error => Transition(State::failed()),
                    _ => Handled,
                }
            }

            #[state]
            fn connected(&mut self, event: &E) -> Outcome<State> {
                match event {
                    E::Data => {
                        self.sum += Fx::Deliver as u64;
                        Handled
                    }
                    E::Close => {
                        self.sum += Fx::Send as u64;
                        Transition(State::closing())
                    }
                    E::Error => Transition(State::failed()),
                    _ => Handled,
                }
            }

            #[state]
            fn closing(event: &E) -> Outcome<State> {
                match event {
                    E::Ack => Transition(State::idle()),
                    _ => Handled,
                }
            }

            #[state]
            fn failed(event: &E) -> Outcome<State> {
                match event {
                    E::Reset => Transition(State::idle()),
                    _ => Handled,
                }
            }
        }

        pub fn run(events: &[E]) -> super::Result {
            let mut m = Conn::default().state_machine();
            for e in events {
                m.handle(e);
            }
            let s = match m.state() {
                State::Idle {} => 0,
                State::Connecting {} => 1,
                State::Connected {} => 2,
                State::Closing {} => 3,
                State::Failed {} => 4,
            };
            (s, m.inner().sum)
        }
    }
}

pub mod blinky {
    //! The hierarchical machine: statig's Blinky. `LedOn` and `LedOff`
    //! inside `Blinking`; the timer toggles them, the button leaves
    //! `Blinking` or comes back to `LedOn`. Entering an LED state is an
    //! effect (1 for on, 2 for off).

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum State {
        Blinking,
        LedOn,
        LedOff,
        NotBlinking,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum Event {
        Timer,
        Button,
    }

    pub fn events(stream: &[u8]) -> Vec<Event> {
        // Mostly timer ticks, as a blinking LED gets.
        stream
            .iter()
            .map(|&k| if k < 7 { Event::Timer } else { Event::Button })
            .collect()
    }

    /// The final state's index (1 on, 2 off, 3 not blinking), and the
    /// sum of the entry effects.
    pub type Result = (u8, u64);

    /// By hand.
    pub fn hand(events: &[Event]) -> Result {
        use {Event as E, State as S};
        let mut s = S::LedOn;
        let mut sum = 1u64;
        for e in events {
            s = match (s, e) {
                (S::LedOn, E::Timer) => {
                    sum += 2;
                    S::LedOff
                }
                (S::LedOff, E::Timer) => {
                    sum += 1;
                    S::LedOn
                }
                (S::LedOn | S::LedOff, E::Button) => S::NotBlinking,
                (S::NotBlinking, E::Button) => {
                    sum += 1;
                    S::LedOn
                }
                (s, _) => s,
            };
        }
        (s as u8, sum)
    }

    /// forgo_lib_state, with `parent` and `enter`.
    pub struct Ours;

    impl forgo_lib_state::Machine for Ours {
        type State = State;
        type Event = Event;
        type Effect = u64;

        #[inline]
        fn on(&self, s: &State, e: &Event) -> forgo_lib_state::Step<State, u64> {
            use forgo_lib_state::Step;
            use {Event as E, State as S};
            match (s, e) {
                (S::LedOn, E::Timer) => Step::go(S::LedOff),
                (S::LedOff, E::Timer) => Step::go(S::LedOn),
                (S::Blinking, E::Button) => Step::go(S::NotBlinking),
                (S::NotBlinking, E::Button) => Step::go(S::LedOn),
                _ => Step::unhandled(),
            }
        }

        #[inline]
        fn parent(&self, s: &State) -> Option<State> {
            matches!(s, State::LedOn | State::LedOff).then_some(State::Blinking)
        }

        #[inline]
        fn enter(&self, s: &State) -> Option<u64> {
            match s {
                State::LedOn => Some(1),
                State::LedOff => Some(2),
                _ => None,
            }
        }
    }

    pub fn ours(events: &[Event]) -> Result {
        let mut sum = 0u64;
        let mut r = forgo_lib_state::Runner::start(Ours, State::LedOn, |fx| sum += fx);
        for e in events {
            r.send(e, |fx| sum += fx);
        }
        (*r.state() as u8, sum)
    }

    pub mod statig {
        //! statig's own example, with entry actions counting.
        use super::Event as E;
        use statig::prelude::*;

        #[derive(Default)]
        pub struct Blinky {
            pub sum: u64,
        }

        #[state_machine(initial = "State::led_on()")]
        impl Blinky {
            #[state(superstate = "blinking", entry_action = "enter_on")]
            fn led_on(event: &E) -> Outcome<State> {
                match event {
                    E::Timer => Transition(State::led_off()),
                    _ => Super,
                }
            }

            #[action]
            fn enter_on(&mut self) {
                self.sum += 1;
            }

            #[state(superstate = "blinking", entry_action = "enter_off")]
            fn led_off(event: &E) -> Outcome<State> {
                match event {
                    E::Timer => Transition(State::led_on()),
                    _ => Super,
                }
            }

            #[action]
            fn enter_off(&mut self) {
                self.sum += 2;
            }

            #[superstate]
            fn blinking(event: &E) -> Outcome<State> {
                match event {
                    E::Button => Transition(State::not_blinking()),
                    _ => Super,
                }
            }

            #[state]
            fn not_blinking(event: &E) -> Outcome<State> {
                match event {
                    E::Button => Transition(State::led_on()),
                    _ => Super,
                }
            }
        }

        pub fn run(events: &[E]) -> super::Result {
            let mut m = Blinky::default().state_machine();
            // Entered now, not at the first event.
            m.init();
            for e in events {
                m.handle(e);
            }
            let s = match m.state() {
                State::LedOn {} => 1,
                State::LedOff {} => 2,
                State::NotBlinking {} => 3,
            };
            (s, m.inner().sum)
        }
    }
}
