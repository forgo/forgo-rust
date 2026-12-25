//! Exploring machines: what is reached, the limit, the checks, and the
//! diagrams.

use forgo_lib_state::{Edge, Graph, Machine, Outcome, Step};

/// A turnstile, with a broken state nothing leaves.
struct Turnstile;

#[derive(Clone, Debug, PartialEq)]
enum T {
    Locked,
    Open,
    Broken,
}

#[derive(Clone, Debug, PartialEq)]
enum In {
    Coin,
    Push,
    Kick,
    Repair,
}

impl Machine for Turnstile {
    type State = T;
    type Event = In;
    type Effect = ();

    fn on(&self, s: &T, e: &In) -> Step<T, ()> {
        match (s, e) {
            (T::Locked, In::Coin) => Step::go(T::Open),
            (T::Open, In::Coin) => Step::stay(),
            (T::Open, In::Push) => Step::go(T::Locked),
            (T::Locked, In::Kick) => Step::go(T::Broken),
            _ => Step::unhandled(),
        }
    }
}

const EVENTS: [In; 4] = [In::Coin, In::Push, In::Kick, In::Repair];

#[test]
fn exploring_finds_states_edges_and_problems() {
    let g = Graph::explore(&Turnstile, T::Locked, &EVENTS, 100);
    assert!(g.is_complete());
    assert_eq!(g.states(), [T::Locked, T::Open, T::Broken]);
    assert_eq!(
        g.edges(),
        [
            Edge {
                from: 0,
                event: 0,
                to: 1,
                outcome: Outcome::Moved
            },
            Edge {
                from: 0,
                event: 2,
                to: 2,
                outcome: Outcome::Moved
            },
            Edge {
                from: 1,
                event: 0,
                to: 1,
                outcome: Outcome::Stayed
            },
            Edge {
                from: 1,
                event: 1,
                to: 0,
                outcome: Outcome::Moved
            },
        ]
    );
    assert_eq!(g.dead_ends(), [&T::Broken]);
    assert_eq!(g.unhandled_events(), [&In::Repair]);
    assert!(g.unreachable(&[T::Locked, T::Open, T::Broken]).is_empty());
    assert_eq!(
        Graph::explore(&Turnstile, T::Broken, &EVENTS, 100).states(),
        [T::Broken]
    );
}

#[test]
fn diagrams() {
    let g = Graph::explore(&Turnstile, T::Locked, &EVENTS, 100);
    assert_eq!(
        g.mermaid(),
        "stateDiagram-v2\n    state \"Locked\" as s0\n    state \"Open\" as s1\n    state \"Broken\" as s2\n    [*] --> s0\n    s0 --> s1 : Coin\n    s0 --> s2 : Kick\n    s1 --> s1 : Coin\n    s1 --> s0 : Push\n"
    );
    assert_eq!(
        g.dot(),
        "digraph {\n    start [shape=point];\n    s0 [label=\"Locked\"];\n    s1 [label=\"Open\"];\n    s2 [label=\"Broken\"];\n    start -> s0;\n    s0 -> s1 [label=\"Coin\"];\n    s0 -> s2 [label=\"Kick\"];\n    s1 -> s1 [label=\"Coin\"];\n    s1 -> s0 [label=\"Push\"];\n}\n"
    );
}

/// A counter with no top: exploring it stops at the limit.
struct Up;

impl Machine for Up {
    type State = u64;
    type Event = ();
    type Effect = ();

    fn on(&self, n: &u64, _: &()) -> Step<u64, ()> {
        Step::go(n + 1)
    }
}

#[test]
fn exploring_stops_at_the_limit() {
    let g = Graph::explore(&Up, 0, &[()], 50);
    assert!(!g.is_complete());
    assert_eq!(g.states().len(), 50);
    assert_eq!(g.edges().len(), 49);
}

#[test]
fn quotes_in_names_are_escaped() {
    struct Q;
    impl Machine for Q {
        type State = &'static str;
        type Event = &'static str;
        type Effect = ();
        fn on(&self, s: &&'static str, _: &&'static str) -> Step<&'static str, ()> {
            if *s == "a" {
                Step::go("b")
            } else {
                Step::unhandled()
            }
        }
    }
    let g = Graph::explore(&Q, "a", &["x:y"], 10);
    assert!(
        g.mermaid().contains("state \"#quot;a#quot;\" as s0"),
        "{}",
        g.mermaid()
    );
    assert!(
        g.mermaid().contains("s0 --> s1 : \"x#colon;y\""),
        "{}",
        g.mermaid()
    );
    assert!(g.dot().contains("s0 [label=\"\\\"a\\\"\"];"), "{}", g.dot());
}
