//! The table macro: each kind of row, guards in order, bindings, and the
//! rows it records.

use forgo_lib_state::{Kind, Machine, Row, Runner, table};

#[derive(Clone, Debug, PartialEq)]
enum Player {
    Stopped,
    Playing { track: u32 },
    Paused { track: u32 },
}

#[derive(Debug)]
enum Button {
    Play,
    Pause,
    Next,
    Stop,
}

#[derive(Debug, PartialEq)]
enum Fx {
    Start(u32),
    Hold,
    Skip,
}

struct Rules;

table! {
    Rules: Player, Button => Fx {
        Player::Stopped, Button::Play => Player::Playing { track: 1 }, Fx::Start(1);
        Player::Playing { track }, Button::Pause => Player::Paused { track: *track }, Fx::Hold;
        Player::Paused { track }, Button::Play => Player::Playing { track: *track }, Fx::Start(*track);
        Player::Playing { track }, Button::Next if *track < 3 => Player::Playing { track: track + 1 }, Fx::Skip;
        Player::Playing { .. }, Button::Next => stay;
        Player::Paused { .. }, Button::Next => stay, Fx::Hold;
        Player::Playing { .. } | Player::Paused { .. }, Button::Stop => Player::Stopped;
    }
}

#[test]
fn rows_do_what_they_say() {
    let mut p = Runner::new(Rules, Player::Stopped);
    assert_eq!(p.collect(&Button::Play), [Fx::Start(1)]);
    assert_eq!(p.collect(&Button::Next), [Fx::Skip]);
    assert_eq!(p.collect(&Button::Next), [Fx::Skip]);
    assert_eq!(p.state(), &Player::Playing { track: 3 });
    // The guard fails: the next row, a stay with no effect.
    assert_eq!(p.collect(&Button::Next), []);
    assert_eq!(p.state(), &Player::Playing { track: 3 });
    assert_eq!(p.collect(&Button::Pause), [Fx::Hold]);
    assert_eq!(p.collect(&Button::Next), [Fx::Hold]);
    assert_eq!(p.collect(&Button::Play), [Fx::Start(3)]);
    assert_eq!(p.collect(&Button::Stop), []);
    assert_eq!(p.state(), &Player::Stopped);
    // No row: unhandled.
    assert!(!Rules.on(&Player::Stopped, &Button::Pause).is_handled());
    assert_eq!(
        Rules.on(&Player::Stopped, &Button::Stop).kind(),
        &Kind::Unhandled
    );
}

#[test]
fn the_table_lists_the_rows_as_written() {
    assert_eq!(Rules::TABLE.len(), 7);
    assert_eq!(
        Rules::TABLE[3],
        Row {
            from: "Player::Playing { track }",
            event: "Button::Next",
            guard: Some("*track < 3"),
            to: Some("Player::Playing { track: track + 1 }"),
            effect: Some("Fx::Skip"),
        }
    );
    assert_eq!(Rules::TABLE[4].to, None);
    assert_eq!(Rules::TABLE[4].effect, None);
    assert_eq!(Rules::TABLE[5].effect, Some("Fx::Hold"));
    assert_eq!(
        Rules::TABLE[6].from,
        "Player::Playing { .. } | Player::Paused { .. }"
    );
}
