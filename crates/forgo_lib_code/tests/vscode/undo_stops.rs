//! VS Code's `cursor.test.ts`, suite "Undo stops", ported (10 of 11: the
//! case that changes the text's line breaks needs an EOL change, which the
//! editor doesn't have).

use crate::harness::*;
use forgo_lib_code::Options;

fn two_lines() -> Ed {
    lines(&["A  line", "Another line"])
}

#[test]
fn there_is_an_undo_stop_between_typing_and_deleting() {
    for (name, left, expected_line, expected) in [
        (
            "there is an undo stop between typing and deleting left",
            true,
            "A fir line",
            sel(1, 6, 1, 6),
        ),
        (
            "there is an undo stop between typing and deleting right",
            false,
            "A firstine",
            sel(1, 8, 1, 8),
        ),
    ] {
        let mut t = two_lines();
        t.set_selections(&[sel(1, 3, 1, 3)]);
        t.type_text("first");
        assert_eq!(t.line(1), "A first line", "{name}");
        t.assert_cursor(&[sel(1, 8, 1, 8)]);
        for _ in 0..2 {
            if left {
                t.delete_left();
            } else {
                t.delete_right();
            }
        }
        assert_eq!(t.line(1), expected_line, "{name}");
        t.assert_cursor(&[expected]);
        t.undo();
        assert_eq!(t.line(1), "A first line", "{name}");
        t.assert_cursor(&[sel(1, 8, 1, 8)]);
        t.undo();
        assert_eq!(t.line(1), "A  line", "{name}");
        t.assert_cursor(&[sel(1, 3, 1, 3)]);
    }
}

#[test]
fn there_is_an_undo_stop_between_deleting_left_and_typing() {
    let mut t = two_lines();
    t.set_selections(&[sel(2, 8, 2, 8)]);
    for _ in 0..7 {
        t.delete_left();
    }
    assert_eq!(t.line(2), " line");
    t.assert_cursor(&[sel(2, 1, 2, 1)]);
    t.type_text("Second");
    assert_eq!(t.line(2), "Second line");
    t.assert_cursor(&[sel(2, 7, 2, 7)]);
    t.undo();
    assert_eq!(t.line(2), " line");
    t.assert_cursor(&[sel(2, 1, 2, 1)]);
    t.undo();
    assert_eq!(t.line(2), "Another line");
    t.assert_cursor(&[sel(2, 8, 2, 8)]);
}

#[test]
fn there_is_an_undo_stop_between_deleting_left_and_deleting_right() {
    let mut t = two_lines();
    t.set_selections(&[sel(2, 8, 2, 8)]);
    for _ in 0..7 {
        t.delete_left();
    }
    assert_eq!(t.line(2), " line");
    for _ in 0..5 {
        t.delete_right();
    }
    assert_eq!(t.line(2), "");
    t.assert_cursor(&[sel(2, 1, 2, 1)]);
    t.undo();
    assert_eq!(t.line(2), " line");
    t.assert_cursor(&[sel(2, 1, 2, 1)]);
    t.undo();
    assert_eq!(t.line(2), "Another line");
    t.assert_cursor(&[sel(2, 8, 2, 8)]);
}

#[test]
fn there_is_an_undo_stop_between_deleting_right_and_typing() {
    let mut t = two_lines();
    t.set_selections(&[sel(2, 9, 2, 9)]);
    for _ in 0..4 {
        t.delete_right();
    }
    assert_eq!(t.line(2), "Another ");
    t.assert_cursor(&[sel(2, 9, 2, 9)]);
    t.type_text("text");
    assert_eq!(t.line(2), "Another text");
    t.assert_cursor(&[sel(2, 13, 2, 13)]);
    t.undo();
    assert_eq!(t.line(2), "Another ");
    t.assert_cursor(&[sel(2, 9, 2, 9)]);
    t.undo();
    assert_eq!(t.line(2), "Another line");
    t.assert_cursor(&[sel(2, 9, 2, 9)]);
}

#[test]
fn there_is_an_undo_stop_between_deleting_right_and_deleting_left() {
    let mut t = two_lines();
    t.set_selections(&[sel(2, 9, 2, 9)]);
    for _ in 0..4 {
        t.delete_right();
    }
    assert_eq!(t.line(2), "Another ");
    for _ in 0..6 {
        t.delete_left();
    }
    assert_eq!(t.line(2), "An");
    t.assert_cursor(&[sel(2, 3, 2, 3)]);
    t.undo();
    assert_eq!(t.line(2), "Another ");
    t.assert_cursor(&[sel(2, 9, 2, 9)]);
    t.undo();
    assert_eq!(t.line(2), "Another line");
    t.assert_cursor(&[sel(2, 9, 2, 9)]);
}

#[test]
fn inserts_undo_stop_when_typing_space() {
    let mut t = two_lines();
    t.set_selections(&[sel(1, 3, 1, 3)]);
    t.type_text("first and interesting");
    assert_eq!(t.line(1), "A first and interesting line");
    t.assert_cursor(&[sel(1, 24, 1, 24)]);
    t.undo();
    assert_eq!(t.line(1), "A first and line");
    t.assert_cursor(&[sel(1, 12, 1, 12)]);
    t.undo();
    assert_eq!(t.line(1), "A first line");
    t.assert_cursor(&[sel(1, 8, 1, 8)]);
    t.undo();
    assert_eq!(t.line(1), "A  line");
    t.assert_cursor(&[sel(1, 3, 1, 3)]);
}

#[test]
fn issue_93585_undo_multi_cursor_edit_corrupts_document() {
    let mut t = lines(&["hello world", "hello world"]);
    t.set_selections(&[sel(2, 7, 2, 12), sel(1, 7, 1, 12)]);
    t.type_text("no");
    assert_eq!(t.value(), "hello no\nhello no");
    t.undo();
    assert_eq!(t.value(), "hello world\nhello world");
}

fn tabs() -> Ed {
    with_options(
        "",
        Options {
            insert_spaces: false,
            ..Options::default()
        },
    )
}

#[test]
fn there_is_a_single_undo_stop_for_consecutive_whitespaces() {
    let mut t = tabs();
    for s in ["a", "b", " ", " ", "c", "d"] {
        t.type_text(s);
    }
    assert_eq!(t.value(), "ab  cd");
    t.undo();
    assert_eq!(t.value(), "ab  ");
    t.undo();
    assert_eq!(t.value(), "ab");
    t.undo();
    assert_eq!(t.value(), "");
}

#[test]
fn there_is_no_undo_stop_after_a_single_whitespace() {
    let mut t = tabs();
    for s in ["a", "b", " ", "c", "d"] {
        t.type_text(s);
    }
    assert_eq!(t.value(), "ab cd");
    t.undo();
    assert_eq!(t.value(), "ab");
    t.undo();
    assert_eq!(t.value(), "");
}
