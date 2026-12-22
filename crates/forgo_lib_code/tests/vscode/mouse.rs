//! VS Code's tests of selecting words and lines with the mouse
//! ("Editor Controller", `cursor.test.ts`).

use crate::harness::*;
use forgo_lib_code::Command;

fn word_select(t: &mut Ed, line: usize, column: usize, drag: bool) {
    let position = t.at(line, column);
    t.run(Command::WordSelect { position, drag });
}

#[test]
fn issue_832_word_right() {
    let mut t = editor("   /* Just some   more   text a+= 3 +5-3 + 7 */  ");
    t.move_to(1, 1, false);
    for (column, selected) in [
        (1, "   "),
        (2, "   "),
        (3, "   "),
        (4, "   "),
        (5, "   /"),
        (6, "   /*"),
        (7, "   /* "),
        (8, "   /* Just"),
        (9, "   /* Just"),
        (10, "   /* Just"),
        (11, "   /* Just"),
        (12, "   /* Just "),
        (13, "   /* Just some"),
        (14, "   /* Just some"),
        (15, "   /* Just some"),
        (16, "   /* Just some"),
        (17, "   /* Just some "),
        (18, "   /* Just some  "),
        (19, "   /* Just some   "),
        (20, "   /* Just some   more"),
        (21, "   /* Just some   more"),
        (22, "   /* Just some   more"),
        (23, "   /* Just some   more"),
        (24, "   /* Just some   more "),
        (25, "   /* Just some   more  "),
        (26, "   /* Just some   more   "),
        (27, "   /* Just some   more   text"),
        (28, "   /* Just some   more   text"),
        (29, "   /* Just some   more   text"),
        (30, "   /* Just some   more   text"),
        (31, "   /* Just some   more   text "),
        (32, "   /* Just some   more   text a"),
        (33, "   /* Just some   more   text a+"),
        (34, "   /* Just some   more   text a+="),
        (35, "   /* Just some   more   text a+= "),
        (36, "   /* Just some   more   text a+= 3"),
        (37, "   /* Just some   more   text a+= 3 "),
        (38, "   /* Just some   more   text a+= 3 +"),
        (39, "   /* Just some   more   text a+= 3 +5"),
        (40, "   /* Just some   more   text a+= 3 +5-"),
        (41, "   /* Just some   more   text a+= 3 +5-3"),
        (42, "   /* Just some   more   text a+= 3 +5-3 "),
        (43, "   /* Just some   more   text a+= 3 +5-3 +"),
        (44, "   /* Just some   more   text a+= 3 +5-3 + "),
        (45, "   /* Just some   more   text a+= 3 +5-3 + 7"),
        (46, "   /* Just some   more   text a+= 3 +5-3 + 7 "),
        (47, "   /* Just some   more   text a+= 3 +5-3 + 7 *"),
        (48, "   /* Just some   more   text a+= 3 +5-3 + 7 */"),
        (49, "   /* Just some   more   text a+= 3 +5-3 + 7 */ "),
        (50, "   /* Just some   more   text a+= 3 +5-3 + 7 */  "),
    ] {
        word_select(&mut t, 1, column, column != 1);
        let (start, end) = (t.e.selections()[0].start(), t.e.selections()[0].end());
        assert_eq!(t.vs(start), (1, 1), "for {column}");
        assert_eq!(t.vs(end), (1, selected.len() + 1), "for {column}");
    }
}

#[test]
fn issue_33788_wrong_cursor_position_when_double_click_to_select_a_word() {
    let mut t = editor("Just some text");
    word_select(&mut t, 1, 8, false);
    t.assert_cursor(&[sel(1, 6, 1, 10)]);
    word_select(&mut t, 1, 8, true);
    t.assert_cursor(&[sel(1, 6, 1, 10)]);
}

#[test]
fn issue_12887_double_click_highlighting_separating_white_space() {
    let mut t = editor("abc def");
    word_select(&mut t, 1, 5, false);
    t.assert_cursor(&[sel(1, 5, 1, 8)]);
}

#[test]
fn double_click_on_punctuation_should_select_the_character_not_adjacent_space() {
    let mut t = editor("// a b c 1 2 3 ~ ! @ # $ % ^ & * ( ) _ + \\ /");
    for (column, start, end) in [
        (20, 20, 21),
        (22, 22, 23),
        (18, 18, 19),
        (1, 1, 3),
        (2, 1, 3),
        (42, 42, 43),
    ] {
        word_select(&mut t, 1, column, false);
        t.assert_cursor(&[sel(1, start, 1, end)]);
    }
}

#[test]
fn issue_7100_mouse_word_selection_is_strange_when_non_word_character_is_at_the_end_of_line() {
    let mut t = lines(&[
        "before.a",
        "before",
        "hello:",
        "there:",
        "this is strange:",
        "here",
        "it",
        "is",
    ]);
    word_select(&mut t, 3, 7, false);
    t.assert_cursor(&[sel(3, 7, 3, 7)]);
    word_select(&mut t, 4, 7, true);
    t.assert_cursor(&[sel(3, 7, 4, 7)]);
}

#[test]
fn issue_112039_shift_continuing_a_double_click_does_not_remember_its_starting_mode() {
    let mut t = lines(&["just some text", "and another line", "and another one"]);
    word_select(&mut t, 2, 6, false);
    t.move_to(1, 8, true);
    t.assert_cursor(&[sel(2, 12, 1, 6)]);
}

#[test]
fn issue_158236_shift_click_selection_does_not_work_on_line_number_indicator() {
    let mut t = lines(&["just some text", "and another line", "and another one"]);
    t.move_to(3, 5, false);
    let position = t.at(2, 1);
    t.run(Command::LineSelect {
        position,
        drag: true,
    });
    t.assert_cursor(&[sel(3, 5, 2, 1)]);
}
