//! VS Code's `lineCommentCommand.test.ts` and `blockCommentCommand.test.ts`:
//! lines commented and uncommented (`ToggleLineComment`, `AddLineComment`),
//! and selections put in block comments and taken out
//! (`ToggleBlockComment`). Left out: two cases of a language embedded in
//! another, and `_analyzeLines`, which tests a step ours doesn't have.

use crate::harness::*;
use forgo_lib_code::{Command, Options};

const BOTH: &str =
    r##"{ "comments": { "lineComment": "!@#", "blockComment": ["<!@#", "#@!>"] } }"##;
const FIRST_COLUMN: &str = r##"{ "comments": {
    "lineComment": { "comment": "!@#", "noIndent": true }, "blockComment": ["<!@#", "#@!>"]
} }"##;
const PARENS: &str = r#"{ "comments": { "lineComment": "", "blockComment": ["(", ")"] } }"#;
const BLOCK_ONLY: &str =
    r##"{ "comments": { "lineComment": null, "blockComment": ["<!@#", "#@!>"] } }"##;
const SLASHES: &str = r#"{ "comments": { "lineComment": "//", "blockComment": ["/*", "*/"] } }"#;
const BLOCK: &str = r##"{ "comments": { "lineComment": "!@#", "blockComment": ["<0", "0>"] } }"##;

fn every_line() -> Options {
    Options {
        comment_skips_blank_lines: false,
        ..Options::default()
    }
}

fn no_space() -> Options {
    Options {
        comment_space: false,
        ..Options::default()
    }
}

/// VS Code's `testCommand` in a language of `configuration`.
#[track_caller]
fn run(
    command: Command,
    configuration: &str,
    options: Options,
    lines: &[&str],
    selection: [usize; 4],
    expected: &[&str],
    after: [usize; 4],
) {
    let mut t = with_language(language(configuration, "[]"), &lines.join("\n"), options);
    t.set_selections(&[selection]);
    t.run(command);
    assert_eq!(t.value(), expected.join("\n"));
    t.assert_cursor(&[after]);
}

#[track_caller]
fn line(lines: &[&str], selection: [usize; 4], expected: &[&str], after: [usize; 4]) {
    run(
        Command::ToggleLineComment,
        BOTH,
        Options::default(),
        lines,
        selection,
        expected,
        after,
    );
}

#[track_caller]
fn add_line(lines: &[&str], selection: [usize; 4], expected: &[&str], after: [usize; 4]) {
    run(
        Command::AddLineComment,
        BOTH,
        Options::default(),
        lines,
        selection,
        expected,
        after,
    );
}

#[track_caller]
fn line_first_column(lines: &[&str], selection: [usize; 4], expected: &[&str], after: [usize; 4]) {
    run(
        Command::ToggleLineComment,
        FIRST_COLUMN,
        Options::default(),
        lines,
        selection,
        expected,
        after,
    );
}

#[track_caller]
fn line_every(lines: &[&str], selection: [usize; 4], expected: &[&str], after: [usize; 4]) {
    run(
        Command::ToggleLineComment,
        BOTH,
        every_line(),
        lines,
        selection,
        expected,
        after,
    );
}

#[track_caller]
fn line_as_block(lines: &[&str], selection: [usize; 4], expected: &[&str], after: [usize; 4]) {
    run(
        Command::ToggleLineComment,
        PARENS,
        Options::default(),
        lines,
        selection,
        expected,
        after,
    );
}

#[track_caller]
fn line_as_block_2(lines: &[&str], selection: [usize; 4], expected: &[&str], after: [usize; 4]) {
    run(
        Command::ToggleLineComment,
        BLOCK_ONLY,
        Options::default(),
        lines,
        selection,
        expected,
        after,
    );
}

#[track_caller]
fn line_mixed(lines: &[&str], selection: [usize; 4], expected: &[&str], after: [usize; 4]) {
    run(
        Command::ToggleLineComment,
        SLASHES,
        Options::default(),
        lines,
        selection,
        expected,
        after,
    );
}

#[track_caller]
fn block(lines: &[&str], selection: [usize; 4], expected: &[&str], after: [usize; 4]) {
    run(
        Command::ToggleBlockComment,
        BLOCK,
        Options::default(),
        lines,
        selection,
        expected,
        after,
    );
}

#[test]
fn comment_single_line() {
    line(
        &["some text", "\tsome more text"],
        sel(1, 1, 1, 1),
        &["!@# some text", "\tsome more text"],
        sel(1, 5, 1, 5),
    );
}

#[test]
fn comment_with_token_column_fixed() {
    line_first_column(
        &["some text", "\tsome more text"],
        sel(2, 1, 2, 1),
        &["some text", "!@# \tsome more text"],
        sel(2, 5, 2, 5),
    );
}

#[test]
fn detects_indentation() {
    line(
        &["\tsome text", "\tsome more text"],
        sel(2, 2, 1, 1),
        &["\t!@# some text", "\t!@# some more text"],
        sel(2, 2, 1, 1),
    );
}

#[test]
fn detects_mixed_indentation() {
    line(
        &["\tsome text", "    some more text"],
        sel(2, 2, 1, 1),
        &["\t!@# some text", "    !@# some more text"],
        sel(2, 2, 1, 1),
    );
}

#[test]
fn ignores_whitespace_lines() {
    line(
        &["\tsome text", "\t   ", "", "\tsome more text"],
        sel(4, 2, 1, 1),
        &["\t!@# some text", "\t   ", "", "\t!@# some more text"],
        sel(4, 2, 1, 1),
    );
}

#[test]
fn removes_its_own() {
    line(
        &["\t!@# some text", "\t   ", "\t\t!@# some more text"],
        sel(3, 2, 1, 1),
        &["\tsome text", "\t   ", "\t\tsome more text"],
        sel(3, 2, 1, 1),
    );
}

#[test]
fn works_in_only_whitespace() {
    line(
        &["\t    ", "\t", "\t\tsome more text"],
        sel(3, 1, 1, 1),
        &["\t!@#     ", "\t!@# ", "\t\tsome more text"],
        sel(3, 1, 1, 1),
    );
}

#[test]
fn bug_9697_whitespace_before_comment_token() {
    line(
        &["\t !@#first", "\tsecond line"],
        sel(1, 1, 1, 1),
        &["\t first", "\tsecond line"],
        sel(1, 1, 1, 1),
    );
}

#[test]
fn bug_10162_line_comment_before_caret() {
    line(
        &["first!@#", "\tsecond line"],
        sel(1, 1, 1, 1),
        &["!@# first!@#", "\tsecond line"],
        sel(1, 5, 1, 5),
    );
}

#[test]
fn comment_single_line_leading_whitespace() {
    line(
        &["first!@#", "\tsecond line"],
        sel(2, 3, 2, 1),
        &["first!@#", "\t!@# second line"],
        sel(2, 7, 2, 1),
    );
}

#[test]
fn ignores_invisible_selection() {
    line(
        &[
            "first",
            "\tsecond line",
            "third line",
            "fourth line",
            "fifth",
        ],
        sel(2, 1, 1, 1),
        &[
            "!@# first",
            "\tsecond line",
            "third line",
            "fourth line",
            "fifth",
        ],
        sel(2, 1, 1, 5),
    );
}

#[test]
fn multiple_lines() {
    line(
        &[
            "first",
            "\tsecond line",
            "third line",
            "fourth line",
            "fifth",
        ],
        sel(2, 4, 1, 1),
        &[
            "!@# first",
            "!@# \tsecond line",
            "third line",
            "fourth line",
            "fifth",
        ],
        sel(2, 8, 1, 5),
    );
}

#[test]
fn multiple_modes_on_multiple_lines() {
    line(
        &[
            "first",
            "\tsecond line",
            "third line",
            "fourth line",
            "fifth",
        ],
        sel(4, 4, 3, 1),
        &[
            "first",
            "\tsecond line",
            "!@# third line",
            "!@# fourth line",
            "fifth",
        ],
        sel(4, 8, 3, 5),
    );
}

#[test]
fn toggle_single_line() {
    line(
        &[
            "first",
            "\tsecond line",
            "third line",
            "fourth line",
            "fifth",
        ],
        sel(1, 1, 1, 1),
        &[
            "!@# first",
            "\tsecond line",
            "third line",
            "fourth line",
            "fifth",
        ],
        sel(1, 5, 1, 5),
    );
    line(
        &[
            "!@# first",
            "\tsecond line",
            "third line",
            "fourth line",
            "fifth",
        ],
        sel(1, 4, 1, 4),
        &[
            "first",
            "\tsecond line",
            "third line",
            "fourth line",
            "fifth",
        ],
        sel(1, 1, 1, 1),
    );
}

#[test]
fn toggle_multiple_lines() {
    line(
        &[
            "first",
            "\tsecond line",
            "third line",
            "fourth line",
            "fifth",
        ],
        sel(2, 4, 1, 1),
        &[
            "!@# first",
            "!@# \tsecond line",
            "third line",
            "fourth line",
            "fifth",
        ],
        sel(2, 8, 1, 5),
    );
    line(
        &[
            "!@# first",
            "!@# \tsecond line",
            "third line",
            "fourth line",
            "fifth",
        ],
        sel(2, 7, 1, 4),
        &[
            "first",
            "\tsecond line",
            "third line",
            "fourth line",
            "fifth",
        ],
        sel(2, 3, 1, 1),
    );
}

#[test]
fn issue_5964_ctrl_to_create_comment_when_cursor_is_at_the_beginning_of_the_line_puts_the_cursor_in_a_strange_position()
 {
    line(
        &[
            "first",
            "\tsecond line",
            "third line",
            "fourth line",
            "fifth",
        ],
        sel(1, 1, 1, 1),
        &[
            "!@# first",
            "\tsecond line",
            "third line",
            "fourth line",
            "fifth",
        ],
        sel(1, 5, 1, 5),
    );
}

#[test]
fn issue_35673_comment_hotkeys_throws_the_cursor_before_the_comment() {
    line(
        &[
            "first",
            "",
            "\tsecond line",
            "third line",
            "fourth line",
            "fifth",
        ],
        sel(2, 1, 2, 1),
        &[
            "first",
            "!@# ",
            "\tsecond line",
            "third line",
            "fourth line",
            "fifth",
        ],
        sel(2, 5, 2, 5),
    );
    line(
        &[
            "first",
            "\t",
            "\tsecond line",
            "third line",
            "fourth line",
            "fifth",
        ],
        sel(2, 2, 2, 2),
        &[
            "first",
            "\t!@# ",
            "\tsecond line",
            "third line",
            "fourth line",
            "fifth",
        ],
        sel(2, 6, 2, 6),
    );
}

#[test]
fn issue_2837_add_line_comment_fault_when_blank_lines_involved() {
    add_line(
        &[
            "    if displayName == \"\":",
            "        displayName = groupName",
            "    description = getAttr(attributes, \"description\")",
            "    mailAddress = getAttr(attributes, \"mail\")",
            "",
            "    print \"||Group name|%s|\" % displayName",
            "    print \"||Description|%s|\" % description",
            "    print \"||Email address|[mailto:%s]|\" % mailAddress`",
        ],
        sel(1, 1, 8, 56),
        &[
            "    !@# if displayName == \"\":",
            "    !@#     displayName = groupName",
            "    !@# description = getAttr(attributes, \"description\")",
            "    !@# mailAddress = getAttr(attributes, \"mail\")",
            "",
            "    !@# print \"||Group name|%s|\" % displayName",
            "    !@# print \"||Description|%s|\" % description",
            "    !@# print \"||Email address|[mailto:%s]|\" % mailAddress`",
        ],
        sel(1, 1, 8, 60),
    );
}

#[test]
fn issue_47004_toggle_comments_shouldnt_move_cursor() {
    add_line(
        &["    A line", "    Another line"],
        sel(2, 7, 1, 1),
        &["    !@# A line", "    !@# Another line"],
        sel(2, 11, 1, 1),
    );
}

#[test]
fn not_ignoring_empty_lines_does_not_ignore_whitespace_lines() {
    line_every(
        &["\tsome text", "\t   ", "", "\tsome more text"],
        sel(4, 2, 1, 1),
        &[
            "!@# \tsome text",
            "!@# \t   ",
            "!@# ",
            "!@# \tsome more text",
        ],
        sel(4, 6, 1, 5),
    );
}

#[test]
fn not_ignoring_empty_lines_removes_its_own() {
    line_every(
        &["\t!@# some text", "\t   ", "\t\t!@# some more text"],
        sel(3, 2, 1, 1),
        &["\tsome text", "\t   ", "\t\tsome more text"],
        sel(3, 2, 1, 1),
    );
}

#[test]
fn not_ignoring_empty_lines_works_in_only_whitespace() {
    line_every(
        &["\t    ", "\t", "\t\tsome more text"],
        sel(3, 1, 1, 1),
        &["\t!@#     ", "\t!@# ", "\t\tsome more text"],
        sel(3, 1, 1, 1),
    );
}

#[test]
fn not_ignoring_empty_lines_comments_single_line() {
    line_every(
        &["some text", "\tsome more text"],
        sel(1, 1, 1, 1),
        &["!@# some text", "\tsome more text"],
        sel(1, 5, 1, 5),
    );
}

#[test]
fn not_ignoring_empty_lines_detects_indentation() {
    line_every(
        &["\tsome text", "\tsome more text"],
        sel(2, 2, 1, 1),
        &["\t!@# some text", "\t!@# some more text"],
        sel(2, 2, 1, 1),
    );
}

#[test]
fn fall_back_to_block_comment_command() {
    line_as_block(
        &[
            "first",
            "\tsecond line",
            "third line",
            "fourth line",
            "fifth",
        ],
        sel(1, 1, 1, 1),
        &[
            "( first )",
            "\tsecond line",
            "third line",
            "fourth line",
            "fifth",
        ],
        sel(1, 3, 1, 3),
    );
}

#[test]
fn fall_back_to_block_comment_command_toggle() {
    line_as_block(
        &[
            "(first)",
            "\tsecond line",
            "third line",
            "fourth line",
            "fifth",
        ],
        sel(1, 7, 1, 2),
        &[
            "first",
            "\tsecond line",
            "third line",
            "fourth line",
            "fifth",
        ],
        sel(1, 6, 1, 1),
    );
}

#[test]
fn bug_9513_expand_single_line_to_uncomment_auto_block() {
    line_as_block(
        &[
            "first",
            "\tsecond line",
            "third line",
            "fourth line",
            "fifth",
        ],
        sel(1, 1, 1, 1),
        &[
            "( first )",
            "\tsecond line",
            "third line",
            "fourth line",
            "fifth",
        ],
        sel(1, 3, 1, 3),
    );
}

#[test]
fn bug_9691_always_expand_selection_to_line_boundaries() {
    line_as_block(
        &[
            "first",
            "\tsecond line",
            "third line",
            "fourth line",
            "fifth",
        ],
        sel(3, 2, 1, 3),
        &[
            "( first",
            "\tsecond line",
            "third line )",
            "fourth line",
            "fifth",
        ],
        sel(3, 2, 1, 5),
    );
    line_as_block(
        &[
            "(first",
            "\tsecond line",
            "third line)",
            "fourth line",
            "fifth",
        ],
        sel(3, 11, 1, 2),
        &[
            "first",
            "\tsecond line",
            "third line",
            "fourth line",
            "fifth",
        ],
        sel(3, 11, 1, 1),
    );
}

#[test]
fn no_selection_uses_indentation() {
    line_as_block_2(
        &[
            "\t\tfirst\t    ",
            "\t\tsecond line",
            "\tthird line",
            "fourth line",
            "\t\t<!@#fifth#@!>\t\t",
        ],
        sel(1, 1, 1, 1),
        &[
            "\t\t<!@# first\t     #@!>",
            "\t\tsecond line",
            "\tthird line",
            "fourth line",
            "\t\t<!@#fifth#@!>\t\t",
        ],
        sel(1, 1, 1, 1),
    );
    line_as_block_2(
        &[
            "\t\t<!@#first\t    #@!>",
            "\t\tsecond line",
            "\tthird line",
            "fourth line",
            "\t\t<!@#fifth#@!>\t\t",
        ],
        sel(1, 1, 1, 1),
        &[
            "\t\tfirst\t   ",
            "\t\tsecond line",
            "\tthird line",
            "fourth line",
            "\t\t<!@#fifth#@!>\t\t",
        ],
        sel(1, 1, 1, 1),
    );
}

#[test]
fn can_remove() {
    line_as_block_2(
        &[
            "\t\tfirst\t    ",
            "\t\tsecond line",
            "\tthird line",
            "fourth line",
            "\t\t<!@#fifth#@!>\t\t",
        ],
        sel(5, 1, 5, 1),
        &[
            "\t\tfirst\t    ",
            "\t\tsecond line",
            "\tthird line",
            "fourth line",
            "\t\tfifth\t\t",
        ],
        sel(5, 1, 5, 1),
    );
    line_as_block_2(
        &[
            "\t\tfirst\t    ",
            "\t\tsecond line",
            "\tthird line",
            "fourth line",
            "\t\t<!@#fifth#@!>\t\t",
        ],
        sel(5, 3, 5, 3),
        &[
            "\t\tfirst\t    ",
            "\t\tsecond line",
            "\tthird line",
            "fourth line",
            "\t\tfifth\t\t",
        ],
        sel(5, 3, 5, 3),
    );
    line_as_block_2(
        &[
            "\t\tfirst\t    ",
            "\t\tsecond line",
            "\tthird line",
            "fourth line",
            "\t\t<!@#fifth#@!>\t\t",
        ],
        sel(5, 4, 5, 4),
        &[
            "\t\tfirst\t    ",
            "\t\tsecond line",
            "\tthird line",
            "fourth line",
            "\t\tfifth\t\t",
        ],
        sel(5, 3, 5, 3),
    );
    line_as_block_2(
        &[
            "\t\tfirst\t    ",
            "\t\tsecond line",
            "\tthird line",
            "fourth line",
            "\t\t<!@#fifth#@!>\t\t",
        ],
        sel(5, 16, 5, 3),
        &[
            "\t\tfirst\t    ",
            "\t\tsecond line",
            "\tthird line",
            "fourth line",
            "\t\tfifth\t\t",
        ],
        sel(5, 8, 5, 3),
    );
    line_as_block_2(
        &[
            "\t\tfirst\t    ",
            "\t\tsecond line",
            "\tthird line",
            "fourth line",
            "\t\t<!@#fifth#@!>\t\t",
        ],
        sel(5, 12, 5, 7),
        &[
            "\t\tfirst\t    ",
            "\t\tsecond line",
            "\tthird line",
            "fourth line",
            "\t\tfifth\t\t",
        ],
        sel(5, 8, 5, 3),
    );
    line_as_block_2(
        &[
            "\t\tfirst\t    ",
            "\t\tsecond line",
            "\tthird line",
            "fourth line",
            "\t\t<!@#fifth#@!>\t\t",
        ],
        sel(5, 18, 5, 18),
        &[
            "\t\tfirst\t    ",
            "\t\tsecond line",
            "\tthird line",
            "fourth line",
            "\t\tfifth\t\t",
        ],
        sel(5, 10, 5, 10),
    );
}

#[test]
fn issue_993_remove_comment_does_not_work_consistently_in_html() {
    line_as_block_2(
        &["     asd qwe", "     asd qwe", ""],
        sel(1, 1, 3, 1),
        &["     <!@# asd qwe", "     asd qwe #@!>", ""],
        sel(1, 1, 3, 1),
    );
    line_as_block_2(
        &["     <!@#asd qwe", "     asd qwe#@!>", ""],
        sel(1, 1, 3, 1),
        &["     asd qwe", "     asd qwe", ""],
        sel(1, 1, 3, 1),
    );
}

#[test]
fn issue_24047_part_1_commenting_code_in_jsx_files() {
    line_mixed(
        &[
            "import React from 'react';",
            "const Loader = () => (",
            "  <div>",
            "    Loading...",
            "  </div>",
            ");",
            "export default Loader;",
        ],
        sel(1, 1, 7, 22),
        &[
            "// import React from 'react';",
            "// const Loader = () => (",
            "//   <div>",
            "//     Loading...",
            "//   </div>",
            "// );",
            "// export default Loader;",
        ],
        sel(1, 4, 7, 25),
    );
}

#[test]
fn block_empty_selection_wraps_itself() {
    block(
        &[
            "first",
            "\tsecond line",
            "third line",
            "fourth line",
            "fifth",
        ],
        sel(1, 3, 1, 3),
        &[
            "fi<0  0>rst",
            "\tsecond line",
            "third line",
            "fourth line",
            "fifth",
        ],
        sel(1, 6, 1, 6),
    );
}

#[test]
fn block_invisible_selection_ignored() {
    block(
        &[
            "first",
            "\tsecond line",
            "third line",
            "fourth line",
            "fifth",
        ],
        sel(2, 1, 1, 1),
        &[
            "<0 first",
            " 0>\tsecond line",
            "third line",
            "fourth line",
            "fifth",
        ],
        sel(1, 4, 2, 1),
    );
}

#[test]
fn block_bug9511() {
    block(
        &[
            "first",
            "\tsecond line",
            "third line",
            "fourth line",
            "fifth",
        ],
        sel(1, 6, 1, 1),
        &[
            "<0 first 0>",
            "\tsecond line",
            "third line",
            "fourth line",
            "fifth",
        ],
        sel(1, 4, 1, 9),
    );
    block(
        &[
            "<0first0>",
            "\tsecond line",
            "third line",
            "fourth line",
            "fifth",
        ],
        sel(1, 8, 1, 3),
        &[
            "first",
            "\tsecond line",
            "third line",
            "fourth line",
            "fifth",
        ],
        sel(1, 1, 1, 6),
    );
}

#[test]
fn block_one_line_selection() {
    block(
        &[
            "first",
            "\tsecond line",
            "third line",
            "fourth line",
            "fifth",
        ],
        sel(1, 6, 1, 3),
        &[
            "fi<0 rst 0>",
            "\tsecond line",
            "third line",
            "fourth line",
            "fifth",
        ],
        sel(1, 6, 1, 9),
    );
}

#[test]
fn block_one_line_selection_toggle() {
    block(
        &[
            "first",
            "\tsecond line",
            "third line",
            "fourth line",
            "fifth",
        ],
        sel(1, 6, 1, 3),
        &[
            "fi<0 rst 0>",
            "\tsecond line",
            "third line",
            "fourth line",
            "fifth",
        ],
        sel(1, 6, 1, 9),
    );
    block(
        &[
            "fi<0rst0>",
            "\tsecond line",
            "third line",
            "fourth line",
            "fifth",
        ],
        sel(1, 8, 1, 5),
        &[
            "first",
            "\tsecond line",
            "third line",
            "fourth line",
            "fifth",
        ],
        sel(1, 3, 1, 6),
    );
    block(
        &[
            "<0 first 0>",
            "\tsecond line",
            "third line",
            "fourth line",
            "fifth",
        ],
        sel(1, 10, 1, 1),
        &[
            "first",
            "\tsecond line",
            "third line",
            "fourth line",
            "fifth",
        ],
        sel(1, 1, 1, 6),
    );
    block(
        &[
            "<0 first0>",
            "\tsecond line",
            "third line",
            "fourth line",
            "fifth",
        ],
        sel(1, 9, 1, 1),
        &[
            "first",
            "\tsecond line",
            "third line",
            "fourth line",
            "fifth",
        ],
        sel(1, 1, 1, 6),
    );
    block(
        &[
            "<0first 0>",
            "\tsecond line",
            "third line",
            "fourth line",
            "fifth",
        ],
        sel(1, 9, 1, 1),
        &[
            "first",
            "\tsecond line",
            "third line",
            "fourth line",
            "fifth",
        ],
        sel(1, 1, 1, 6),
    );
    block(
        &[
            "fi<0rst0>",
            "\tsecond line",
            "third line",
            "fourth line",
            "fifth",
        ],
        sel(1, 8, 1, 5),
        &[
            "first",
            "\tsecond line",
            "third line",
            "fourth line",
            "fifth",
        ],
        sel(1, 3, 1, 6),
    );
}

#[test]
fn block_multi_line_selection() {
    block(
        &[
            "first",
            "\tsecond line",
            "third line",
            "fourth line",
            "fifth",
        ],
        sel(2, 4, 1, 1),
        &[
            "<0 first",
            "\tse 0>cond line",
            "third line",
            "fourth line",
            "fifth",
        ],
        sel(1, 4, 2, 4),
    );
}

#[test]
fn block_multi_line_selection_toggle() {
    block(
        &[
            "first",
            "\tsecond line",
            "third line",
            "fourth line",
            "fifth",
        ],
        sel(2, 4, 1, 1),
        &[
            "<0 first",
            "\tse 0>cond line",
            "third line",
            "fourth line",
            "fifth",
        ],
        sel(1, 4, 2, 4),
    );
    block(
        &[
            "<0first",
            "\tse0>cond line",
            "third line",
            "fourth line",
            "fifth",
        ],
        sel(2, 4, 1, 3),
        &[
            "first",
            "\tsecond line",
            "third line",
            "fourth line",
            "fifth",
        ],
        sel(1, 1, 2, 4),
    );
    block(
        &[
            "<0 first",
            "\tse0>cond line",
            "third line",
            "fourth line",
            "fifth",
        ],
        sel(2, 4, 1, 3),
        &[
            "first",
            "\tsecond line",
            "third line",
            "fourth line",
            "fifth",
        ],
        sel(1, 1, 2, 4),
    );
    block(
        &[
            "<0first",
            "\tse 0>cond line",
            "third line",
            "fourth line",
            "fifth",
        ],
        sel(2, 4, 1, 3),
        &[
            "first",
            "\tsecond line",
            "third line",
            "fourth line",
            "fifth",
        ],
        sel(1, 1, 2, 4),
    );
    block(
        &[
            "<0 first",
            "\tse 0>cond line",
            "third line",
            "fourth line",
            "fifth",
        ],
        sel(2, 4, 1, 3),
        &[
            "first",
            "\tsecond line",
            "third line",
            "fourth line",
            "fifth",
        ],
        sel(1, 1, 2, 4),
    );
}

#[test]
fn block_fuzzy_removes() {
    block(
        &["asd <0 qwe", "asd 0> qwe"],
        sel(2, 5, 1, 7),
        &["asd qwe", "asd qwe"],
        sel(1, 5, 2, 4),
    );
    block(
        &["asd <0 qwe", "asd 0> qwe"],
        sel(2, 5, 1, 6),
        &["asd qwe", "asd qwe"],
        sel(1, 5, 2, 4),
    );
    block(
        &["asd <0 qwe", "asd 0> qwe"],
        sel(2, 5, 1, 5),
        &["asd qwe", "asd qwe"],
        sel(1, 5, 2, 4),
    );
    block(
        &["asd <0 qwe", "asd 0> qwe"],
        sel(2, 5, 1, 11),
        &["asd qwe", "asd qwe"],
        sel(1, 5, 2, 4),
    );
    block(
        &["asd <0 qwe", "asd 0> qwe"],
        sel(2, 1, 1, 11),
        &["asd qwe", "asd qwe"],
        sel(1, 5, 2, 4),
    );
    block(
        &["asd <0 qwe", "asd 0> qwe"],
        sel(2, 7, 1, 11),
        &["asd qwe", "asd qwe"],
        sel(1, 5, 2, 4),
    );
}

#[test]
fn block_bug_30358() {
    block(
        &["<0 start 0> middle end"],
        sel(1, 20, 1, 23),
        &["<0 start 0> middle <0 end 0>"],
        sel(1, 23, 1, 26),
    );
    block(
        &["<0 start 0> middle <0 end 0>"],
        sel(1, 13, 1, 19),
        &["<0 start 0> <0 middle 0> <0 end 0>"],
        sel(1, 16, 1, 22),
    );
}

#[test]
fn block_issue_34618() {
    block(
        &["<0  0> middle end"],
        sel(1, 4, 1, 4),
        &[" middle end"],
        sel(1, 1, 1, 1),
    );
}

#[test]
fn case_insensitive() {
    let configuration = r#"{ "comments": { "lineComment": "rem" } }"#;
    run(
        Command::ToggleLineComment,
        configuration,
        Options::default(),
        &["REM some text"],
        pos(1, 1),
        &["some text"],
        pos(1, 1),
    );
}

/// Both of VS Code's "insertSpace false" and "insertSpace false does not
/// remove space", for lines and for blocks.
#[test]
fn insert_space_false() {
    let line = r##"{ "comments": { "lineComment": "!@#" } }"##;
    for (command, configuration, text, selection, expected, after) in [
        (
            Command::ToggleLineComment,
            line,
            "some text",
            pos(1, 1),
            "!@#some text",
            pos(1, 4),
        ),
        (
            Command::ToggleLineComment,
            line,
            "!@#    some text",
            pos(1, 1),
            "    some text",
            pos(1, 1),
        ),
        (
            Command::ToggleBlockComment,
            BLOCK,
            "some text",
            sel(1, 1, 1, 5),
            "<0some0> text",
            sel(1, 3, 1, 7),
        ),
        (
            Command::ToggleBlockComment,
            BLOCK,
            "<0 some 0> text",
            sel(1, 4, 1, 8),
            " some  text",
            sel(1, 1, 1, 7),
        ),
    ] {
        run(
            command,
            configuration,
            no_space(),
            &[text],
            selection,
            &[expected],
            after,
        );
    }
}

/// Not VS Code's: a line two selections share is commented once, by the
/// one added first, and neither loses a line of its own.
#[test]
fn selections_sharing_a_line() {
    let mut t = with_language(language(SLASHES, "[]"), "a\nb\nc d\ne", Options::default());
    t.set_selections(&[sel(3, 3, 4, 2), sel(1, 1, 3, 2)]);
    t.run(Command::ToggleLineComment);
    assert_eq!(t.value(), "// a\n// b\n// c d\n// e");
    t.run(Command::ToggleLineComment);
    assert_eq!(t.value(), "a\nb\nc d\ne");
    t.set_selections(&[pos(1, 1), pos(3, 1), pos(3, 3)]);
    t.run(Command::AddLineComment);
    assert_eq!(t.value(), "// a\nb\n// c d\ne");
    t.run(Command::RemoveLineComment);
    assert_eq!(t.value(), "a\nb\nc d\ne");
}

/// Not VS Code's: a comment of only a space goes whole.
#[test]
fn a_comment_of_a_space() {
    let empty = Options::default;
    let block = Command::ToggleBlockComment;
    run(
        block,
        BLOCK,
        empty(),
        &["a <0 0> b"],
        pos(1, 5),
        &["a  b"],
        pos(1, 3),
    );
}
