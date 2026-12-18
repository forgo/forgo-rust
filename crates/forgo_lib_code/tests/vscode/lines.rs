//! VS Code's `linesOperations.test.ts`, "Editor Contrib - Line Operations":
//! so far the cases of indenting lines (`IndentLines`).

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
