//! VS Code's `shiftCommand.test.ts`, "Editor Commands - ShiftCommand":
//! indenting and outdenting lines (`IndentLines`, `Outdent`), with tabs of
//! 4 and indents of 4 as VS Code's helpers set them.

use crate::harness::*;
use forgo_lib_code::{Command, Options};

/// VS Code's helpers' options: tabs, both sizes 4.
fn options(use_tab_stops: bool) -> Options {
    Options {
        tab_size: 4,
        indent_size: 4,
        insert_spaces: false,
        use_tab_stops,
        ..Options::default()
    }
}

/// VS Code's `testCommand` with a `ShiftCommand`: `lines` with `selection`
/// indented (or outdented), giving `expected` and `after`.
#[track_caller]
fn run(
    unshift: bool,
    lines: &[&str],
    options: Options,
    selection: [usize; 4],
    expected: &[&str],
    after: [usize; 4],
) {
    let mut t = with_options(&lines.join("\n"), options);
    t.set_selections(&[selection]);
    t.run(if unshift {
        Command::Outdent
    } else {
        Command::IndentLines
    });
    assert_eq!(t.value(), expected.join("\n"));
    t.assert_cursor(&[after]);
}

#[track_caller]
fn shift(
    lines: &[&str],
    options: Options,
    selection: [usize; 4],
    expected: &[&str],
    after: [usize; 4],
) {
    run(false, lines, options, selection, expected, after);
}

#[track_caller]
fn unshift(
    lines: &[&str],
    options: Options,
    selection: [usize; 4],
    expected: &[&str],
    after: [usize; 4],
) {
    run(true, lines, options, selection, expected, after);
}

#[test]
fn bug_9503_shifting_without_any_selection() {
    shift(
        &[
            "My First Line",
            "\t\tMy Second Line",
            "    Third Line",
            "",
            "123",
        ],
        options(true),
        sel(1, 1, 1, 1),
        &[
            "\tMy First Line",
            "\t\tMy Second Line",
            "    Third Line",
            "",
            "123",
        ],
        sel(1, 2, 1, 2),
    );
}

#[test]
fn shift_on_single_line_selection_1() {
    shift(
        &[
            "My First Line",
            "\t\tMy Second Line",
            "    Third Line",
            "",
            "123",
        ],
        options(true),
        sel(1, 3, 1, 1),
        &[
            "\tMy First Line",
            "\t\tMy Second Line",
            "    Third Line",
            "",
            "123",
        ],
        sel(1, 4, 1, 1),
    );
}

#[test]
fn shift_on_single_line_selection_2() {
    shift(
        &[
            "My First Line",
            "\t\tMy Second Line",
            "    Third Line",
            "",
            "123",
        ],
        options(true),
        sel(1, 1, 1, 3),
        &[
            "\tMy First Line",
            "\t\tMy Second Line",
            "    Third Line",
            "",
            "123",
        ],
        sel(1, 1, 1, 4),
    );
}

#[test]
fn simple_shift() {
    shift(
        &[
            "My First Line",
            "\t\tMy Second Line",
            "    Third Line",
            "",
            "123",
        ],
        options(true),
        sel(1, 1, 2, 1),
        &[
            "\tMy First Line",
            "\t\tMy Second Line",
            "    Third Line",
            "",
            "123",
        ],
        sel(1, 1, 2, 1),
    );
}

#[test]
fn shifting_on_two_separate_lines() {
    shift(
        &[
            "My First Line",
            "\t\tMy Second Line",
            "    Third Line",
            "",
            "123",
        ],
        options(true),
        sel(1, 1, 2, 1),
        &[
            "\tMy First Line",
            "\t\tMy Second Line",
            "    Third Line",
            "",
            "123",
        ],
        sel(1, 1, 2, 1),
    );
    shift(
        &[
            "\tMy First Line",
            "\t\tMy Second Line",
            "    Third Line",
            "",
            "123",
        ],
        options(true),
        sel(2, 1, 3, 1),
        &[
            "\tMy First Line",
            "\t\t\tMy Second Line",
            "    Third Line",
            "",
            "123",
        ],
        sel(2, 1, 3, 1),
    );
}

#[test]
fn shifting_on_two_lines() {
    shift(
        &[
            "My First Line",
            "\t\tMy Second Line",
            "    Third Line",
            "",
            "123",
        ],
        options(true),
        sel(1, 2, 2, 2),
        &[
            "\tMy First Line",
            "\t\t\tMy Second Line",
            "    Third Line",
            "",
            "123",
        ],
        sel(1, 3, 2, 2),
    );
}

#[test]
fn shifting_on_two_lines_again() {
    shift(
        &[
            "My First Line",
            "\t\tMy Second Line",
            "    Third Line",
            "",
            "123",
        ],
        options(true),
        sel(2, 2, 1, 2),
        &[
            "\tMy First Line",
            "\t\t\tMy Second Line",
            "    Third Line",
            "",
            "123",
        ],
        sel(2, 2, 1, 3),
    );
}

#[test]
fn shifting_at_end_of_file() {
    shift(
        &[
            "My First Line",
            "\t\tMy Second Line",
            "    Third Line",
            "",
            "123",
        ],
        options(true),
        sel(4, 1, 5, 2),
        &[
            "My First Line",
            "\t\tMy Second Line",
            "    Third Line",
            "",
            "\t123",
        ],
        sel(4, 1, 5, 3),
    );
}

#[test]
fn issue_1120_tab_should_not_indent_empty_lines_in_a_multi_line_selection() {
    shift(
        &[
            "My First Line",
            "\t\tMy Second Line",
            "    Third Line",
            "",
            "123",
        ],
        options(true),
        sel(1, 1, 5, 2),
        &[
            "\tMy First Line",
            "\t\t\tMy Second Line",
            "\t\tThird Line",
            "",
            "\t123",
        ],
        sel(1, 1, 5, 3),
    );
    shift(
        &[
            "My First Line",
            "\t\tMy Second Line",
            "    Third Line",
            "",
            "123",
        ],
        options(true),
        sel(4, 1, 5, 1),
        &[
            "My First Line",
            "\t\tMy Second Line",
            "    Third Line",
            "\t",
            "123",
        ],
        sel(4, 1, 5, 1),
    );
}

#[test]
fn unshift_on_single_line_selection_1() {
    shift(
        &[
            "My First Line",
            "\t\tMy Second Line",
            "    Third Line",
            "",
            "123",
        ],
        options(true),
        sel(2, 3, 2, 1),
        &[
            "My First Line",
            "\t\t\tMy Second Line",
            "    Third Line",
            "",
            "123",
        ],
        sel(2, 3, 2, 1),
    );
}

#[test]
fn unshift_on_single_line_selection_2() {
    shift(
        &[
            "My First Line",
            "\t\tMy Second Line",
            "    Third Line",
            "",
            "123",
        ],
        options(true),
        sel(2, 1, 2, 3),
        &[
            "My First Line",
            "\t\t\tMy Second Line",
            "    Third Line",
            "",
            "123",
        ],
        sel(2, 1, 2, 3),
    );
}

#[test]
fn simple_unshift() {
    unshift(
        &[
            "My First Line",
            "\t\tMy Second Line",
            "    Third Line",
            "",
            "123",
        ],
        options(true),
        sel(1, 1, 2, 1),
        &[
            "My First Line",
            "\t\tMy Second Line",
            "    Third Line",
            "",
            "123",
        ],
        sel(1, 1, 2, 1),
    );
}

#[test]
fn unshifting_on_two_lines_1() {
    unshift(
        &[
            "My First Line",
            "\t\tMy Second Line",
            "    Third Line",
            "",
            "123",
        ],
        options(true),
        sel(1, 2, 2, 2),
        &[
            "My First Line",
            "\tMy Second Line",
            "    Third Line",
            "",
            "123",
        ],
        sel(1, 2, 2, 2),
    );
}

#[test]
fn unshifting_on_two_lines_2() {
    unshift(
        &[
            "My First Line",
            "\t\tMy Second Line",
            "    Third Line",
            "",
            "123",
        ],
        options(true),
        sel(2, 3, 2, 1),
        &[
            "My First Line",
            "\tMy Second Line",
            "    Third Line",
            "",
            "123",
        ],
        sel(2, 2, 2, 1),
    );
}

#[test]
fn unshifting_at_the_end_of_the_file() {
    unshift(
        &[
            "My First Line",
            "\t\tMy Second Line",
            "    Third Line",
            "",
            "123",
        ],
        options(true),
        sel(4, 1, 5, 2),
        &[
            "My First Line",
            "\t\tMy Second Line",
            "    Third Line",
            "",
            "123",
        ],
        sel(4, 1, 5, 2),
    );
}

#[test]
fn unshift_many_times_shift() {
    unshift(
        &[
            "My First Line",
            "\t\tMy Second Line",
            "    Third Line",
            "",
            "123",
        ],
        options(true),
        sel(1, 1, 5, 4),
        &["My First Line", "\tMy Second Line", "Third Line", "", "123"],
        sel(1, 1, 5, 4),
    );
    unshift(
        &["My First Line", "\tMy Second Line", "Third Line", "", "123"],
        options(true),
        sel(1, 1, 5, 4),
        &["My First Line", "My Second Line", "Third Line", "", "123"],
        sel(1, 1, 5, 4),
    );
    shift(
        &["My First Line", "My Second Line", "Third Line", "", "123"],
        options(true),
        sel(1, 1, 5, 4),
        &[
            "\tMy First Line",
            "\tMy Second Line",
            "\tThird Line",
            "",
            "\t123",
        ],
        sel(1, 1, 5, 5),
    );
}

#[test]
fn bug_9119_unshift_from_first_column_doesnt_work() {
    unshift(
        &[
            "My First Line",
            "\t\tMy Second Line",
            "    Third Line",
            "",
            "123",
        ],
        options(true),
        sel(2, 1, 2, 1),
        &[
            "My First Line",
            "\tMy Second Line",
            "    Third Line",
            "",
            "123",
        ],
        sel(2, 1, 2, 1),
    );
}

#[test]
fn issue_1620_a_line_indent_doesnt_handle_leading_whitespace_properly() {
    shift(
        &[
            "   Written | Numeric",
            "       one | 1",
            "       two | 2",
            "     three | 3",
            "      four | 4",
            "      five | 5",
            "       six | 6",
            "     seven | 7",
            "     eight | 8",
            "      nine | 9",
            "       ten | 10",
            "    eleven | 11",
            "",
        ],
        Options {
            tab_size: 4,
            indent_size: 4,
            insert_spaces: true,
            use_tab_stops: false,
            ..Options::default()
        },
        sel(1, 1, 13, 1),
        &[
            "       Written | Numeric",
            "           one | 1",
            "           two | 2",
            "         three | 3",
            "          four | 4",
            "          five | 5",
            "           six | 6",
            "         seven | 7",
            "         eight | 8",
            "          nine | 9",
            "           ten | 10",
            "        eleven | 11",
            "",
        ],
        sel(1, 1, 13, 1),
    );
}

#[test]
fn issue_1620_b_line_indent_doesnt_handle_leading_whitespace_properly() {
    unshift(
        &[
            "       Written | Numeric",
            "           one | 1",
            "           two | 2",
            "         three | 3",
            "          four | 4",
            "          five | 5",
            "           six | 6",
            "         seven | 7",
            "         eight | 8",
            "          nine | 9",
            "           ten | 10",
            "        eleven | 11",
            "",
        ],
        Options {
            tab_size: 4,
            indent_size: 4,
            insert_spaces: true,
            use_tab_stops: false,
            ..Options::default()
        },
        sel(1, 1, 13, 1),
        &[
            "   Written | Numeric",
            "       one | 1",
            "       two | 2",
            "     three | 3",
            "      four | 4",
            "      five | 5",
            "       six | 6",
            "     seven | 7",
            "     eight | 8",
            "      nine | 9",
            "       ten | 10",
            "    eleven | 11",
            "",
        ],
        sel(1, 1, 13, 1),
    );
}

#[test]
fn issue_1620_c_line_indent_doesnt_handle_leading_whitespace_properly() {
    unshift(
        &[
            "       Written | Numeric",
            "           one | 1",
            "           two | 2",
            "         three | 3",
            "          four | 4",
            "          five | 5",
            "           six | 6",
            "         seven | 7",
            "         eight | 8",
            "          nine | 9",
            "           ten | 10",
            "        eleven | 11",
            "",
        ],
        Options {
            tab_size: 4,
            indent_size: 4,
            insert_spaces: false,
            use_tab_stops: false,
            ..Options::default()
        },
        sel(1, 1, 13, 1),
        &[
            "   Written | Numeric",
            "       one | 1",
            "       two | 2",
            "     three | 3",
            "      four | 4",
            "      five | 5",
            "       six | 6",
            "     seven | 7",
            "     eight | 8",
            "      nine | 9",
            "       ten | 10",
            "    eleven | 11",
            "",
        ],
        sel(1, 1, 13, 1),
    );
}

#[test]
fn issue_1620_d_line_indent_doesnt_handle_leading_whitespace_properly() {
    unshift(
        &[
            "\t   Written | Numeric",
            "\t       one | 1",
            "\t       two | 2",
            "\t     three | 3",
            "\t      four | 4",
            "\t      five | 5",
            "\t       six | 6",
            "\t     seven | 7",
            "\t     eight | 8",
            "\t      nine | 9",
            "\t       ten | 10",
            "\t    eleven | 11",
            "",
        ],
        Options {
            tab_size: 4,
            indent_size: 4,
            insert_spaces: true,
            use_tab_stops: false,
            ..Options::default()
        },
        sel(1, 1, 13, 1),
        &[
            "   Written | Numeric",
            "       one | 1",
            "       two | 2",
            "     three | 3",
            "      four | 4",
            "      five | 5",
            "       six | 6",
            "     seven | 7",
            "     eight | 8",
            "      nine | 9",
            "       ten | 10",
            "    eleven | 11",
            "",
        ],
        sel(1, 1, 13, 1),
    );
}

#[test]
fn issue_microsoft_monaco_editor_443_indentation_of_a_single_row_deletes_selected_text_in_some_cases()
 {
    shift(
        &["Hello world!", "another line"],
        Options {
            tab_size: 4,
            indent_size: 4,
            insert_spaces: false,
            use_tab_stops: true,
            ..Options::default()
        },
        sel(1, 1, 1, 13),
        &["\tHello world!", "another line"],
        sel(1, 1, 1, 14),
    );
}

/// "bug #16815: Shift+Tab doesn't go back to tabstop": a line's
/// indentation, then how many indents it has outdented and indented, with
/// spaces and with tabs.
#[test]
fn bug_16815_shift_tab_doesn_t_go_back_to_tabstop() {
    let cases = [
        ("", 0, 1),
        ("\t", 0, 2),
        (" ", 0, 1),
        (" \t", 0, 2),
        ("  ", 0, 1),
        ("  \t", 0, 2),
        ("   ", 0, 1),
        ("   \t", 0, 2),
        ("    ", 0, 2),
        ("\t\t", 1, 3),
        ("\t ", 1, 2),
        ("\t \t", 1, 3),
        ("\t  ", 1, 2),
        ("\t  \t", 1, 3),
        ("\t   ", 1, 2),
        ("\t   \t", 1, 3),
        ("\t    ", 1, 3),
        (" \t\t", 1, 3),
        (" \t ", 1, 2),
        (" \t \t", 1, 3),
        (" \t  ", 1, 2),
        (" \t  \t", 1, 3),
        (" \t   ", 1, 2),
        (" \t   \t", 1, 3),
        (" \t    ", 1, 3),
        ("  \t\t", 1, 3),
        ("  \t ", 1, 2),
        ("  \t \t", 1, 3),
        ("  \t  ", 1, 2),
        ("  \t  \t", 1, 3),
        ("  \t   ", 1, 2),
        ("  \t   \t", 1, 3),
        ("  \t    ", 1, 3),
        ("   \t\t", 1, 3),
        ("   \t ", 1, 2),
        ("   \t \t", 1, 3),
        ("   \t  ", 1, 2),
        ("   \t  \t", 1, 3),
        ("   \t   ", 1, 2),
        ("   \t   \t", 1, 3),
        ("   \t    ", 1, 3),
        ("    \t", 1, 3),
        ("     ", 1, 2),
        ("     \t", 1, 3),
        ("      ", 1, 2),
        ("      \t", 1, 3),
        ("       ", 1, 2),
        ("       \t", 1, 3),
        ("        ", 1, 3),
        ("         ", 2, 3),
    ];
    for (indentation, outdented, indented) in cases {
        for insert_spaces in [true, false] {
            let one = if insert_spaces { "    " } else { "\t" };
            let options = Options {
                tab_size: 4,
                indent_size: 4,
                insert_spaces,
                ..Options::default()
            };
            let line = format!("{indentation}aaa");
            for (unshift, count) in [(true, outdented), (false, indented)] {
                let mut t = with_options(&line, options.clone());
                t.set_selections(&[sel(1, 1, 2, 1)]);
                t.run(if unshift {
                    Command::Outdent
                } else {
                    Command::IndentLines
                });
                let expected = format!("{}aaa", one.repeat(count));
                assert_eq!(
                    t.value(),
                    expected,
                    "{indentation:?} {unshift} {insert_spaces}"
                );
            }
        }
    }
}

/// VS Code's `DocBlockCommentMode`: brackets, and JavaScript's on-enter
/// rules (`javascriptOnEnterRules`).
const DOC_BLOCK_COMMENTS: &str = r#"{"brackets": [["(", ")"], ["{", "}"], ["[", "]"]], "onEnterRules": [{"beforeText": "^\\s*\\/\\*\\*(?!\\/)([^\\*]|\\*(?!\\/))*$", "afterText": "^\\s*\\*\\/$", "action": {"indent": "indentOutdent", "appendText": " * "}}, {"beforeText": "^\\s*\\/\\*\\*(?!\\/)([^\\*]|\\*(?!\\/))*$", "action": {"indent": "none", "appendText": " * "}}, {"beforeText": "^(\\t|[ ])*[ ]\\*([ ]([^\\*]|\\*(?!\\/))*)?$", "previousLineText": "(?=^(\\s*(\\/\\*\\*|\\*)).*)(?=(?!(\\s*\\*\\/)))", "action": {"indent": "none", "appendText": "* "}}, {"beforeText": "^(\\t|[ ])*[ ]\\*\\/\\s*$", "action": {"indent": "none", "removeText": 1}}, {"beforeText": "^(\\t|[ ])*[ ]\\*[^/]*\\*\\/\\s*$", "action": {"indent": "none", "removeText": 1}}, {"beforeText": "^\\s*(\\bcase\\s.+:|\\bdefault:)$", "afterText": "^(?!\\s*(\\bcase\\b|\\bdefault\\b))", "action": {"indent": "indent"}}, {"previousLineText": "^\\s*(((else ?)?if|for|while)\\s*\\(.*\\)\\s*|else\\s*)$", "beforeText": "^\\s+([^{i\\s]|i(?!f\\b))", "action": {"indent": "outdent"}}, {"beforeText": "^.*\\([^\\)]*$", "afterText": "^\\s*\\).*$", "action": {"indent": "indentOutdent", "appendText": "\t"}}, {"beforeText": "^.*\\{[^\\}]*$", "afterText": "^\\s*\\}.*$", "action": {"indent": "indentOutdent", "appendText": "\t"}}, {"beforeText": "^.*\\[[^\\]]*$", "afterText": "^\\s*\\].*$", "action": {"indent": "indentOutdent", "appendText": "\t"}}]}"#;

/// `run` in `DocBlockCommentMode`, with tab stops.
#[track_caller]
fn run_doc(
    unshift: bool,
    lines: &[&str],
    selection: [usize; 4],
    expected: &[&str],
    after: [usize; 4],
) {
    let language = language(DOC_BLOCK_COMMENTS, "[]");
    let mut t = with_language(language, &lines.join("\n"), options(true));
    t.set_selections(&[selection]);
    t.run(if unshift {
        Command::Outdent
    } else {
        Command::IndentLines
    });
    assert_eq!(t.value(), expected.join("\n"));
    t.assert_cursor(&[after]);
}

#[test]
fn issue_348_indenting_around_doc_block_comments() {
    let plain = ["", "/**", " * a doc comment", " */", "function hello() {}"];
    let indented = [
        "",
        "\t/**",
        "\t * a doc comment",
        "\t */",
        "\tfunction hello() {}",
    ];
    let mut blank_indented = indented;
    blank_indented[0] = "\t";
    run_doc(false, &plain, sel(1, 1, 5, 20), &indented, sel(1, 1, 5, 21));
    run_doc(true, &plain, sel(1, 1, 5, 20), &plain, sel(1, 1, 5, 20));
    run_doc(
        true,
        &blank_indented,
        sel(1, 1, 5, 21),
        &plain,
        sel(1, 1, 5, 20),
    );
}

#[test]
fn issue_1609_wrong_indentation_of_block_comments() {
    run_doc(
        false,
        &[
            "",
            "/**",
            " * test",
            " *",
            " * @type {number}",
            " */",
            "var foo = 0;",
        ],
        sel(1, 1, 7, 13),
        &[
            "",
            "\t/**",
            "\t * test",
            "\t *",
            "\t * @type {number}",
            "\t */",
            "\tvar foo = 0;",
        ],
        sel(1, 1, 7, 14),
    );
}
