//! VS Code's `moveLinesCommand.test.ts`: "Editor Contrib - Move Lines
//! Command" (`MoveLinesUp`, `MoveLinesDown`), and its suites for moved
//! lines re-indented by indentation rules and on-enter rules.

use crate::harness::*;
use forgo_lib_code::{Command, Options};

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

/// VS Code's `IndentRulesMode`.
const INDENT_RULES: &str = r#"{"indentationRules": {"decreaseIndentPattern": "^\\s*((?!\\S.*\\/[*]).*[*]\\/\\s*)?[})\\]]|^\\s*(case\\b.*|default):\\s*(\\/\\/.*|\\/[*].*[*]\\/\\s*)?$", "increaseIndentPattern": "(\\{[^}\"'`]*|\\([^)\"']*|\\[[^\\]\"']*|^\\s*(\\{\\}|\\(\\)|\\[\\]|(case\\b.*|default):))\\s*(\\/\\/.*|\\/[*].*[*]\\/\\s*)?$", "indentNextLinePattern": "^\\s*(for|while|if|else)\\b(?!.*[;{}]\\s*(\\/\\/.*|\\/[*].*[*]\\/\\s*)?$)", "unIndentedLinePattern": "^(?!.*([;{}]|\\S:)\\s*(\\/\\/.*|\\/[*].*[*]\\/\\s*)?$)(?!.*(\\{[^}\"']*|\\([^)\"']*|\\[[^\\]\"']*|^\\s*(\\{\\}|\\(\\)|\\[\\]|(case\\b.*|default):))\\s*(\\/\\/.*|\\/[*].*[*]\\/\\s*)?$)(?!^\\s*((?!\\S.*\\/[*]).*[*]\\/\\s*)?[})\\]]|^\\s*(case\\b.*|default):\\s*(\\/\\/.*|\\/[*].*[*]\\/\\s*)?$)(?!^\\s*(for|while|if|else)\\b(?!.*[;{}]\\s*(\\/\\/.*|\\/[*].*[*]\\/\\s*)?$))"}}"#;

/// VS Code's `testMoveLinesUpWithIndentCommand` and `…Down…`.
#[track_caller]
fn check_ruled(
    configuration: &str,
    command: Command,
    lines: &[&str],
    selection: [usize; 4],
    expected: &[&str],
    after: [usize; 4],
) {
    let text = lines.join("\n");
    let mut t = with_language(language(configuration, "[]"), &text, Options::default());
    t.set_selections(&[selection]);
    t.run(command);
    assert_eq!(t.value(), expected.join("\n"));
    t.assert_cursor(&[after]);
}

#[test]
fn issue_117255_moving_lines_preserves_a_selection_ending_at_the_next_line() {
    let original = ["foo;", "", "foo: {", "}"];
    let moved = ["foo: {", "    foo;", "    ", "}"];
    for (before, after) in [
        (sel(1, 1, 3, 1), sel(2, 5, 4, 1)),
        (sel(3, 1, 1, 1), sel(4, 1, 2, 5)),
    ] {
        let down = Command::MoveLinesDown;
        check_ruled(INDENT_RULES, down, &original, before, &moved, after);
        let up = Command::MoveLinesUp;
        check_ruled(INDENT_RULES, up, &moved, after, &original, before);
    }
}

#[test]
fn moving_lines_preserves_a_selection_ending_within_removed_indentation() {
    check_ruled(
        INDENT_RULES,
        Command::MoveLinesUp,
        &["if (true) {", "    foo;", "    bar;", "}"],
        sel(2, 5, 3, 3),
        &["foo;", "bar;", "if (true) {", "}"],
        sel(1, 1, 2, 2),
    );
}

#[test]
fn first_line_indentation_adjust_to_0() {
    check_ruled(
        INDENT_RULES,
        Command::MoveLinesUp,
        &["class X {", "\tz = 2", "}"],
        sel(2, 1, 2, 1),
        &["z = 2", "class X {", "}"],
        sel(1, 1, 1, 1),
    );
}

#[test]
fn move_lines_across_block() {
    check_ruled(
        INDENT_RULES,
        Command::MoveLinesDown,
        &[
            "const value = 2;",
            "const standardLanguageDescriptions = [",
            "    {",
            "        diagnosticSource: 'js',",
            "    }",
            "];",
        ],
        sel(1, 1, 1, 1),
        &[
            "const standardLanguageDescriptions = [",
            "    const value = 2;",
            "    {",
            "        diagnosticSource: 'js',",
            "    }",
            "];",
        ],
        sel(2, 5, 2, 5),
    );
}

#[test]
fn issue_54829_move_block_across_block() {
    let configuration = r#"{
        "indentationRules": {
            "decreaseIndentPattern": "^\\s*\\[$",
            "increaseIndentPattern": "^\\s*\\]$"
        },
        "brackets": [["{", "}"]]
    }"#;
    check_ruled(
        configuration,
        Command::MoveLinesDown,
        &[
            "if (true) {",
            "    if (false) {",
            "        if (1) {",
            "            console.log('b');",
            "        }",
            "        console.log('a');",
            "    }",
            "}",
        ],
        sel(3, 9, 5, 10),
        &[
            "if (true) {",
            "    if (false) {",
            "        console.log('a');",
            "        if (1) {",
            "            console.log('b');",
            "        }",
            "    }",
            "}",
        ],
        sel(4, 9, 6, 10),
    );
}

/// Not VS Code's: cursors on neighbouring lines re-indent as one block,
/// each keeping its place, and moving back undoes it.
#[test]
fn neighbouring_cursors_re_indent_as_one_block() {
    let (out, into) = ("a;\nb;\nif {\n}", "if {\n    a;\n    b;\n}");
    let mut t = with_language(language(INDENT_RULES, "[]"), out, Options::default());
    t.set_selections(&[pos(2, 2), pos(1, 3)]);
    t.run(Command::MoveLinesDown);
    assert_eq!(t.value(), into);
    t.assert_cursor(&[pos(3, 6), pos(2, 7)]);
    t.run(Command::MoveLinesUp);
    assert_eq!(t.value(), out);
    t.assert_cursor(&[pos(2, 2), pos(1, 3)]);
    t.undo();
    assert_eq!(t.value(), into);
    t.assert_cursor(&[pos(3, 6), pos(2, 7)]);
}
