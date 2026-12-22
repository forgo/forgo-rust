//! VS Code's `moveLinesCommand.test.ts`, "Editor Contrib - Move Lines
//! Command" (`MoveLinesUp`, `MoveLinesDown`), and the case of its
//! indentation suites with no indentation rules. Left out: the 5 cases
//! that re-indent by a language's rules (step 3e).

use crate::harness::*;
use forgo_lib_code::Command;

#[test]
fn move_first_up_last_down_disabled() {
    check(
        Command::MoveLinesUp,
        &["first", "second line", "third line", "fourth line", "fifth"],
        sel(1, 1, 1, 1),
        &["first", "second line", "third line", "fourth line", "fifth"],
        sel(1, 1, 1, 1),
    );
    check(
        Command::MoveLinesDown,
        &["first", "second line", "third line", "fourth line", "fifth"],
        sel(5, 1, 5, 1),
        &["first", "second line", "third line", "fourth line", "fifth"],
        sel(5, 1, 5, 1),
    );
}

#[test]
fn move_first_line_down() {
    check(
        Command::MoveLinesDown,
        &["first", "second line", "third line", "fourth line", "fifth"],
        sel(1, 4, 1, 1),
        &["second line", "first", "third line", "fourth line", "fifth"],
        sel(2, 4, 2, 1),
    );
}

#[test]
fn move_2nd_line_up() {
    check(
        Command::MoveLinesUp,
        &["first", "second line", "third line", "fourth line", "fifth"],
        sel(2, 1, 2, 1),
        &["second line", "first", "third line", "fourth line", "fifth"],
        sel(1, 1, 1, 1),
    );
}

#[test]
fn issue_1322a_move_2nd_line_up() {
    check(
        Command::MoveLinesUp,
        &["first", "second line", "third line", "fourth line", "fifth"],
        sel(2, 12, 2, 12),
        &["second line", "first", "third line", "fourth line", "fifth"],
        sel(1, 12, 1, 12),
    );
}

#[test]
fn issue_1322b_move_last_line_up() {
    check(
        Command::MoveLinesUp,
        &["first", "second line", "third line", "fourth line", "fifth"],
        sel(5, 6, 5, 6),
        &["first", "second line", "third line", "fifth", "fourth line"],
        sel(4, 6, 4, 6),
    );
}

#[test]
fn issue_1322c_move_last_line_selected_up() {
    check(
        Command::MoveLinesUp,
        &["first", "second line", "third line", "fourth line", "fifth"],
        sel(5, 6, 5, 1),
        &["first", "second line", "third line", "fifth", "fourth line"],
        sel(4, 6, 4, 1),
    );
}

#[test]
fn move_last_line_up() {
    check(
        Command::MoveLinesUp,
        &["first", "second line", "third line", "fourth line", "fifth"],
        sel(5, 1, 5, 1),
        &["first", "second line", "third line", "fifth", "fourth line"],
        sel(4, 1, 4, 1),
    );
}

#[test]
fn move_4th_line_down() {
    check(
        Command::MoveLinesDown,
        &["first", "second line", "third line", "fourth line", "fifth"],
        sel(4, 1, 4, 1),
        &["first", "second line", "third line", "fifth", "fourth line"],
        sel(5, 1, 5, 1),
    );
}

#[test]
fn move_multiple_lines_down() {
    check(
        Command::MoveLinesDown,
        &["first", "second line", "third line", "fourth line", "fifth"],
        sel(4, 4, 2, 2),
        &["first", "fifth", "second line", "third line", "fourth line"],
        sel(5, 4, 3, 2),
    );
}

#[test]
fn invisible_selection_is_ignored() {
    check(
        Command::MoveLinesDown,
        &["first", "second line", "third line", "fourth line", "fifth"],
        sel(2, 1, 1, 1),
        &["second line", "first", "third line", "fourth line", "fifth"],
        sel(3, 1, 2, 1),
    );
}

#[test]
fn move_line_should_still_work_as_before_if_there_is_no_indentation_rules() {
    check(
        Command::MoveLinesUp,
        &[
            "if (true) {",
            "    var task = new Task(() => {",
            "        var work = 1234;",
            "    });",
            "}",
        ],
        sel(3, 1, 3, 1),
        &[
            "if (true) {",
            "        var work = 1234;",
            "    var task = new Task(() => {",
            "    });",
            "}",
        ],
        sel(2, 1, 2, 1),
    );
}
