//! VS Code's `copyLinesCommand.test.ts`: "Editor Contrib - Copy Lines
//! Command" (`CopyLinesUp`, `CopyLinesDown`) and "Editor Contrib -
//! Duplicate Selection" (`DuplicateSelection`).

use crate::harness::*;
use forgo_lib_code::Command;

#[test]
fn copy_first_line_down() {
    check(
        Command::CopyLinesDown,
        &["first", "second line", "third line", "fourth line", "fifth"],
        sel(1, 3, 1, 1),
        &[
            "first",
            "first",
            "second line",
            "third line",
            "fourth line",
            "fifth",
        ],
        sel(2, 3, 2, 1),
    );
}

#[test]
fn copy_first_line_up() {
    check(
        Command::CopyLinesUp,
        &["first", "second line", "third line", "fourth line", "fifth"],
        sel(1, 3, 1, 1),
        &[
            "first",
            "first",
            "second line",
            "third line",
            "fourth line",
            "fifth",
        ],
        sel(1, 3, 1, 1),
    );
}

#[test]
fn copy_last_line_down() {
    check(
        Command::CopyLinesDown,
        &["first", "second line", "third line", "fourth line", "fifth"],
        sel(5, 3, 5, 1),
        &[
            "first",
            "second line",
            "third line",
            "fourth line",
            "fifth",
            "fifth",
        ],
        sel(6, 3, 6, 1),
    );
}

#[test]
fn copy_last_line_up() {
    check(
        Command::CopyLinesUp,
        &["first", "second line", "third line", "fourth line", "fifth"],
        sel(5, 3, 5, 1),
        &[
            "first",
            "second line",
            "third line",
            "fourth line",
            "fifth",
            "fifth",
        ],
        sel(5, 3, 5, 1),
    );
}

#[test]
fn issue_1322_copy_line_up() {
    check(
        Command::CopyLinesUp,
        &["first", "second line", "third line", "fourth line", "fifth"],
        sel(3, 11, 3, 11),
        &[
            "first",
            "second line",
            "third line",
            "third line",
            "fourth line",
            "fifth",
        ],
        sel(3, 11, 3, 11),
    );
}

#[test]
fn issue_1322_copy_last_line_up() {
    check(
        Command::CopyLinesUp,
        &["first", "second line", "third line", "fourth line", "fifth"],
        sel(5, 6, 5, 6),
        &[
            "first",
            "second line",
            "third line",
            "fourth line",
            "fifth",
            "fifth",
        ],
        sel(5, 6, 5, 6),
    );
}

#[test]
fn copy_many_lines_up() {
    check(
        Command::CopyLinesUp,
        &["first", "second line", "third line", "fourth line", "fifth"],
        sel(4, 3, 2, 1),
        &[
            "first",
            "second line",
            "third line",
            "fourth line",
            "second line",
            "third line",
            "fourth line",
            "fifth",
        ],
        sel(4, 3, 2, 1),
    );
}

#[test]
fn ignore_empty_selection() {
    check(
        Command::CopyLinesUp,
        &["first", "second line", "third line", "fourth line", "fifth"],
        sel(2, 1, 1, 1),
        &[
            "first",
            "first",
            "second line",
            "third line",
            "fourth line",
            "fifth",
        ],
        sel(2, 1, 1, 1),
    );
}

/// VS Code's `testDuplicateSelectionAction`.
#[track_caller]
fn duplicate(lines: &[&str], selections: &[[usize; 4]], expected: &[&str], after: &[[usize; 4]]) {
    let mut t = editor(&lines.join("\n"));
    t.set_selections(selections);
    t.run(Command::DuplicateSelection);
    assert_eq!(t.value(), expected.join("\n"));
    t.assert_cursor(after);
}

const TEXT: [&str; 5] = ["first", "second line", "third line", "fourth line", "fifth"];

#[test]
fn empty_selection() {
    duplicate(
        &TEXT,
        &[sel(2, 2, 2, 2), sel(3, 2, 3, 2)],
        &[
            "first",
            "second line",
            "second line",
            "third line",
            "third line",
            "fourth line",
            "fifth",
        ],
        &[sel(3, 2, 3, 2), sel(5, 2, 5, 2)],
    );
}

#[test]
fn with_selection() {
    duplicate(
        &TEXT,
        &[sel(2, 1, 2, 4), sel(3, 1, 3, 4)],
        &[
            "first",
            "secsecond line",
            "thithird line",
            "fourth line",
            "fifth",
        ],
        &[sel(2, 4, 2, 7), sel(3, 4, 3, 7)],
    );
}
