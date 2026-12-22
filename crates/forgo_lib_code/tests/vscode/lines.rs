//! VS Code's `linesOperations.test.ts`, "Editor Contrib - Line Operations":
//! deleting to a line's start or end (`DeleteAllLeft`, `DeleteAllRight`),
//! joining lines (`JoinLines`), transposing (`Transpose`), inserting lines
//! (`InsertLineBefore`, `InsertLineAfter`), indenting (`IndentLines`) and
//! deleting lines (`DeleteLines`), sorting (`SortLinesAscending`,
//! `SortLinesDescending`), removing duplicates (`DeleteDuplicateLines`),
//! reversing (`ReverseLines`) and changing case (`TransformCase`).

use crate::harness::*;
use forgo_lib_code::{Case, Command, Options};

/// Tabs for indentation, as `createTextModel`'s `insertSpaces: false`.
fn tabs() -> Options {
    Options {
        insert_spaces: false,
        ..Options::default()
    }
}

#[test]
fn bug_18276_editor_indentation_broken_when_selection_is_empty() {
    let mut t = with_options("function baz() {", tabs());
    t.move_to(1, 2, false);
    t.run(Command::IndentLines);
    assert_eq!(t.line(1), "\tfunction baz() {");
    t.assert_cursor(&[pos(1, 3)]);
    t.run(Command::Tab);
    assert_eq!(t.line(1), "\tf\tunction baz() {");
}

#[test]
fn issue_80736_indenting_while_the_cursor_is_at_the_start_of_a_line_of_text_causes_the_added_spaces_or_tab_to_be_selected()
 {
    let mut t = with_options("Some text", tabs());
    t.move_to(1, 1, false);
    t.run(Command::IndentLines);
    assert_eq!(t.line(1), "\tSome text");
    t.assert_cursor(&[pos(1, 2)]);
}

#[test]
fn indenting_on_empty_line_should_move_cursor() {
    let options = Options {
        use_tab_stops: false,
        ..Options::default()
    };
    let mut t = with_options("", options);
    t.move_to(1, 1, false);
    t.run(Command::IndentLines);
    assert_eq!(t.line(1), "    ");
    t.assert_cursor(&[pos(1, 5)]);
}

// DeleteAllLeftAction

#[test]
fn should_delete_to_the_left_of_the_cursor() {
    let mut t = lines(&["one", "two", "three"]);
    t.set_selections(&[pos(1, 2)]);
    t.run(Command::DeleteAllLeft);
    assert_eq!(t.line(1), "ne");
    t.set_selections(&[pos(2, 2), pos(3, 2)]);
    t.run(Command::DeleteAllLeft);
    assert_eq!(t.line(2), "wo");
    assert_eq!(t.line(3), "hree");
}

#[test]
fn should_jump_to_the_previous_line_when_on_first_column() {
    let mut t = lines(&["one", "two", "three"]);
    t.set_selections(&[pos(2, 1)]);
    t.run(Command::DeleteAllLeft);
    assert_eq!(t.line(1), "onetwo");
    t.set_selections(&[pos(1, 1), pos(2, 1)]);
    t.run(Command::DeleteAllLeft);
    assert_eq!(t.value(), "onetwothree");
    t.set_selections(&[pos(1, 1)]);
    t.run(Command::DeleteAllLeft);
    assert_eq!(t.value(), "onetwothree");
}

#[test]
fn should_keep_deleting_lines_in_multi_cursor_mode() {
    let mut t = lines(&[
        "hi my name is Carlos Matos",
        "BCC",
        "waso waso waso",
        "my wife doesnt believe in me",
        "nonononono",
        "bitconneeeect",
    ]);
    t.set_selections(&[pos(3, 5), pos(2, 4), pos(5, 11)]);
    t.run(Command::DeleteAllLeft);
    assert_eq!(t.line(2), "");
    assert_eq!(t.line(3), " waso waso");
    assert_eq!(t.line(5), "");
    t.assert_cursor(&[pos(3, 1), pos(2, 1), pos(5, 1)]);
    t.run(Command::DeleteAllLeft);
    assert_eq!(t.line(1), "hi my name is Carlos Matos waso waso");
    t.assert_cursor(&[pos(1, 27), pos(2, 29)]);
}

#[test]
fn should_work_in_multi_cursor_mode() {
    let mut t = lines(&[
        "hello",
        "world",
        "hello world",
        "hello",
        "bonjour",
        "hola",
        "world",
        "hello world",
    ]);
    t.set_selections(&[pos(1, 2), pos(1, 4)]);
    t.run(Command::DeleteAllLeft);
    assert_eq!(t.line(1), "lo");
    t.set_selections(&[pos(2, 2), sel(2, 4, 2, 5)]);
    t.run(Command::DeleteAllLeft);
    assert_eq!(t.line(2), "d");
    t.set_selections(&[sel(3, 2, 3, 5), pos(3, 7)]);
    t.run(Command::DeleteAllLeft);
    assert_eq!(t.line(3), "world");
    t.set_selections(&[pos(4, 3), sel(4, 5, 5, 4)]);
    t.run(Command::DeleteAllLeft);
    assert_eq!(t.line(4), "jour");
    t.set_selections(&[sel(5, 3, 6, 3), sel(6, 5, 7, 5), pos(7, 7)]);
    t.run(Command::DeleteAllLeft);
    assert_eq!(t.line(5), "world");
}

#[test]
fn issue_36234_should_push_undo_stop() {
    let mut t = lines(&["one", "two", "three"]);
    t.set_selections(&[pos(1, 1)]);
    t.type_text("Typing some text here on line ");
    assert_eq!(t.line(1), "Typing some text here on line one");
    t.assert_cursor(&[pos(1, 31)]);
    t.run(Command::DeleteAllLeft);
    assert_eq!(t.line(1), "one");
    t.assert_cursor(&[pos(1, 1)]);
    t.undo();
    assert_eq!(t.line(1), "Typing some text here on line one");
    t.assert_cursor(&[pos(1, 31)]);
}

// JoinLinesAction

const JOIN: [&str; 11] = [
    "hello",
    "world",
    "hello ",
    "world",
    "hello\t\t",
    "\tworld",
    "hello   ",
    "\tworld",
    "",
    "",
    "hello world",
];

#[test]
fn should_join_lines_and_insert_space_if_necessary() {
    let mut t = lines(&JOIN);
    for (selection, line, after) in [
        (pos(1, 2), 1, pos(1, 6)),
        (pos(2, 2), 2, pos(2, 7)),
        (pos(3, 2), 3, pos(3, 7)),
        (sel(4, 2, 5, 3), 4, sel(4, 2, 4, 8)),
        (sel(5, 1, 7, 3), 5, sel(5, 1, 5, 3)),
    ] {
        t.set_selections(&[selection]);
        t.run(Command::JoinLines);
        assert_eq!(t.line(line), "hello world");
        t.assert_cursor(&[after]);
    }
}

#[test]
fn n50471_join_lines_at_the_end_of_document() {
    let mut t = lines(&["hello", "world"]);
    t.set_selections(&[pos(2, 1)]);
    t.run(Command::JoinLines);
    assert_eq!(t.line(1), "hello");
    assert_eq!(t.line(2), "world");
    t.assert_cursor(&[pos(2, 6)]);
}

#[test]
fn join_lines_should_work_in_multi_cursor_mode() {
    let mut t = lines(&JOIN);
    t.set_selections(&[
        // The primary cursor.
        pos(5, 2),
        pos(1, 2),
        sel(3, 2, 4, 2),
        sel(5, 4, 6, 3),
        sel(7, 5, 8, 4),
        pos(10, 1),
    ]);
    t.run(Command::JoinLines);
    assert_eq!(
        t.value(),
        "hello world\nhello world\nhello world\nhello world\n\nhello world"
    );
    t.assert_cursor(&[
        sel(3, 4, 3, 8),
        pos(1, 6),
        sel(2, 2, 2, 8),
        sel(4, 5, 4, 9),
        pos(6, 1),
    ]);
}

#[test]
fn join_lines_should_push_undo_stop() {
    let mut t = lines(&["hello", "world"]);
    t.set_selections(&[pos(1, 6)]);
    t.type_text(" my dear");
    assert_eq!(t.line(1), "hello my dear");
    t.assert_cursor(&[pos(1, 14)]);
    t.run(Command::JoinLines);
    assert_eq!(t.line(1), "hello my dear world");
    t.assert_cursor(&[pos(1, 14)]);
    t.undo();
    assert_eq!(t.line(1), "hello my dear");
    t.assert_cursor(&[pos(1, 14)]);
}

#[test]
fn transpose() {
    let mut t = lines(&["hello world", "", "", "   "]);
    for (at, line, text, after) in [
        (pos(1, 1), 1, "hello world", pos(1, 2)),
        (pos(1, 6), 1, "hell oworld", pos(1, 7)),
        (pos(1, 12), 1, "hell oworl", pos(2, 2)),
        (pos(3, 1), 3, "", pos(4, 1)),
        (pos(4, 2), 4, "   ", pos(4, 3)),
    ] {
        t.set_selections(&[at]);
        t.run(Command::Transpose);
        assert_eq!(t.line(line), text);
        t.assert_cursor(&[after]);
    }
    // #16633
    let mut t = lines(&[
        "",
        "",
        "hello",
        "world",
        "",
        "hello world",
        "",
        "hello world",
    ]);
    for (at, line, text, after) in [
        (pos(1, 1), 2, "", pos(2, 1)),
        (pos(3, 6), 4, "oworld", pos(4, 2)),
        (pos(6, 12), 7, "d", pos(7, 2)),
        (pos(8, 12), 8, "hello world", pos(8, 12)),
    ] {
        t.set_selections(&[at]);
        t.run(Command::Transpose);
        assert_eq!(t.line(line), text);
        t.assert_cursor(&[after]);
    }
}

// DeleteAllRightAction

#[test]
fn should_be_noop_on_empty() {
    let mut t = editor("");
    t.run(Command::DeleteAllRight);
    assert_eq!(t.value(), "");
    t.assert_cursor(&[pos(1, 1)]);
    t.set_selections(&[pos(1, 1)]);
    t.run(Command::DeleteAllRight);
    assert_eq!(t.value(), "");
    t.assert_cursor(&[pos(1, 1)]);
    t.set_selections(&[pos(1, 1), pos(1, 1), pos(1, 1)]);
    t.run(Command::DeleteAllRight);
    assert_eq!(t.value(), "");
    t.assert_cursor(&[pos(1, 1)]);
}

#[test]
fn should_delete_selected_range() {
    let mut t = lines(&["hello", "world"]);
    for (selection, text, after) in [
        (sel(1, 2, 1, 5), "ho\nworld", pos(1, 2)),
        (sel(1, 1, 2, 4), "ld", pos(1, 1)),
        (sel(1, 1, 1, 3), "", pos(1, 1)),
    ] {
        t.set_selections(&[selection]);
        t.run(Command::DeleteAllRight);
        assert_eq!(t.value(), text);
        t.assert_cursor(&[after]);
    }
}

#[test]
fn should_delete_to_the_right_of_the_cursor() {
    let mut t = lines(&["hello", "world"]);
    t.set_selections(&[pos(1, 3)]);
    t.run(Command::DeleteAllRight);
    assert_eq!(t.value(), "he\nworld");
    t.assert_cursor(&[pos(1, 3)]);
    t.set_selections(&[pos(2, 1)]);
    t.run(Command::DeleteAllRight);
    assert_eq!(t.value(), "he\n");
    t.assert_cursor(&[pos(2, 1)]);
}

#[test]
fn should_join_two_lines_if_at_the_end_of_the_line() {
    let mut t = lines(&["hello", "world"]);
    for text in ["helloworld", "hello", "hello"] {
        t.set_selections(&[pos(1, 6)]);
        t.run(Command::DeleteAllRight);
        assert_eq!(t.value(), text);
        t.assert_cursor(&[pos(1, 6)]);
    }
}

#[test]
fn should_work_with_multiple_cursors() {
    let mut t = lines(&["hello", "there", "world"]);
    t.set_selections(&[pos(1, 3), pos(1, 6), pos(3, 4)]);
    for (text, after) in [
        ("hethere\nwor", &[pos(1, 3), pos(2, 4)][..]),
        ("he\nwor", &[pos(1, 3), pos(2, 4)]),
        ("hewor", &[pos(1, 3), pos(1, 6)]),
        ("he", &[pos(1, 3)]),
        ("he", &[pos(1, 3)]),
    ] {
        t.run(Command::DeleteAllRight);
        assert_eq!(t.value(), text);
        t.assert_cursor(after);
    }
}

#[test]
fn should_work_with_undo_redo() {
    let mut t = lines(&["hello", "there", "world"]);
    t.set_selections(&[pos(1, 3), pos(1, 6), pos(3, 4)]);
    t.run(Command::DeleteAllRight);
    assert_eq!(t.value(), "hethere\nwor");
    t.assert_cursor(&[pos(1, 3), pos(2, 4)]);
    t.undo();
    t.assert_cursor(&[pos(1, 3), pos(1, 6), pos(3, 4)]);
    t.redo();
    t.assert_cursor(&[pos(1, 3), pos(2, 4)]);
}

#[test]
fn insert_line_before_action() {
    for (line, after, text) in [
        (
            1,
            pos(1, 1),
            ["", "First line", "Second line", "Third line"],
        ),
        (
            2,
            pos(2, 1),
            ["First line", "", "Second line", "Third line"],
        ),
        (
            3,
            pos(3, 1),
            ["First line", "Second line", "", "Third line"],
        ),
    ] {
        let mut t = lines(&["First line", "Second line", "Third line"]);
        t.move_to(line, 3, false);
        t.run(Command::InsertLineBefore);
        t.assert_cursor(&[after]);
        assert_eq!(t.value(), text.join("\n"));
    }
}

#[test]
fn insert_line_after_action() {
    for (line, after, text) in [
        (
            1,
            pos(2, 1),
            ["First line", "", "Second line", "Third line"],
        ),
        (
            2,
            pos(3, 1),
            ["First line", "Second line", "", "Third line"],
        ),
        (
            3,
            pos(4, 1),
            ["First line", "Second line", "Third line", ""],
        ),
    ] {
        let mut t = lines(&["First line", "Second line", "Third line"]);
        t.move_to(line, 3, false);
        t.run(Command::InsertLineAfter);
        t.assert_cursor(&[after]);
        assert_eq!(t.value(), text.join("\n"));
    }
}

#[test]
fn issue_62112_delete_line_does_not_work_properly_when_multiple_cursors_are_on_line() {
    let mut t = lines(&["a", "foo boo", "too", "c"]);
    t.set_selections(&[pos(2, 4), pos(2, 8), pos(3, 4)]);
    t.run(Command::DeleteLines);
    assert_eq!(t.value(), "a\nc");
}

#[test]
fn empty_selection_in_middle_of_lines() {
    check(
        Command::DeleteLines,
        &["first", "second line", "third line", "fourth line", "fifth"],
        sel(2, 3, 2, 3),
        &["first", "third line", "fourth line", "fifth"],
        sel(2, 3, 2, 3),
    );
}

#[test]
fn empty_selection_at_top_of_lines() {
    check(
        Command::DeleteLines,
        &["first", "second line", "third line", "fourth line", "fifth"],
        sel(1, 5, 1, 5),
        &["second line", "third line", "fourth line", "fifth"],
        sel(1, 5, 1, 5),
    );
}

#[test]
fn empty_selection_at_end_of_lines() {
    check(
        Command::DeleteLines,
        &["first", "second line", "third line", "fourth line", "fifth"],
        sel(5, 2, 5, 2),
        &["first", "second line", "third line", "fourth line"],
        sel(4, 2, 4, 2),
    );
}

#[test]
fn with_selection_in_middle_of_lines() {
    check(
        Command::DeleteLines,
        &["first", "second line", "third line", "fourth line", "fifth"],
        sel(3, 3, 2, 2),
        &["first", "fourth line", "fifth"],
        sel(2, 2, 2, 2),
    );
}

#[test]
fn with_selection_at_top_of_lines() {
    check(
        Command::DeleteLines,
        &["first", "second line", "third line", "fourth line", "fifth"],
        sel(1, 4, 1, 5),
        &["second line", "third line", "fourth line", "fifth"],
        sel(1, 5, 1, 5),
    );
}

#[test]
fn with_selection_at_end_of_lines() {
    check(
        Command::DeleteLines,
        &["first", "second line", "third line", "fourth line", "fifth"],
        sel(5, 1, 5, 2),
        &["first", "second line", "third line", "fourth line"],
        sel(4, 2, 4, 2),
    );
}

#[test]
fn with_full_line_selection_in_middle_of_lines() {
    check(
        Command::DeleteLines,
        &["first", "second line", "third line", "fourth line", "fifth"],
        sel(4, 1, 2, 1),
        &["first", "fourth line", "fifth"],
        sel(2, 1, 2, 1),
    );
}

#[test]
fn with_full_line_selection_at_top_of_lines() {
    check(
        Command::DeleteLines,
        &["first", "second line", "third line", "fourth line", "fifth"],
        sel(2, 1, 1, 5),
        &["second line", "third line", "fourth line", "fifth"],
        sel(1, 5, 1, 5),
    );
}

#[test]
fn with_full_line_selection_at_end_of_lines() {
    check(
        Command::DeleteLines,
        &["first", "second line", "third line", "fourth line", "fifth"],
        sel(4, 1, 5, 2),
        &["first", "second line", "third line"],
        sel(3, 2, 3, 2),
    );
}

#[test]
fn multicursor_1() {
    let mut t = lines(&[
        "class P {",
        "",
        "    getA() {",
        "        if (true) {",
        "            return \"a\";",
        "        }",
        "    }",
        "",
        "    getB() {",
        "        if (true) {",
        "            return \"b\";",
        "        }",
        "    }",
        "",
        "    getC() {",
        "        if (true) {",
        "            return \"c\";",
        "        }",
        "    }",
        "}",
    ]);
    t.set_selections(&[sel(4, 1, 5, 1), sel(10, 1, 11, 1), sel(16, 1, 17, 1)]);
    t.run(Command::DeleteLines);
    let expected = [
        "class P {",
        "",
        "    getA() {",
        "            return \"a\";",
        "        }",
        "    }",
        "",
        "    getB() {",
        "            return \"b\";",
        "        }",
        "    }",
        "",
        "    getC() {",
        "            return \"c\";",
        "        }",
        "    }",
        "}",
    ];
    assert_eq!(t.value(), expected.join("\n"));
    t.assert_cursor(&[pos(4, 1), pos(9, 1), pos(14, 1)]);
}

// SortLinesAscendingAction, SortLinesDescendingAction

#[test]
fn should_sort_selected_lines_in_ascending_order() {
    let mut t = lines(&["omicron", "beta", "alpha"]);
    t.set_selections(&[sel(1, 1, 3, 5)]);
    t.run(Command::SortLinesAscending);
    assert_eq!(t.value(), "alpha\nbeta\nomicron");
    t.assert_cursor(&[sel(1, 1, 3, 7)]);
}

#[test]
fn should_sort_lines_in_ascending_order() {
    let mut t = lines(&["omicron", "beta", "alpha"]);
    t.run(Command::SortLinesAscending);
    assert_eq!(t.value(), "alpha\nbeta\nomicron");
}

#[test]
fn should_sort_multiple_selections_in_ascending_order() {
    let mut t = lines(&["omicron", "beta", "alpha", "", "omicron", "beta", "alpha"]);
    t.set_selections(&[sel(1, 1, 3, 5), sel(5, 1, 7, 5)]);
    t.run(Command::SortLinesAscending);
    assert_eq!(t.value(), "alpha\nbeta\nomicron\n\nalpha\nbeta\nomicron");
    t.assert_cursor(&[sel(1, 1, 3, 7), sel(5, 1, 7, 7)]);
}

#[test]
fn sort_applies_to_whole_document_when_selection_is_single_line() {
    let mut t = lines(&["omicron", "beta", "alpha"]);
    t.set_selections(&[sel(2, 1, 2, 4)]);
    t.run(Command::SortLinesAscending);
    assert_eq!(t.value(), "alpha\nbeta\nomicron");
}

#[test]
fn should_sort_selected_lines_in_descending_order() {
    let mut t = lines(&["alpha", "beta", "omicron"]);
    t.set_selections(&[sel(1, 1, 3, 7)]);
    t.run(Command::SortLinesDescending);
    assert_eq!(t.value(), "omicron\nbeta\nalpha");
    t.assert_cursor(&[sel(1, 1, 3, 5)]);
}

#[test]
fn should_sort_multiple_selections_in_descending_order() {
    let mut t = lines(&["alpha", "beta", "omicron", "", "alpha", "beta", "omicron"]);
    t.set_selections(&[sel(1, 1, 3, 7), sel(5, 1, 7, 7)]);
    t.run(Command::SortLinesDescending);
    assert_eq!(t.value(), "omicron\nbeta\nalpha\n\nomicron\nbeta\nalpha");
    t.assert_cursor(&[sel(1, 1, 3, 5), sel(5, 1, 7, 5)]);
}

// DeleteDuplicateLinesAction

#[test]
fn should_remove_duplicate_lines_within_selection() {
    let mut t = lines(&["alpha", "beta", "beta", "beta", "alpha", "omicron"]);
    t.set_selections(&[sel(1, 3, 6, 4)]);
    t.run(Command::DeleteDuplicateLines);
    assert_eq!(t.value(), "alpha\nbeta\nomicron");
    t.assert_cursor(&[sel(1, 1, 3, 8)]);
}

#[test]
fn should_remove_duplicate_lines() {
    let mut t = lines(&["alpha", "beta", "beta", "beta", "alpha", "omicron"]);
    t.run(Command::DeleteDuplicateLines);
    assert_eq!(t.value(), "alpha\nbeta\nomicron");
    assert!(t.e.selections()[0].is_empty());
}

#[test]
fn should_remove_duplicate_lines_in_multiple_selections() {
    let mut t = lines(&[
        "alpha", "beta", "beta", "omicron", "", "alpha", "alpha", "beta",
    ]);
    t.set_selections(&[sel(1, 2, 4, 3), sel(6, 2, 8, 3)]);
    t.run(Command::DeleteDuplicateLines);
    assert_eq!(t.value(), "alpha\nbeta\nomicron\n\nalpha\nbeta");
    t.assert_cursor(&[sel(1, 1, 3, 8), sel(5, 1, 6, 5)]);
}

#[test]
fn duplicates_applies_to_whole_document_when_selection_is_single_line() {
    let mut t = lines(&["alpha", "beta", "alpha", "omicron"]);
    t.set_selections(&[sel(2, 1, 2, 2)]);
    t.run(Command::DeleteDuplicateLines);
    assert_eq!(t.value(), "alpha\nbeta\nomicron");
}

// ReverseLinesAction

#[test]
fn reverses_lines() {
    let mut t = lines(&["alice", "bob", "charlie"]);
    t.run(Command::ReverseLines);
    assert_eq!(t.value(), "charlie\nbob\nalice");
}

#[test]
fn excludes_empty_last_line() {
    let mut t = lines(&["alice", "bob", "charlie", ""]);
    t.run(Command::ReverseLines);
    assert_eq!(t.value(), "charlie\nbob\nalice\n");
}

#[test]
fn updates_cursor() {
    let mut t = lines(&["alice", "bob", "charlie"]);
    t.move_to(3, 3, false);
    t.run(Command::ReverseLines);
    t.assert_cursor(&[pos(1, 3)]);
}

#[test]
fn preserves_cursor_on_empty_last_line() {
    let mut t = lines(&["alice", "bob", "charlie", ""]);
    t.move_to(4, 1, false);
    t.run(Command::ReverseLines);
    t.assert_cursor(&[pos(4, 1)]);
}

#[test]
fn preserves_selected_text_when_selections_do_not_span_lines() {
    let mut t = lines(&["alice", "bob", "charlie", ""]);
    let selections = [sel(1, 1, 1, 3), sel(2, 1, 2, 4), sel(3, 1, 3, 5)];
    t.set_selections(&selections);
    let texts = |t: &Ed| -> Vec<String> {
        t.e.selections()
            .iter()
            .map(|s| t.e.text().slice(s.start(), s.end()))
            .collect()
    };
    assert_eq!(texts(&t), ["al", "bob", "char"]);
    t.run(Command::ReverseLines);
    assert_eq!(texts(&t), ["al", "bob", "char"]);
}

#[test]
fn reverses_lines_within_selection() {
    let mut t = lines(&["line1", "line2", "line3", "line4", "line5"]);
    t.set_selections(&[sel(2, 1, 4, 6)]);
    t.run(Command::ReverseLines);
    assert_eq!(t.value(), "line1\nline4\nline3\nline2\nline5");
}

#[test]
fn reverses_lines_within_partial_selection() {
    let mut t = lines(&["line1", "line2", "line3", "line4", "line5"]);
    t.set_selections(&[sel(2, 3, 4, 3)]);
    t.run(Command::ReverseLines);
    assert_eq!(t.value(), "line1\nline4\nline3\nline2\nline5");
}

#[test]
fn reverses_lines_with_multiple_selections() {
    let mut t = lines(&["line1", "line2", "line3", "line4", "line5", "line6"]);
    t.set_selections(&[sel(1, 1, 2, 6), sel(4, 1, 5, 6)]);
    t.run(Command::ReverseLines);
    assert_eq!(t.value(), "line2\nline1\nline3\nline5\nline4\nline6");
}

#[test]
fn updates_selection_positions_after_reversal() {
    let mut t = lines(&["line1", "line2", "line3", "line4"]);
    t.set_selections(&[sel(1, 2, 3, 3)]);
    t.run(Command::ReverseLines);
    t.assert_cursor(&[sel(3, 2, 1, 3)]);
}

#[test]
fn reverse_applies_to_whole_document_when_selection_is_single_line() {
    let mut t = lines(&["line1", "line2", "line3"]);
    t.set_selections(&[sel(2, 1, 2, 6)]);
    t.run(Command::ReverseLines);
    assert_eq!(t.value(), "line3\nline2\nline1");
}

#[test]
fn excludes_end_line_when_selection_ends_at_column_1() {
    let mut t = lines(&["line1", "line2", "line3", "line4", "line5"]);
    t.set_selections(&[sel(2, 1, 4, 1)]);
    t.run(Command::ReverseLines);
    assert_eq!(t.value(), "line1\nline3\nline2\nline4\nline5");
}

#[test]
fn reverse_applies_to_whole_document_when_selection_is_single_line_2() {
    let mut t = lines(&["omicron", "beta", "alpha"]);
    t.set_selections(&[sel(2, 1, 2, 4)]);
    t.run(Command::ReverseLines);
    assert_eq!(t.value(), "alpha\nbeta\nomicron");
}

#[test]
fn toggle_case() {
    let mut t = lines(&[
        "hello world",
        "öçşğü",
        "parseHTMLString",
        "getElementById",
        "insertHTML",
        "PascalCase",
        "CSSSelectorsList",
        "iD",
        "tEST",
        "öçşÖÇŞğüĞÜ",
        "audioConverter.convertM4AToMP3();",
        "snake_case",
        "Capital_Snake_Case",
        "function helloWorld() {\nreturn someGlobalObject.printHelloWorld(\"en\", \"utf-8\");\n}\nhelloWorld();",
        "'JavaScript'",
        "parseHTML4String",
        "_accessor: ServicesAccessor",
    ]);
    t.set_selections(&[sel(1, 1, 1, 12)]);
    t.run(Command::TransformCase(Case::Upper));
    assert_eq!(t.line(1), "HELLO WORLD");
    t.assert_cursor(&[sel(1, 1, 1, 12)]);
    t.set_selections(&[sel(1, 1, 1, 12)]);
    t.run(Command::TransformCase(Case::Lower));
    assert_eq!(t.line(1), "hello world");
    t.assert_cursor(&[sel(1, 1, 1, 12)]);
    t.set_selections(&[sel(1, 3, 1, 3)]);
    t.run(Command::TransformCase(Case::Upper));
    assert_eq!(t.line(1), "HELLO world");
    t.assert_cursor(&[sel(1, 3, 1, 3)]);
    t.set_selections(&[sel(1, 4, 1, 4)]);
    t.run(Command::TransformCase(Case::Lower));
    assert_eq!(t.line(1), "hello world");
    t.assert_cursor(&[sel(1, 4, 1, 4)]);
    t.set_selections(&[sel(1, 1, 1, 12)]);
    t.run(Command::TransformCase(Case::Title));
    assert_eq!(t.line(1), "Hello World");
    t.assert_cursor(&[sel(1, 1, 1, 12)]);
    t.set_selections(&[sel(2, 1, 2, 6)]);
    t.run(Command::TransformCase(Case::Upper));
    assert_eq!(t.line(2), "ÖÇŞĞÜ");
    t.assert_cursor(&[sel(2, 1, 2, 6)]);
    t.set_selections(&[sel(2, 1, 2, 6)]);
    t.run(Command::TransformCase(Case::Lower));
    assert_eq!(t.line(2), "öçşğü");
    t.assert_cursor(&[sel(2, 1, 2, 6)]);
    t.set_selections(&[sel(2, 1, 2, 6)]);
    t.run(Command::TransformCase(Case::Title));
    assert_eq!(t.line(2), "Öçşğü");
    t.assert_cursor(&[sel(2, 1, 2, 6)]);
    t.set_selections(&[sel(3, 1, 3, 16)]);
    t.run(Command::TransformCase(Case::Snake));
    assert_eq!(t.line(3), "parse_html_string");
    t.assert_cursor(&[sel(3, 1, 3, 18)]);
    t.set_selections(&[sel(4, 1, 4, 15)]);
    t.run(Command::TransformCase(Case::Snake));
    assert_eq!(t.line(4), "get_element_by_id");
    t.assert_cursor(&[sel(4, 1, 4, 18)]);
    t.set_selections(&[sel(5, 1, 5, 11)]);
    t.run(Command::TransformCase(Case::Snake));
    assert_eq!(t.line(5), "insert_html");
    t.assert_cursor(&[sel(5, 1, 5, 12)]);
    t.set_selections(&[sel(6, 1, 6, 11)]);
    t.run(Command::TransformCase(Case::Snake));
    assert_eq!(t.line(6), "pascal_case");
    t.assert_cursor(&[sel(6, 1, 6, 12)]);
    t.set_selections(&[sel(7, 1, 7, 17)]);
    t.run(Command::TransformCase(Case::Snake));
    assert_eq!(t.line(7), "css_selectors_list");
    t.assert_cursor(&[sel(7, 1, 7, 19)]);
    t.set_selections(&[sel(8, 1, 8, 3)]);
    t.run(Command::TransformCase(Case::Snake));
    assert_eq!(t.line(8), "i_d");
    t.assert_cursor(&[sel(8, 1, 8, 4)]);
    t.set_selections(&[sel(9, 1, 9, 5)]);
    t.run(Command::TransformCase(Case::Snake));
    assert_eq!(t.line(9), "t_est");
    t.assert_cursor(&[sel(9, 1, 9, 6)]);
    t.set_selections(&[sel(10, 1, 10, 11)]);
    t.run(Command::TransformCase(Case::Snake));
    assert_eq!(t.line(10), "öçş_öç_şğü_ğü");
    t.assert_cursor(&[sel(10, 1, 10, 14)]);
    t.set_selections(&[sel(11, 1, 11, 34)]);
    t.run(Command::TransformCase(Case::Snake));
    assert_eq!(t.line(11), "audio_converter.convert_m4a_to_mp3();");
    t.assert_cursor(&[sel(11, 1, 11, 38)]);
    t.set_selections(&[sel(12, 1, 12, 11)]);
    t.run(Command::TransformCase(Case::Snake));
    assert_eq!(t.line(12), "snake_case");
    t.assert_cursor(&[sel(12, 1, 12, 11)]);
    t.set_selections(&[sel(13, 1, 13, 19)]);
    t.run(Command::TransformCase(Case::Snake));
    assert_eq!(t.line(13), "capital_snake_case");
    t.assert_cursor(&[sel(13, 1, 13, 19)]);
    t.set_selections(&[sel(14, 1, 17, 14)]);
    t.run(Command::TransformCase(Case::Snake));
    assert_eq!(
        t.in_range(sel(14, 1, 17, 15)),
        "function hello_world() {\nreturn some_global_object.print_hello_world(\"en\", \"utf-8\");\n}\nhello_world();"
    );
    t.assert_cursor(&[sel(14, 1, 17, 15)]);
    t.set_selections(&[sel(18, 1, 18, 13)]);
    t.run(Command::TransformCase(Case::Snake));
    assert_eq!(t.line(18), "'java_script'");
    t.assert_cursor(&[sel(18, 1, 18, 14)]);
    t.set_selections(&[sel(19, 1, 19, 17)]);
    t.run(Command::TransformCase(Case::Snake));
    assert_eq!(t.line(19), "parse_html4_string");
    t.assert_cursor(&[sel(19, 1, 19, 19)]);
    t.set_selections(&[sel(20, 1, 20, 28)]);
    t.run(Command::TransformCase(Case::Snake));
    assert_eq!(t.line(20), "_accessor: services_accessor");
    t.assert_cursor(&[sel(20, 1, 20, 29)]);

    let mut t = lines(&[
        "foO baR BaZ",
        "foO'baR'BaZ",
        "foO[baR]BaZ",
        "foO`baR~BaZ",
        "foO^baR%BaZ",
        "foO$baR!BaZ",
        "'physician's assistant'",
    ]);
    t.set_selections(&[sel(1, 1, 1, 12)]);
    t.run(Command::TransformCase(Case::Title));
    assert_eq!(t.line(1), "Foo Bar Baz");
    t.set_selections(&[sel(2, 1, 2, 12)]);
    t.run(Command::TransformCase(Case::Title));
    assert_eq!(t.line(2), "Foo'bar'baz");
    t.set_selections(&[sel(3, 1, 3, 12)]);
    t.run(Command::TransformCase(Case::Title));
    assert_eq!(t.line(3), "Foo[Bar]Baz");
    t.set_selections(&[sel(4, 1, 4, 12)]);
    t.run(Command::TransformCase(Case::Title));
    assert_eq!(t.line(4), "Foo`Bar~Baz");
    t.set_selections(&[sel(5, 1, 5, 12)]);
    t.run(Command::TransformCase(Case::Title));
    assert_eq!(t.line(5), "Foo^Bar%Baz");
    t.set_selections(&[sel(6, 1, 6, 12)]);
    t.run(Command::TransformCase(Case::Title));
    assert_eq!(t.line(6), "Foo$Bar!Baz");
    t.set_selections(&[sel(7, 1, 7, 23)]);
    t.run(Command::TransformCase(Case::Title));
    assert_eq!(t.line(7), "'Physician's Assistant'");

    let mut t = lines(&[
        "camel from words",
        "from_snake_case",
        "from-kebab-case",
        "alreadyCamel",
        "ReTain_some_CAPitalization",
        "my_var.test_function()",
        "öçş_öç_şğü_ğü",
        "XMLHttpRequest",
        "\tfunction hello_world() {",
        "\t\treturn some_global_object;",
        "\t}",
    ]);
    t.set_selections(&[sel(1, 1, 1, 18)]);
    t.run(Command::TransformCase(Case::Camel));
    assert_eq!(t.line(1), "camelFromWords");
    t.set_selections(&[sel(2, 1, 2, 15)]);
    t.run(Command::TransformCase(Case::Camel));
    assert_eq!(t.line(2), "fromSnakeCase");
    t.set_selections(&[sel(3, 1, 3, 15)]);
    t.run(Command::TransformCase(Case::Camel));
    assert_eq!(t.line(3), "fromKebabCase");
    t.set_selections(&[sel(4, 1, 4, 12)]);
    t.run(Command::TransformCase(Case::Camel));
    assert_eq!(t.line(4), "alreadyCamel");
    t.set_selections(&[sel(5, 1, 5, 26)]);
    t.run(Command::TransformCase(Case::Camel));
    assert_eq!(t.line(5), "reTainSomeCAPitalization");
    t.set_selections(&[sel(6, 1, 6, 23)]);
    t.run(Command::TransformCase(Case::Camel));
    assert_eq!(t.line(6), "myVar.testFunction()");
    t.set_selections(&[sel(7, 1, 7, 14)]);
    t.run(Command::TransformCase(Case::Camel));
    assert_eq!(t.line(7), "öçşÖçŞğüĞü");
    t.set_selections(&[sel(8, 1, 8, 14)]);
    t.run(Command::TransformCase(Case::Camel));
    assert_eq!(t.line(8), "XMLHttpRequest");
    t.set_selections(&[sel(9, 1, 11, 2)]);
    t.run(Command::TransformCase(Case::Camel));
    assert_eq!(
        t.in_range(sel(9, 1, 11, 3)),
        "\tfunction helloWorld() {\n\t\treturn someGlobalObject;\n\t}"
    );

    let mut t = lines(&["", "   "]);
    t.set_selections(&[sel(1, 1, 1, 1)]);
    t.run(Command::TransformCase(Case::Upper));
    assert_eq!(t.line(1), "");
    t.assert_cursor(&[sel(1, 1, 1, 1)]);
    t.set_selections(&[sel(1, 1, 1, 1)]);
    t.run(Command::TransformCase(Case::Lower));
    assert_eq!(t.line(1), "");
    t.assert_cursor(&[sel(1, 1, 1, 1)]);
    t.set_selections(&[sel(2, 2, 2, 2)]);
    t.run(Command::TransformCase(Case::Upper));
    assert_eq!(t.line(2), "   ");
    t.assert_cursor(&[sel(2, 2, 2, 2)]);
    t.set_selections(&[sel(2, 2, 2, 2)]);
    t.run(Command::TransformCase(Case::Lower));
    assert_eq!(t.line(2), "   ");
    t.assert_cursor(&[sel(2, 2, 2, 2)]);

    let mut t = lines(&[
        "hello world",
        "öçşğü",
        "parseHTMLString",
        "getElementById",
        "PascalCase",
        "öçşÖÇŞğüĞÜ",
        "audioConverter.convertM4AToMP3();",
        "Capital_Snake_Case",
        "parseHTML4String",
        "_accessor: ServicesAccessor",
        "Kebab-Case",
    ]);
    t.set_selections(&[sel(1, 1, 1, 12)]);
    t.run(Command::TransformCase(Case::Kebab));
    assert_eq!(t.line(1), "hello world");
    t.assert_cursor(&[sel(1, 1, 1, 12)]);
    t.set_selections(&[sel(2, 1, 2, 6)]);
    t.run(Command::TransformCase(Case::Kebab));
    assert_eq!(t.line(2), "öçşğü");
    t.assert_cursor(&[sel(2, 1, 2, 6)]);
    t.set_selections(&[sel(3, 1, 3, 16)]);
    t.run(Command::TransformCase(Case::Kebab));
    assert_eq!(t.line(3), "parse-html-string");
    t.assert_cursor(&[sel(3, 1, 3, 18)]);
    t.set_selections(&[sel(4, 1, 4, 15)]);
    t.run(Command::TransformCase(Case::Kebab));
    assert_eq!(t.line(4), "get-element-by-id");
    t.assert_cursor(&[sel(4, 1, 4, 18)]);
    t.set_selections(&[sel(5, 1, 5, 11)]);
    t.run(Command::TransformCase(Case::Kebab));
    assert_eq!(t.line(5), "pascal-case");
    t.assert_cursor(&[sel(5, 1, 5, 12)]);
    t.set_selections(&[sel(6, 1, 6, 11)]);
    t.run(Command::TransformCase(Case::Kebab));
    assert_eq!(t.line(6), "öçş-öç-şğü-ğü");
    t.assert_cursor(&[sel(6, 1, 6, 14)]);
    t.set_selections(&[sel(7, 1, 7, 34)]);
    t.run(Command::TransformCase(Case::Kebab));
    assert_eq!(t.line(7), "audio-converter.convert-m4a-to-mp3();");
    t.assert_cursor(&[sel(7, 1, 7, 38)]);
    t.set_selections(&[sel(8, 1, 8, 19)]);
    t.run(Command::TransformCase(Case::Kebab));
    assert_eq!(t.line(8), "capital-snake-case");
    t.assert_cursor(&[sel(8, 1, 8, 19)]);
    t.set_selections(&[sel(9, 1, 9, 17)]);
    t.run(Command::TransformCase(Case::Kebab));
    assert_eq!(t.line(9), "parse-html4-string");
    t.assert_cursor(&[sel(9, 1, 9, 19)]);
    t.set_selections(&[sel(10, 1, 10, 28)]);
    t.run(Command::TransformCase(Case::Kebab));
    assert_eq!(t.line(10), "_accessor: services-accessor");
    t.assert_cursor(&[sel(10, 1, 10, 29)]);
    t.set_selections(&[sel(11, 1, 11, 11)]);
    t.run(Command::TransformCase(Case::Kebab));
    assert_eq!(t.line(11), "kebab-case");
    t.assert_cursor(&[sel(11, 1, 11, 11)]);

    let mut t = lines(&[
        "hello world",
        "öçşğü",
        "parseHTMLString",
        "getElementById",
        "PascalCase",
        "öçşÖÇŞğüĞÜ",
        "audioConverter.convertM4AToMP3();",
        "Capital_Snake_Case",
        "parseHTML4String",
        "Kebab-Case",
        "FOO_BAR",
        "FOO BAR A",
        "xML_HTTP-reQUEsT",
        "ÉCOLE",
        "ΩMEGA_CASE",
        "ДОМ_ТЕСТ",
    ]);
    t.set_selections(&[sel(1, 1, 1, 12)]);
    t.run(Command::TransformCase(Case::Pascal));
    assert_eq!(t.line(1), "HelloWorld");
    t.assert_cursor(&[sel(1, 1, 1, 11)]);
    t.set_selections(&[sel(2, 1, 2, 6)]);
    t.run(Command::TransformCase(Case::Pascal));
    assert_eq!(t.line(2), "Öçşğü");
    t.assert_cursor(&[sel(2, 1, 2, 6)]);
    t.set_selections(&[sel(3, 1, 3, 16)]);
    t.run(Command::TransformCase(Case::Pascal));
    assert_eq!(t.line(3), "ParseHTMLString");
    t.assert_cursor(&[sel(3, 1, 3, 16)]);
    t.set_selections(&[sel(4, 1, 4, 15)]);
    t.run(Command::TransformCase(Case::Pascal));
    assert_eq!(t.line(4), "GetElementById");
    t.assert_cursor(&[sel(4, 1, 4, 15)]);
    t.set_selections(&[sel(5, 1, 5, 11)]);
    t.run(Command::TransformCase(Case::Pascal));
    assert_eq!(t.line(5), "PascalCase");
    t.assert_cursor(&[sel(5, 1, 5, 11)]);
    t.set_selections(&[sel(6, 1, 6, 11)]);
    t.run(Command::TransformCase(Case::Pascal));
    assert_eq!(t.line(6), "ÖçşÖÇŞğüĞÜ");
    t.assert_cursor(&[sel(6, 1, 6, 11)]);
    t.set_selections(&[sel(7, 1, 7, 34)]);
    t.run(Command::TransformCase(Case::Pascal));
    assert_eq!(t.line(7), "AudioConverter.ConvertM4AToMP3();");
    t.assert_cursor(&[sel(7, 1, 7, 34)]);
    t.set_selections(&[sel(8, 1, 8, 19)]);
    t.run(Command::TransformCase(Case::Pascal));
    assert_eq!(t.line(8), "CapitalSnakeCase");
    t.assert_cursor(&[sel(8, 1, 8, 17)]);
    t.set_selections(&[sel(9, 1, 9, 17)]);
    t.run(Command::TransformCase(Case::Pascal));
    assert_eq!(t.line(9), "ParseHTML4String");
    t.assert_cursor(&[sel(9, 1, 9, 17)]);
    t.set_selections(&[sel(10, 1, 10, 11)]);
    t.run(Command::TransformCase(Case::Pascal));
    assert_eq!(t.line(10), "KebabCase");
    t.assert_cursor(&[sel(10, 1, 10, 10)]);
    t.set_selections(&[sel(9, 1, 10, 11)]);
    t.run(Command::TransformCase(Case::Pascal));
    assert_eq!(t.in_range(sel(9, 1, 10, 11)), "ParseHTML4String\nKebabCase");
    t.assert_cursor(&[sel(9, 1, 10, 10)]);
    t.set_selections(&[sel(11, 1, 11, 8)]);
    t.run(Command::TransformCase(Case::Pascal));
    assert_eq!(t.line(11), "FooBar");
    t.assert_cursor(&[sel(11, 1, 11, 7)]);
    t.set_selections(&[sel(12, 1, 12, 10)]);
    t.run(Command::TransformCase(Case::Pascal));
    assert_eq!(t.line(12), "FooBarA");
    t.assert_cursor(&[sel(12, 1, 12, 8)]);
    t.set_selections(&[sel(13, 1, 13, 17)]);
    t.run(Command::TransformCase(Case::Pascal));
    assert_eq!(t.line(13), "XmlHttpReQUEsT");
    t.assert_cursor(&[sel(13, 1, 13, 15)]);
    t.set_selections(&[sel(14, 1, 14, 6)]);
    t.run(Command::TransformCase(Case::Pascal));
    assert_eq!(t.line(14), "École");
    t.assert_cursor(&[sel(14, 1, 14, 6)]);
    t.set_selections(&[sel(15, 1, 15, 11)]);
    t.run(Command::TransformCase(Case::Pascal));
    assert_eq!(t.line(15), "ΩmegaCase");
    t.assert_cursor(&[sel(15, 1, 15, 10)]);
    t.set_selections(&[sel(16, 1, 16, 9)]);
    t.run(Command::TransformCase(Case::Pascal));
    assert_eq!(t.line(16), "ДомТест");
    t.assert_cursor(&[sel(16, 1, 16, 8)]);
}
