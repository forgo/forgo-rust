//! VS Code's `cursor.test.ts`, suite "Editor Controller - Cursor", ported
//! (the cases that need word wrap, events, or column selection left out;
//! see tests/README.md).

use crate::harness::*;

const LINE1: &str = "    \tMy First Line\t ";
const LINE2: &str = "\tMy Second Line";
const LINE3: &str = "    Third Line🐶";
const LINE4: &str = "";
const LINE5: &str = "1";

fn run_test() -> Ed {
    editor(&format!("{LINE1}\r\n{LINE2}\n{LINE3}\n{LINE4}\r\n{LINE5}"))
}

#[test]
fn cursor_initialized() {
    run_test().assert_cursor(&[pos(1, 1)]);
}

#[test]
fn absolute_moves() {
    let cases: [(&str, usize, usize, bool, [usize; 4]); 7] = [
        ("no move", 1, 1, false, pos(1, 1)),
        ("move", 1, 2, false, pos(1, 2)),
        ("move in selection mode", 1, 2, true, sel(1, 1, 1, 2)),
        (
            "move beyond line end",
            1,
            25,
            false,
            pos(1, len16(LINE1) + 1),
        ),
        ("move empty line", 4, 20, false, pos(4, 1)),
        ("move one char line", 5, 20, false, pos(5, 2)),
        ("selection down", 2, 1, true, sel(1, 1, 2, 1)),
    ];
    for (name, line, column, select, expected) in cases {
        let mut t = run_test();
        t.move_to(line, column, select);
        assert_eq!(t.cursors(), run_expect(&t, expected), "{name}");
    }
}

fn run_expect(_: &Ed, s: [usize; 4]) -> Vec<String> {
    vec![format!("[{},{} -> {},{}]", s[0], s[1], s[2], s[3])]
}

#[test]
fn move_and_then_select() {
    let mut t = run_test();
    t.move_to(2, 3, false);
    t.assert_cursor(&[pos(2, 3)]);
    t.move_to(2, 15, true);
    t.assert_cursor(&[sel(2, 3, 2, 15)]);
    t.move_to(1, 2, true);
    t.assert_cursor(&[sel(2, 3, 1, 2)]);
}

#[test]
fn move_left_on_top_left_position() {
    let mut t = run_test();
    t.move_left(false);
    t.assert_cursor(&[pos(1, 1)]);
}

#[test]
fn move_left_cases() {
    let cases: [(&str, usize, usize, bool, [usize; 4]); 4] = [
        ("move left", 1, 3, false, pos(1, 2)),
        ("move left with surrogate pair", 3, 17, false, pos(3, 15)),
        ("move left goes to previous row", 2, 1, false, pos(1, 21)),
        ("move left selection", 2, 1, true, sel(2, 1, 1, 21)),
    ];
    for (name, line, column, select, expected) in cases {
        let mut t = run_test();
        t.move_to(line, column, false);
        t.assert_cursor(&[pos(line, column)]);
        t.move_left(select);
        assert_eq!(t.cursors(), run_expect(&t, expected), "{name}");
    }
}

#[test]
fn move_right_cases() {
    let cases: [(&str, usize, usize, bool, [usize; 4]); 5] = [
        (
            "move right on bottom right position",
            5,
            2,
            false,
            pos(5, 2),
        ),
        ("move right", 1, 3, false, pos(1, 4)),
        ("move right with surrogate pair", 3, 15, false, pos(3, 17)),
        ("move right goes to next row", 1, 21, false, pos(2, 1)),
        ("move right selection", 1, 21, true, sel(1, 21, 2, 1)),
    ];
    for (name, line, column, select, expected) in cases {
        let mut t = run_test();
        t.move_to(line, column, false);
        t.assert_cursor(&[pos(line, column)]);
        t.move_right(select);
        assert_eq!(t.cursors(), run_expect(&t, expected), "{name}");
    }
}

#[test]
fn move_down() {
    let mut t = run_test();
    for p in [pos(2, 1), pos(3, 1), pos(4, 1), pos(5, 1), pos(5, 2)] {
        t.move_down(false);
        t.assert_cursor(&[p]);
    }
}

#[test]
fn move_down_with_selection() {
    let mut t = run_test();
    for s in [
        sel(1, 1, 2, 1),
        sel(1, 1, 3, 1),
        sel(1, 1, 4, 1),
        sel(1, 1, 5, 1),
        sel(1, 1, 5, 2),
    ] {
        t.move_down(true);
        t.assert_cursor(&[s]);
    }
}

#[test]
fn move_down_with_tabs() {
    let mut t = run_test();
    t.move_to(1, 5, false);
    t.assert_cursor(&[pos(1, 5)]);
    for p in [pos(2, 2), pos(3, 5), pos(4, 1), pos(5, 2)] {
        t.move_down(false);
        t.assert_cursor(&[p]);
    }
}

#[test]
fn move_up() {
    let mut t = run_test();
    t.move_to(3, 5, false);
    t.assert_cursor(&[pos(3, 5)]);
    t.move_up(false);
    t.assert_cursor(&[pos(2, 2)]);
    t.move_up(false);
    t.assert_cursor(&[pos(1, 5)]);
}

#[test]
fn move_up_with_selection() {
    let mut t = run_test();
    t.move_to(3, 5, false);
    t.move_up(true);
    t.assert_cursor(&[sel(3, 5, 2, 2)]);
    t.move_up(true);
    t.assert_cursor(&[sel(3, 5, 1, 5)]);
}

#[test]
fn move_up_and_down_with_tabs() {
    let mut t = run_test();
    t.move_to(1, 5, false);
    for _ in 0..4 {
        t.move_down(false);
    }
    t.assert_cursor(&[pos(5, 2)]);
    for p in [pos(4, 1), pos(3, 5), pos(2, 2), pos(1, 5)] {
        t.move_up(false);
        t.assert_cursor(&[p]);
    }
}

#[test]
fn move_up_and_down_with_end_of_lines_starting_from_a_long_one() {
    let mut t = run_test();
    t.move_to_end_of_line(false);
    t.assert_cursor(&[pos(1, len16(LINE1) + 1)]);
    t.move_to_end_of_line(false);
    t.assert_cursor(&[pos(1, len16(LINE1) + 1)]);
    for (l, line) in [(2, LINE2), (3, LINE3), (4, LINE4), (5, LINE5)] {
        t.move_down(false);
        t.assert_cursor(&[pos(l, len16(line) + 1)]);
    }
    for _ in 0..4 {
        t.move_up(false);
    }
    t.assert_cursor(&[pos(1, len16(LINE1) + 1)]);
}

#[test]
fn issue_44465_cursor_position_not_correct_when_move() {
    let mut t = run_test();
    t.set_selections(&[sel(1, 5, 1, 5)]);
    // Going once up on the first line remembers the offset visual columns.
    t.move_up(false);
    t.assert_cursor(&[pos(1, 1)]);
    t.move_down(false);
    t.assert_cursor(&[pos(2, 2)]);
    t.move_up(false);
    t.assert_cursor(&[pos(1, 5)]);
    // Going twice up on the first line discards them.
    t.move_up(false);
    t.assert_cursor(&[pos(1, 1)]);
    t.move_up(false);
    t.assert_cursor(&[pos(1, 1)]);
    t.move_down(false);
    t.assert_cursor(&[pos(2, 1)]);
}

#[test]
fn move_to_beginning_of_line() {
    let mut t = run_test();
    t.move_to_beginning_of_line(false);
    t.assert_cursor(&[pos(1, 6)]);
    t.move_to_beginning_of_line(false);
    t.assert_cursor(&[pos(1, 1)]);
}

#[test]
fn move_to_beginning_of_line_cases() {
    let cases: [(&str, usize, bool, [usize; 4], [usize; 4]); 3] = [
        ("from within line", 8, false, pos(1, 6), pos(1, 1)),
        (
            "from whitespace at beginning of line",
            2,
            false,
            pos(1, 6),
            pos(1, 1),
        ),
        (
            "from within line selection",
            8,
            true,
            sel(1, 8, 1, 6),
            sel(1, 8, 1, 1),
        ),
    ];
    for (name, column, select, first, second) in cases {
        let mut t = run_test();
        t.move_to(1, column, false);
        t.move_to_beginning_of_line(select);
        assert_eq!(t.cursors(), run_expect(&t, first), "{name}");
        t.move_to_beginning_of_line(select);
        assert_eq!(t.cursors(), run_expect(&t, second), "{name}");
    }
}

#[test]
fn move_to_beginning_of_line_with_selection_cases() {
    let cases: [(&str, [usize; 4], bool, [usize; 4]); 6] = [
        ("multiline forward", [1, 8, 3, 9], false, pos(3, 5)),
        ("multiline backward", [3, 9, 1, 8], false, pos(1, 6)),
        ("single line forward", [3, 2, 3, 9], false, pos(3, 5)),
        ("single line backward", [3, 9, 3, 2], false, pos(3, 5)),
        (
            "issue #15401: \"End\" key is behaving weird when text is selected part 1",
            [1, 8, 3, 9],
            false,
            pos(3, 5),
        ),
        (
            "issue #17011: Shift+home/end now go to the end of the selection start's line, not the selection's end",
            [1, 8, 3, 9],
            true,
            sel(1, 8, 3, 5),
        ),
    ];
    for (name, [fl, fc, tl, tc], select, expected) in cases {
        let mut t = run_test();
        t.move_to(fl, fc, false);
        t.move_to(tl, tc, true);
        t.move_to_beginning_of_line(select);
        assert_eq!(t.cursors(), run_expect(&t, expected), "{name}");
    }
}

#[test]
fn move_to_end_of_line() {
    let mut t = run_test();
    t.move_to_end_of_line(false);
    t.assert_cursor(&[pos(1, len16(LINE1) + 1)]);
    t.move_to_end_of_line(false);
    t.assert_cursor(&[pos(1, len16(LINE1) + 1)]);
}

#[test]
fn move_to_end_of_line_cases() {
    let end = len16(LINE1) + 1;
    let cases: [(&str, usize, bool, [usize; 4]); 3] = [
        ("from within line", 6, false, pos(1, end)),
        ("from whitespace at end of line", 20, false, pos(1, end)),
        ("from within line selection", 6, true, sel(1, 6, 1, end)),
    ];
    for (name, column, select, expected) in cases {
        let mut t = run_test();
        t.move_to(1, column, false);
        t.move_to_end_of_line(select);
        assert_eq!(t.cursors(), run_expect(&t, expected), "{name}");
        t.move_to_end_of_line(select);
        assert_eq!(t.cursors(), run_expect(&t, expected), "{name}, again");
    }
}

#[test]
fn move_to_end_of_line_with_selection_cases() {
    let cases: [(&str, [usize; 4], [usize; 4]); 5] = [
        ("multiline forward", [1, 1, 3, 9], pos(3, 17)),
        ("multiline backward", [3, 9, 1, 1], pos(1, 21)),
        ("single line forward", [3, 1, 3, 9], pos(3, 17)),
        ("single line backward", [3, 9, 3, 1], pos(3, 17)),
        (
            "issue #15401: \"End\" key is behaving weird when text is selected part 2",
            [1, 1, 3, 9],
            pos(3, 17),
        ),
    ];
    for (name, [fl, fc, tl, tc], expected) in cases {
        let mut t = run_test();
        t.move_to(fl, fc, false);
        t.move_to(tl, tc, true);
        t.move_to_end_of_line(false);
        assert_eq!(t.cursors(), run_expect(&t, expected), "{name}");
    }
}

#[test]
fn move_to_beginning_of_buffer() {
    let mut t = run_test();
    t.move_to_beginning_of_buffer(false);
    t.assert_cursor(&[pos(1, 1)]);
    let cases: [(&str, usize, usize, bool, [usize; 4]); 4] = [
        ("from within first line", 1, 3, false, pos(1, 1)),
        ("from within another line", 3, 3, false, pos(1, 1)),
        (
            "from within first line selection",
            1,
            3,
            true,
            sel(1, 3, 1, 1),
        ),
        (
            "from within another line selection",
            3,
            3,
            true,
            sel(3, 3, 1, 1),
        ),
    ];
    for (name, line, column, select, expected) in cases {
        let mut t = run_test();
        t.move_to(line, column, false);
        t.move_to_beginning_of_buffer(select);
        assert_eq!(t.cursors(), run_expect(&t, expected), "{name}");
    }
}

#[test]
fn move_to_end_of_buffer() {
    let end = len16(LINE5) + 1;
    let mut t = run_test();
    t.move_to_end_of_buffer(false);
    t.assert_cursor(&[pos(5, end)]);
    let cases: [(&str, usize, usize, bool, [usize; 4]); 4] = [
        ("from within last line", 5, 1, false, pos(5, end)),
        ("from within another line", 3, 3, false, pos(5, end)),
        (
            "from within last line selection",
            5,
            1,
            true,
            sel(5, 1, 5, end),
        ),
        (
            "from within another line selection",
            3,
            3,
            true,
            sel(3, 3, 5, end),
        ),
    ];
    for (name, line, column, select, expected) in cases {
        let mut t = run_test();
        t.move_to(line, column, false);
        t.move_to_end_of_buffer(select);
        assert_eq!(t.cursors(), run_expect(&t, expected), "{name}");
    }
}

#[test]
fn select_all() {
    let mut t = run_test();
    t.run(forgo_lib_code::Command::SelectAll);
    t.assert_cursor(&[sel(1, 1, 5, len16(LINE5) + 1)]);
}

/// "saveState & restoreState", with the selections saved and set again.
#[test]
fn save_state_and_restore_state() {
    let mut t = run_test();
    t.move_to(2, 1, true);
    t.assert_cursor(&[sel(1, 1, 2, 1)]);
    let saved = t.e.selections();
    t.move_to(1, 1, false);
    t.assert_cursor(&[pos(1, 1)]);
    t.e.set_selections(&saved);
    t.assert_cursor(&[sel(1, 1, 2, 1)]);
}

#[test]
fn independent_model_edit_1() {
    let mut t = run_test();
    t.move_to(2, 16, true);
    let (from, to) = (t.at(2, 1), t.at(2, 2));
    t.e.replace(from, to, "");
    t.assert_cursor(&[sel(1, 1, 2, 15)]);
}

#[test]
fn grapheme_breaking() {
    let mut t = lines(&[
        "abcabc",
        "a\u{303}a\u{303}a\u{303}a\u{303}a\u{303}a\u{303}",
        "辻\u{E0100}辻\u{E0100}辻\u{E0100}",
        "பு",
    ]);
    t.set_selections(&[sel(2, 1, 2, 1)]);
    t.move_right(false);
    t.assert_cursor(&[pos(2, 3)]);
    t.move_left(false);
    t.assert_cursor(&[pos(2, 1)]);

    t.set_selections(&[sel(3, 1, 3, 1)]);
    t.move_right(false);
    t.assert_cursor(&[pos(3, 4)]);
    t.move_left(false);
    t.assert_cursor(&[pos(3, 1)]);

    t.set_selections(&[sel(4, 1, 4, 1)]);
    t.move_right(false);
    t.assert_cursor(&[pos(4, 3)]);
    t.move_left(false);
    t.assert_cursor(&[pos(4, 1)]);

    t.set_selections(&[sel(1, 3, 1, 3)]);
    t.move_down(false);
    t.assert_cursor(&[pos(2, 5)]);
    t.move_down(false);
    t.assert_cursor(&[pos(3, 4)]);
    t.move_up(false);
    t.assert_cursor(&[pos(2, 5)]);
    t.move_up(false);
    t.assert_cursor(&[pos(1, 3)]);
}

// --------- column selection

use forgo_lib_code::{ColumnMove, Command};

/// VS Code's `CoreNavigationCommands.ColumnSelect` with `position` on line
/// `line`, `mouseColumn` `mouse`, `doColumnSelect` `extend`.
fn column_select(t: &mut Ed, line: usize, mouse: usize, extend: bool) {
    t.run(Command::ColumnSelect {
        line: line - 1,
        column: mouse - 1,
        extend,
    });
}

fn column_move(t: &mut Ed, to: ColumnMove, times: usize) {
    for _ in 0..times {
        t.run(Command::ColumnSelectMove(to));
    }
}

#[test]
fn column_select_1() {
    let mut t = lines(&[
        "\tprivate compute(a:number): boolean {",
        "\t\tif (a + 3 === 0 || a + 5 === 0) {",
        "\t\t\treturn false;",
        "\t\t}",
        "\t}",
    ]);
    t.move_to(1, 7, false);
    t.assert_cursor(&[pos(1, 7)]);
    column_select(&mut t, 4, 15, true);
    t.assert_cursor(&[
        sel(1, 7, 1, 12),
        sel(2, 4, 2, 9),
        sel(3, 3, 3, 6),
        sel(4, 4, 4, 4),
    ]);
}

const GULP: [&str; 7] = [
    "var gulp = require(\"gulp\");",
    "var path = require(\"path\");",
    "var rimraf = require(\"rimraf\");",
    "var isarray = require(\"isarray\");",
    "var merge = require(\"merge-stream\");",
    "var concat = require(\"gulp-concat\");",
    "var newer = require(\"gulp-newer\");",
];

#[test]
fn issue_4905_column_select_is_biased_to_the_right() {
    let mut t = lines(&GULP);
    t.move_to(1, 4, false);
    column_select(&mut t, 4, 1, true);
    t.assert_cursor(&[
        sel(1, 4, 1, 1),
        sel(2, 4, 2, 1),
        sel(3, 4, 3, 1),
        sel(4, 4, 4, 1),
    ]);
}

const PROPERTIES: [&str; 10] = [
    "<property id=\"SomeThing\" key=\"SomeKey\" value=\"000\"/>",
    "<property id=\"SomeThing\" key=\"SomeKey\" value=\"000\"/>",
    "<property id=\"SomeThing\" Key=\"SomeKey\" value=\"000\"/>",
    "<property id=\"SomeThing\" key=\"SomeKey\" value=\"000\"/>",
    "<property id=\"SomeThing\" key=\"SoMEKEy\" value=\"000\"/>",
    "<property id=\"SomeThing\" key=\"SomeKey\" value=\"000\"/>",
    "<property id=\"SomeThing\" key=\"SomeKey\" value=\"000\"/>",
    "<property id=\"SomeThing\" key=\"SomeKey\" valuE=\"000\"/>",
    "<property id=\"SomeThing\" key=\"SomeKey\" value=\"000\"/>",
    "<property id=\"SomeThing\" key=\"SomeKey\" value=\"00X\"/>",
];

#[test]
fn issue_20087_column_select_with_mouse() {
    let mut t = lines(&PROPERTIES);
    t.move_to(10, 10, false);
    t.assert_cursor(&[pos(10, 10)]);
    let expected: Vec<[usize; 4]> = (1..=10).rev().map(|l| sel(l, 10, l, 1)).collect();
    column_select(&mut t, 1, 1, true);
    t.assert_cursor(&expected);
    column_select(&mut t, 1, 1, true);
    t.assert_cursor(&expected);
}

#[test]
fn issue_20087_column_select_with_keyboard() {
    let mut t = lines(&PROPERTIES);
    t.move_to(10, 10, false);
    column_move(&mut t, ColumnMove::Left, 1);
    t.assert_cursor(&[sel(10, 10, 10, 9)]);
    column_move(&mut t, ColumnMove::Left, 1);
    t.assert_cursor(&[sel(10, 10, 10, 8)]);
    column_move(&mut t, ColumnMove::Right, 1);
    t.assert_cursor(&[sel(10, 10, 10, 9)]);
    column_move(&mut t, ColumnMove::Up, 1);
    t.assert_cursor(&[sel(10, 10, 10, 9), sel(9, 10, 9, 9)]);
    column_move(&mut t, ColumnMove::Down, 1);
    t.assert_cursor(&[sel(10, 10, 10, 9)]);
}

#[test]
fn issue_118062_column_selection_cannot_select_first_position_of_a_line() {
    let mut t = lines(&["hello world"]);
    t.move_to(1, 2, false);
    column_move(&mut t, ColumnMove::Left, 1);
    t.assert_cursor(&[sel(1, 2, 1, 1)]);
}

#[test]
fn column_select_with_keyboard() {
    let mut t = lines(&GULP);
    t.move_to(1, 4, false);
    let rows = |ends: [usize; 7], n: usize| {
        (1..=n)
            .map(|l| sel(l, 4, l, ends[l - 1]))
            .collect::<Vec<_>>()
    };
    column_move(&mut t, ColumnMove::Right, 1);
    t.assert_cursor(&[sel(1, 4, 1, 5)]);
    column_move(&mut t, ColumnMove::Down, 1);
    t.assert_cursor(&rows([5; 7], 2));
    column_move(&mut t, ColumnMove::Down, 1);
    t.assert_cursor(&rows([5; 7], 3));
    column_move(&mut t, ColumnMove::Down, 4);
    t.assert_cursor(&rows([5; 7], 7));
    column_move(&mut t, ColumnMove::Right, 1);
    t.assert_cursor(&rows([6; 7], 7));
    column_move(&mut t, ColumnMove::Right, 10);
    t.assert_cursor(&rows([16; 7], 7));
    column_move(&mut t, ColumnMove::Right, 10);
    t.assert_cursor(&rows([26; 7], 7));
    // Reaching the ends of lines 1 and 2.
    column_move(&mut t, ColumnMove::Right, 2);
    t.assert_cursor(&rows([28; 7], 7));
    // Of line 3.
    column_move(&mut t, ColumnMove::Right, 4);
    t.assert_cursor(&rows([28, 28, 32, 32, 32, 32, 32], 7));
    // Of line 4.
    column_move(&mut t, ColumnMove::Right, 2);
    t.assert_cursor(&rows([28, 28, 32, 34, 34, 34, 34], 7));
    // Of line 7.
    column_move(&mut t, ColumnMove::Right, 1);
    t.assert_cursor(&rows([28, 28, 32, 34, 35, 35, 35], 7));
    // Of lines 5 and 6.
    column_move(&mut t, ColumnMove::Right, 3);
    t.assert_cursor(&rows([28, 28, 32, 34, 37, 37, 35], 7));
    // Nowhere further, even insisting.
    column_move(&mut t, ColumnMove::Right, 1);
    t.assert_cursor(&rows([28, 28, 32, 34, 37, 37, 35], 7));
    column_move(&mut t, ColumnMove::Right, 4);
    t.assert_cursor(&rows([28, 28, 32, 34, 37, 37, 35], 7));
    // Back easily.
    column_move(&mut t, ColumnMove::Left, 1);
    t.assert_cursor(&rows([28, 28, 32, 34, 36, 36, 35], 7));
}
