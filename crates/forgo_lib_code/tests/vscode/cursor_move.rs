//! VS Code's `cursorMoveCommand.test.ts`, suites "Cursor move command test"
//! and "Cursor move by blankline test", ported. The viewport cases take the
//! lines on screen as the command's argument, where VS Code's test stubs
//! `getCompletelyVisibleViewRange`; the "foldedLine unit" suite needs
//! folded lines and is left out.

use crate::harness::*;
use forgo_lib_code::{Command, Direction, Unit};

const TEXT: &str = "    \tMy First Line\t \n\tMy Second Line\n    Third Line🐶\n\n1";

fn execute_test() -> Ed {
    editor(TEXT)
}

impl Ed {
    fn mv(&mut self, to: Direction, by: Unit, value: usize, select: bool) {
        self.mv_visible(to, by, value, select, (0, usize::MAX));
    }

    /// The viewport moves, with VS Code's `Range(first, 1, last, 1)` on
    /// screen.
    fn mv_visible(
        &mut self,
        to: Direction,
        by: Unit,
        value: usize,
        select: bool,
        (first, last): (usize, usize),
    ) {
        self.run(Command::CursorMove {
            to,
            by,
            value,
            select,
            visible: (first.saturating_sub(1), last.saturating_sub(1)),
        });
    }

    /// VS Code's `cursorEqual`: the head, and the anchor (the head's place
    /// when not given).
    #[track_caller]
    fn cursor_equal(&self, line: usize, column: usize, anchor: Option<(usize, usize)>) {
        let (al, ac) = anchor.unwrap_or((line, column));
        self.assert_cursor(&[sel(al, ac, line, column)]);
    }
}

fn left(t: &mut Ed, value: usize, half: bool) {
    let by = if half { Unit::HalfLine } else { Unit::Default };
    t.mv(Direction::Left, by, value, false);
}

fn right(t: &mut Ed, value: usize, half: bool) {
    let by = if half { Unit::HalfLine } else { Unit::Default };
    t.mv(Direction::Right, by, value, false);
}

#[test]
fn move_left_and_right() {
    let cases: [(&str, (usize, usize), bool, usize, bool, (usize, usize)); 8] = [
        (
            "move left should move to left character",
            (1, 8),
            true,
            1,
            false,
            (1, 7),
        ),
        (
            "move left should move to left by n characters",
            (1, 8),
            true,
            3,
            false,
            (1, 5),
        ),
        (
            "move left should move to left by half line",
            (1, 8),
            true,
            1,
            true,
            (1, 1),
        ),
        (
            "move left moves to previous line",
            (2, 3),
            true,
            10,
            false,
            (1, 21),
        ),
        (
            "move right should move to right character",
            (1, 5),
            false,
            1,
            false,
            (1, 6),
        ),
        (
            "move right should move to right by n characters",
            (1, 2),
            false,
            6,
            false,
            (1, 8),
        ),
        (
            "move right should move to right by half line",
            (1, 4),
            false,
            1,
            true,
            (1, 14),
        ),
        (
            "move right moves to next line",
            (1, 8),
            false,
            100,
            false,
            (2, 1),
        ),
    ];
    for (name, (l, c), to_left, value, half, (el, ec)) in cases {
        let mut t = execute_test();
        t.move_to(l, c, false);
        if to_left {
            left(&mut t, value, half);
        } else {
            right(&mut t, value, half);
        }
        assert_eq!(t.cursors(), [format!("[{el},{ec} -> {el},{ec}]")], "{name}");
    }
}

#[test]
fn move_within_the_line() {
    use Direction::*;
    let cases: [(&str, Option<(usize, usize)>, Direction, (usize, usize)); 14] = [
        (
            "first character of line from middle",
            Some((1, 8)),
            LineStart,
            (1, 1),
        ),
        (
            "first character of line from first non white space character",
            Some((1, 6)),
            LineStart,
            (1, 1),
        ),
        (
            "first character of line from first character",
            Some((1, 1)),
            LineStart,
            (1, 1),
        ),
        (
            "first non white space character of line from middle",
            Some((1, 8)),
            LineFirstNonBlank,
            (1, 6),
        ),
        (
            "first non white space character of line from first non white space character",
            Some((1, 6)),
            LineFirstNonBlank,
            (1, 6),
        ),
        (
            "first non white space character of line from first character",
            Some((1, 1)),
            LineFirstNonBlank,
            (1, 6),
        ),
        ("end of line from middle", Some((1, 8)), LineEnd, (1, 21)),
        (
            "end of line from last non white space character",
            Some((1, 19)),
            LineEnd,
            (1, 21),
        ),
        ("end of line from line end", Some((1, 21)), LineEnd, (1, 21)),
        (
            "last non white space character from middle",
            Some((1, 8)),
            LineLastNonBlank,
            (1, 19),
        ),
        (
            "last non white space character from last non white space character",
            Some((1, 19)),
            LineLastNonBlank,
            (1, 19),
        ),
        (
            "last non white space character from line end",
            Some((1, 21)),
            LineLastNonBlank,
            (1, 19),
        ),
        (
            "center of line not from center",
            Some((1, 8)),
            LineCenter,
            (1, 11),
        ),
        (
            "center of line from center",
            Some((1, 11)),
            LineCenter,
            (1, 11),
        ),
    ];
    for (name, from, to, (el, ec)) in cases {
        let mut t = execute_test();
        if let Some((l, c)) = from {
            t.move_to(l, c, false);
        }
        t.mv(to, Unit::Default, 1, false);
        assert_eq!(
            t.cursors(),
            [format!("[{el},{ec} -> {el},{ec}]")],
            "move to {name}"
        );
    }
}

#[test]
fn move_to_center_of_line_from_start_and_end() {
    let mut t = execute_test();
    t.mv(Direction::LineStart, Unit::Default, 1, false);
    t.mv(Direction::LineCenter, Unit::Default, 1, false);
    t.cursor_equal(1, 11, None);
    let mut t = execute_test();
    t.mv(Direction::LineEnd, Unit::Default, 1, false);
    t.mv(Direction::LineCenter, Unit::Default, 1, false);
    t.cursor_equal(1, 11, None);
}

/// "move up by cursor move command" (by wrapped lines, the same as by
/// lines here: none wrap).
#[test]
fn move_up_by_cursor_move_command() {
    let mut t = execute_test();
    t.move_to(3, 5, false);
    t.cursor_equal(3, 5, None);
    t.mv(Direction::Up, Unit::Default, 2, false);
    t.cursor_equal(1, 5, None);
    t.mv(Direction::Up, Unit::Default, 1, false);
    t.cursor_equal(1, 1, None);
}

#[test]
fn move_up_by_model_line_cursor_move_command() {
    let mut t = execute_test();
    t.move_to(3, 5, false);
    t.mv(Direction::Up, Unit::Default, 2, false);
    t.cursor_equal(1, 5, None);
    t.mv(Direction::Up, Unit::Default, 1, false);
    t.cursor_equal(1, 1, None);
}

#[test]
fn move_down_by_model_line_cursor_move_command() {
    let mut t = execute_test();
    t.move_to(3, 5, false);
    t.mv(Direction::Down, Unit::Default, 2, false);
    t.cursor_equal(5, 2, None);
    t.mv(Direction::Down, Unit::Default, 1, false);
    t.cursor_equal(5, 2, None);
}

#[test]
fn move_up_with_selection_by_cursor_move_command() {
    let mut t = execute_test();
    t.move_to(3, 5, false);
    t.mv(Direction::Up, Unit::Default, 1, true);
    t.cursor_equal(2, 2, Some((3, 5)));
    t.mv(Direction::Up, Unit::Default, 1, true);
    t.cursor_equal(1, 5, Some((3, 5)));
}

#[test]
fn move_up_and_down_with_tabs_by_cursor_move_command() {
    let mut t = execute_test();
    t.move_to(1, 5, false);
    t.mv(Direction::Down, Unit::Default, 4, false);
    t.cursor_equal(5, 2, None);
    for (l, c) in [(4, 1), (3, 5), (2, 2), (1, 5)] {
        t.mv(Direction::Up, Unit::Default, 1, false);
        t.cursor_equal(l, c, None);
    }
}

#[test]
fn move_up_and_down_with_end_of_lines_starting_from_a_long_one_by_cursor_move_command() {
    let mut t = execute_test();
    t.move_to_end_of_line(false);
    t.cursor_equal(1, 21, None);
    t.move_to_end_of_line(false);
    t.cursor_equal(1, 21, None);
    t.mv(Direction::Down, Unit::Default, 2, false);
    t.cursor_equal(3, 17, None);
    t.mv(Direction::Down, Unit::Default, 1, false);
    t.cursor_equal(4, 1, None);
    t.mv(Direction::Down, Unit::Default, 1, false);
    t.cursor_equal(5, 2, None);
    t.mv(Direction::Up, Unit::Default, 4, false);
    t.cursor_equal(1, 21, None);
}

#[test]
fn move_to_the_viewport() {
    use Direction::*;
    let cases: [(
        &str,
        (usize, usize),
        (usize, usize),
        Direction,
        usize,
        (usize, usize),
    ); 9] = [
        (
            "view top line moves to first visible line if it is first line",
            (1, 10),
            (2, 2),
            ViewportTop,
            1,
            (1, 6),
        ),
        (
            "view top line moves to top visible line when first line is not visible",
            (2, 10),
            (4, 1),
            ViewportTop,
            1,
            (2, 2),
        ),
        (
            "view top line moves to nth line from top",
            (1, 10),
            (4, 1),
            ViewportTop,
            3,
            (3, 5),
        ),
        (
            "view top line moves to last line if n is greater than last visible line number",
            (1, 3),
            (2, 2),
            ViewportTop,
            4,
            (3, 5),
        ),
        (
            "view center line moves to the center line",
            (3, 3),
            (2, 2),
            ViewportCenter,
            1,
            (3, 5),
        ),
        (
            "view bottom line moves to last visible line if it is last line",
            (1, 5),
            (2, 2),
            ViewportBottom,
            1,
            (5, 1),
        ),
        (
            "view bottom line moves to last visible line when last line is not visible",
            (2, 3),
            (2, 2),
            ViewportBottom,
            1,
            (3, 5),
        ),
        (
            "view bottom line moves to nth line from bottom",
            (1, 5),
            (4, 1),
            ViewportBottom,
            3,
            (3, 5),
        ),
        (
            "view bottom line moves to first line if n is lesser than first visible line number",
            (2, 5),
            (4, 1),
            ViewportBottom,
            5,
            (2, 2),
        ),
    ];
    for (name, visible, (l, c), to, value, (el, ec)) in cases {
        let mut t = execute_test();
        t.move_to(l, c, false);
        t.mv_visible(to, Unit::Default, value, false, visible);
        assert_eq!(
            t.cursors(),
            [format!("[{el},{ec} -> {el},{ec}]")],
            "move to {name}"
        );
    }
}

const BLANK_LINES: &str =
    "    \tMy First Line\t \n\tMy Second Line\n    Third Line🐶\n\n1\n2\n3\n\n         \na\nb";

/// "Cursor move by blankline test".
#[test]
fn move_by_blank_lines() {
    use Direction::*;
    let cases: [(&str, (usize, usize), Direction, bool, [usize; 4]); 8] = [
        (
            "move down should move to start of next blank line",
            (1, 1),
            NextBlankLine,
            false,
            pos(4, 1),
        ),
        (
            "move up should move to start of previous blank line",
            (7, 1),
            PrevBlankLine,
            false,
            pos(4, 1),
        ),
        (
            "move down should skip over whitespace if already on blank line",
            (8, 1),
            NextBlankLine,
            false,
            pos(11, 1),
        ),
        (
            "move up should skip over whitespace if already on blank line",
            (9, 1),
            PrevBlankLine,
            false,
            pos(4, 1),
        ),
        (
            "move up should go to first column of first line if not empty",
            (2, 1),
            PrevBlankLine,
            false,
            pos(1, 1),
        ),
        (
            "move down should go to first column of last line if not empty",
            (10, 1),
            NextBlankLine,
            false,
            pos(11, 1),
        ),
        (
            "select down should select to start of next blank line",
            (1, 1),
            NextBlankLine,
            true,
            sel(1, 1, 4, 1),
        ),
        (
            "select up should select to start of previous blank line",
            (7, 1),
            PrevBlankLine,
            true,
            sel(7, 1, 4, 1),
        ),
    ];
    for (name, (l, c), to, select, expected) in cases {
        let mut t = editor(BLANK_LINES);
        t.move_to(l, c, false);
        t.mv(to, Unit::Default, 1, select);
        let [al, ac, hl, hc] = expected;
        assert_eq!(t.cursors(), [format!("[{al},{ac} -> {hl},{hc}]")], "{name}");
    }
}

// "Cursor move command - foldedLine unit": lines counted as they show.

/// Lines hidden (VS Code's, from 1), a caret at the start of line `from`,
/// then each move and the line it goes to.
#[track_caller]
fn folded(hidden: &[(usize, usize)], from: usize, moves: &[(Direction, usize, usize)]) {
    let mut t = lines(&["line1", "line2", "line3", "line4", "line5"]);
    t.e.set_hidden(hidden.iter().map(|&(a, b)| (a - 1, b - 1)).collect());
    t.move_to(from, 1, false);
    for &(to, value, line) in moves {
        t.run(Command::CursorMove {
            to,
            by: Unit::Default,
            value,
            select: false,
            visible: (0, 4),
        });
        assert_eq!(t.vs(t.e.selections()[0].head).0, line);
    }
}

#[test]
fn move_down_by_folded_line_skips_a_fold_below_the_cursor() {
    folded(
        &[(4, 4)],
        2,
        &[(Direction::Down, 1, 3), (Direction::Down, 1, 5)],
    );
}

#[test]
fn move_up_by_folded_line_skips_a_fold_above_the_cursor() {
    folded(
        &[(3, 3)],
        4,
        &[(Direction::Up, 1, 2), (Direction::Up, 1, 1)],
    );
}

#[test]
fn move_down_by_folded_line_with_count_treats_each_fold_as_one_step() {
    folded(&[(3, 3)], 1, &[(Direction::Down, 3, 5)]);
}

#[test]
fn move_down_by_folded_line_skips_a_multi_line_fold_as_one_step() {
    folded(&[(2, 4)], 1, &[(Direction::Down, 1, 5)]);
}

#[test]
fn move_down_by_folded_line_at_last_line_stays_at_last_line() {
    folded(&[], 5, &[(Direction::Down, 1, 5)]);
}

#[test]
fn move_up_by_folded_line_at_first_line_stays_at_first_line() {
    folded(&[], 1, &[(Direction::Up, 1, 1)]);
}

#[test]
fn move_down_by_folded_line_with_count_clamps_to_last_visible_line_after_fold() {
    folded(&[(2, 4)], 1, &[(Direction::Down, 2, 5)]);
}

#[test]
fn move_up_by_folded_line_with_count_clamps_to_first_visible_line_before_fold() {
    folded(&[(2, 4)], 5, &[(Direction::Up, 2, 1)]);
}
