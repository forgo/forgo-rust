//! VS Code's `trimTrailingWhitespaceCommand.test.ts`, "Editor Commands -
//! Trim Trailing Whitespace Command" (`TrimTrailingWhitespace`). Left out:
//! "skips strings and regex if configured" needs a language's tokens
//! (step 3e).

use crate::harness::*;
use forgo_lib_code::Command;

/// `text` trimmed with carets at `cursors` (VS Code's places), keeping the
/// blanks before them when there are some.
#[track_caller]
fn trim(text: &[&str], cursors: &[(usize, usize)], expected: &[&str]) {
    let mut t = lines(text);
    if !cursors.is_empty() {
        let carets: Vec<[usize; 4]> = cursors.iter().map(|&(l, c)| pos(l, c)).collect();
        t.set_selections(&carets);
    }
    t.run(Command::TrimTrailingWhitespace {
        keep_at_cursors: !cursors.is_empty(),
    });
    assert_eq!(t.value(), expected.join("\n"));
}

const MIXED: [&str; 5] = [
    "some text\t",
    "some more text",
    "\t  ",
    "even more text  ",
    "and some mixed\t   \t",
];

#[test]
fn remove_trailing_whitespace() {
    trim(&[""], &[], &[""]);
    trim(&["text"], &[], &["text"]);
    trim(&["text   "], &[], &["text"]);
    trim(&["text\t   "], &[], &["text"]);
    trim(&["\t   "], &[], &[""]);
    trim(&["text\t"], &[], &["text"]);
    let trimmed = [
        "some text",
        "some more text",
        "",
        "even more text",
        "and some mixed",
    ];
    trim(&MIXED, &[], &trimmed);

    trim(&["text   "], &[(1, 1), (1, 2), (1, 3)], &["text"]);
    trim(&["text   "], &[(1, 1), (1, 5)], &["text"]);
    trim(&["text   "], &[(1, 1), (1, 5), (1, 6)], &["text "]);
    trim(
        &MIXED,
        &[(1, 11), (3, 2), (5, 1), (4, 1), (5, 10)],
        &[
            "some text\t",
            "some more text",
            "\t",
            "even more text",
            "and some mixed",
        ],
    );
}
