//! VS Code's `sortLinesCommand.test.ts`, "Editor Contrib - Sort Lines
//! Command" (`SortLinesAscending`, `SortLinesDescending`). Left out: "no op
//! unless at least two lines selected 1" runs VS Code's command on a
//! selection of one line, which the action (ours) turns into the whole
//! text ("applies to whole document" in `lines.rs`).

use crate::harness::*;
use forgo_lib_code::Command;

#[test]
fn no_op_unless_at_least_two_lines_selected_2() {
    check(
        Command::SortLinesAscending,
        &["first", "second line", "third line", "fourth line", "fifth"],
        sel(1, 3, 2, 1),
        &["first", "second line", "third line", "fourth line", "fifth"],
        sel(1, 3, 2, 1),
    );
}

#[test]
fn sorting_two_lines_ascending() {
    check(
        Command::SortLinesAscending,
        &["first", "second line", "third line", "fourth line", "fifth"],
        sel(3, 3, 4, 2),
        &["first", "second line", "fourth line", "third line", "fifth"],
        sel(3, 3, 4, 1),
    );
}

#[test]
fn sorting_first_4_lines_ascending() {
    check(
        Command::SortLinesAscending,
        &["first", "second line", "third line", "fourth line", "fifth"],
        sel(1, 1, 5, 1),
        &["first", "fourth line", "second line", "third line", "fifth"],
        sel(1, 1, 5, 1),
    );
}

#[test]
fn sorting_all_lines_ascending() {
    check(
        Command::SortLinesAscending,
        &["first", "second line", "third line", "fourth line", "fifth"],
        sel(1, 1, 5, 6),
        &["fifth", "first", "fourth line", "second line", "third line"],
        sel(1, 1, 5, 11),
    );
}

#[test]
fn sorting_first_4_lines_descending() {
    check(
        Command::SortLinesDescending,
        &["first", "second line", "third line", "fourth line", "fifth"],
        sel(1, 1, 5, 1),
        &["third line", "second line", "fourth line", "first", "fifth"],
        sel(1, 1, 5, 1),
    );
}

#[test]
fn sorting_all_lines_descending() {
    check(
        Command::SortLinesDescending,
        &["first", "second line", "third line", "fourth line", "fifth"],
        sel(1, 1, 5, 6),
        &["third line", "second line", "fourth line", "first", "fifth"],
        sel(1, 1, 5, 6),
    );
}
