//! VS Code's `linesOperations.test.ts`, "Editor Contrib - Line Operations":
//! deleting to a line's start or end (`DeleteAllLeft`, `DeleteAllRight`),
//! joining lines (`JoinLines`), transposing (`Transpose`), inserting lines
//! (`InsertLineBefore`, `InsertLineAfter`), indenting (`IndentLines`) and
//! deleting lines (`DeleteLines`). Sorting, reversing, removing duplicates
//! and changing case come next.

use crate::harness::*;
use forgo_lib_code::{Command, Options};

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
