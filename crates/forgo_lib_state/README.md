# forgo_lib_state

State machines in plain Rust. States, events and effects are your own
enums, and a machine is one trait with one required method. A step returns
what to do instead of doing it, so machines are deterministic, replayable
and testable without mocks. No dependencies, no `unsafe`, `no_std` (with
`alloc`).

Other libraries make you choose between a macro language, typestate that
can't sit in a struct, or flat machines with no introspection. This one
avoids all three:

- **Plain Rust first.** `Machine::on(&self, state, event) -> Step`.
  Guards are `if`s, and `match` checks every case is covered. No macro is
  needed, so IDEs, error messages and compile times stay as they are.
- **Pure steps.** `Step::go(next).emit(effect)`, `Step::stay()`,
  `Step::update(new_data)` or `Step::unhandled()`. Whoever runs the
  machine performs the effects: a loop, threads, async, wasm.
- **Statecharts when wanted.** `parent` nests states, and an event a state
  doesn't handle goes to its parent. `enter` and `exit` effects run in
  statechart order (innermost exits first, then the transition's effect,
  then outermost entries first), and `initial` picks a parent's first
  child.
- **Introspection without a DSL.** `Graph::explore` runs the machine from
  a state on sample events and finds what's reachable. It reports
  unreachable states, events nothing handles and dead ends, and draws the
  machine as Mermaid or Graphviz.
- **A testing kit.** Record a trace and replay it against a changed
  machine. Walk it at random, checking an invariant after every step
  (with any random number generator). See which transitions the walks
  covered.
- **`table!`, optionally.** For machines that are only a table: one row a
  transition, with patterns, guards and effects, in `macro_rules!` (no
  procedural macro). It generates the same trait, plus the rows as data.

## Install

```sh
cargo add forgo_lib_state
```

## Quick start

```rust
use forgo_lib_state::{Graph, Machine, Runner, Step};

// A prompt for a secret: up to three tries.
#[derive(Clone, Debug, PartialEq)]
enum Prompt { Asking { tries: u8 }, Accepted, Refused }
#[derive(Clone, Debug)]
enum Input { Secret(&'static str), Cancel }
#[derive(Debug, PartialEq)]
enum Do { Ask, Warn(u8), Unlock, Quit }

struct Login { secret: &'static str }

impl Machine for Login {
    type State = Prompt;
    type Event = Input;
    type Effect = Do;

    fn on(&self, state: &Prompt, input: &Input) -> Step<Prompt, Do> {
        match (state, input) {
            (Prompt::Asking { .. }, Input::Secret(s)) if *s == self.secret => {
                Step::go(Prompt::Accepted).emit(Do::Unlock)
            }
            (Prompt::Asking { tries }, Input::Secret(_)) if *tries < 2 => {
                Step::update(Prompt::Asking { tries: tries + 1 }).emit(Do::Warn(2 - tries))
            }
            (Prompt::Asking { .. }, _) => Step::go(Prompt::Refused).emit(Do::Quit),
            _ => Step::unhandled(),
        }
    }

    fn enter(&self, state: &Prompt) -> Option<Do> {
        matches!(state, Prompt::Asking { .. }).then_some(Do::Ask)
    }
}

let login = Login { secret: "hunter2" };
let mut asked = Vec::new();
let mut run = Runner::start(&login, Prompt::Asking { tries: 0 }, |fx| asked.push(fx));
assert_eq!(asked, [Do::Ask]);
assert_eq!(run.collect(&Input::Secret("letmein")), [Do::Warn(2)]);
assert_eq!(run.collect(&Input::Secret("hunter2")), [Do::Unlock]);
assert_eq!(run.state(), &Prompt::Accepted);

// What the machine can do, found by running it.
let events = [Input::Secret("hunter2"), Input::Secret("wrong"), Input::Cancel];
let graph = Graph::explore(&login, Prompt::Asking { tries: 0 }, &events, 100);
assert_eq!(graph.states().len(), 5);
assert_eq!(graph.dead_ends(), [&Prompt::Accepted, &Prompt::Refused]);
println!("{}", graph.mermaid());
```

## Speed

[forgo_lib_state_bench](../forgo_lib_state_bench) runs the same machines
by hand, with this crate, with statig and with rust-fsm, checks that they
agree, and times them per event. On a flat machine every one costs the
same as a hand-written `match`. On statig's own hierarchical example this
crate is within about 4% of hand-written code, and faster than statig.

## Not yet

- History states and parallel regions, which can be built by composing
  machines for now.
- Hierarchy in `table!`.

## MSRV and license

Rust 1.88 or newer. MIT license.
