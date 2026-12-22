//! VS Code's `wordOperations.test.ts`, suite "WordOperations", ported (54 of
//! 56: the two that segment Japanese words need `Intl.Segmenter`'s locale
//! data). The stops are written as VS Code writes them: `|` at each.

use crate::harness::*;
use forgo_lib_code::{AutoClosed, Command, Options, Position, Stop};

/// VS Code's `deserializePipePositions`: the text without its `|`s, and
/// where they were (bytes).
fn pipes(marked: &str) -> (String, Vec<Position>) {
    let mut text = String::new();
    let mut at = Vec::new();
    let (mut line, mut column) = (0, 0);
    for c in marked.chars() {
        match c {
            '|' => at.push(Position::new(line, column)),
            '\n' => {
                text.push(c);
                line += 1;
                column = 0;
            }
            _ => {
                text.push(c);
                column += c.len_utf8();
            }
        }
    }
    (text, at)
}

/// VS Code's `serializePipePositions`.
fn serialize(text: &str, mut at: Vec<Position>) -> String {
    at.sort();
    let mut out = String::new();
    let (mut line, mut column) = (0, 0);
    let mut stops = at.into_iter().peekable();
    for c in text.chars() {
        if stops.next_if_eq(&Position::new(line, column)).is_some() {
            out.push('|');
        }
        out.push(c);
        if c == '\n' {
            line += 1;
            column = 0;
        } else {
            column += c.len_utf8();
        }
    }
    if stops.next_if_eq(&Position::new(line, column)).is_some() {
        out.push('|');
    }
    assert!(stops.next().is_none(), "positions left over");
    out
}

/// VS Code's `testRepeatedActionAndExtractPositions`: from VS Code's place
/// `start`, `action` until `stop`, recording where `record` says.
fn repeated(
    text: &str,
    start: (usize, usize),
    action: impl Fn(&mut Ed),
    record: impl Fn(&Ed) -> Position,
    stop: impl Fn(&Ed) -> bool,
) -> Vec<Position> {
    let mut t = editor(text);
    t.set_selections(&[pos(start.0, start.1)]);
    let mut stops = Vec::new();
    loop {
        action(&mut t);
        stops.push(record(&t));
        if stop(&t) {
            break;
        }
        assert!(stops.len() < 1000, "endless loop at {:?}", record(&t));
    }
    stops
}

fn head(t: &Ed) -> Position {
    t.e.selections()[0].head
}

/// Whether the head is at VS Code's `(line, column)`.
fn at(t: &Ed, line: usize, column: usize) -> bool {
    head(t) == t.at(line, column)
}

/// A repeated move from `start` until VS Code's `end`, its stops against
/// `expected`.
#[track_caller]
fn check_moves(expected: &str, start: (usize, usize), end: (usize, usize), command: Command) {
    let (text, _) = pipes(expected);
    let stops = repeated(
        &text,
        start,
        |t| t.run(command.clone()),
        head,
        |t| at(t, end.0, end.1),
    );
    assert_eq!(serialize(&text, stops), expected);
}

fn word_left(stop: Stop, select: bool) -> Command {
    Command::WordLeft { stop, select }
}

fn word_right(stop: Stop, select: bool) -> Command {
    Command::WordRight { stop, select }
}

const FIVE_LINES: [&str; 5] = [
    "    \tMy First Line\t ",
    "\tMy Second Line",
    "    Third Line🐶",
    "",
    "1",
];

#[test]
fn cursor_word_left_simple() {
    let expected = "|    \t|My |First |Line\t \n|\t|My |Second |Line\n|    |Third |Line🐶\n|\n|1";
    check_moves(
        expected,
        (1000, 1000),
        (1, 1),
        word_left(Stop::StartFast, false),
    );
}

#[test]
fn cursor_word_left_with_selection() {
    let mut t = lines(&FIVE_LINES);
    t.set_selections(&[pos(5, 2)]);
    t.run(word_left(Stop::StartFast, true));
    t.assert_cursor(&[sel(5, 2, 5, 1)]);
}

#[test]
fn cursor_word_left_issue_832() {
    let expected = "|   |/* |Just |some   |more   |text |a|+= |3 |+|5-|3 |+ |7 |*/  ";
    check_moves(
        expected,
        (1000, 1000),
        (1, 1),
        word_left(Stop::StartFast, false),
    );
}

#[test]
fn cursor_word_left_issue_48046_word_selection_doesnt_work_as_usual() {
    check_moves(
        "|deep.|object.|property",
        (1, 21),
        (1, 1),
        word_left(Stop::StartFast, false),
    );
}

#[test]
fn cursor_word_left_does_not_recognize_words() {
    check_moves(
        "|/* |これはテストです |/*",
        (1000, 1000),
        (1, 1),
        word_left(Stop::StartFast, true),
    );
}

#[test]
fn cursor_word_left_issue_169904_cursors_out_of_sync() {
    let mut t = lines(&[
        ".grid1 {",
        "  display: grid;",
        "  grid-template-columns:",
        "    [full-start] minmax(1em, 1fr)",
        "    [main-start] minmax(0, 40em) [main-end]",
        "    minmax(1em, 1fr) [full-end];",
        "}",
        ".grid2 {",
        "  display: grid;",
        "  grid-template-columns:",
        "    [full-start] minmax(1em, 1fr)",
        "    [main-start] minmax(0, 40em) [main-end] minmax(1em, 1fr) [full-end];",
        "}",
    ]);
    t.set_selections(&[pos(5, 44), pos(6, 32), pos(12, 44), pos(12, 72)]);
    t.run(word_left(Stop::StartFast, false));
    t.assert_cursor(&[pos(5, 43), pos(6, 31), pos(12, 43), pos(12, 71)]);
}

#[test]
fn cursor_word_left_select_issue_74369() {
    check_moves(
        "|this.|is.|a.|test",
        (1, 15),
        (1, 1),
        word_left(Stop::StartFast, true),
    );
}

#[test]
fn cursor_word_start_left() {
    let expected = "|   |/* |Just |some   |more   |text |a|+= |3 |+|5|-|3 |+ |7 |*/  ";
    check_moves(
        expected,
        (1000, 1000),
        (1, 1),
        word_left(Stop::Start, false),
    );
}

#[test]
fn cursor_word_start_left_issue_51119() {
    check_moves(
        "|this|.|is|.|a|.|test",
        (1000, 1000),
        (1, 1),
        word_left(Stop::Start, false),
    );
}

#[test]
fn issue_51275_cursor_word_start_left_does_not_push_undo_redo_stack_element() {
    let mut t = editor("");
    for c in "foo bar baz".chars() {
        t.type_text(&c.to_string());
    }
    assert_eq!(t.raw(), "foo bar baz");
    t.run(word_left(Stop::Start, false));
    t.run(word_left(Stop::Start, false));
    t.type_text("q");
    assert_eq!(t.raw(), "foo qbar baz");
    t.undo();
    assert_eq!(t.raw(), "foo bar baz");
}

#[test]
fn cursor_word_end_left() {
    let expected = "|   /*| Just| some|   more|   text| a|+=| 3| +|5|-|3| +| 7| */|  ";
    check_moves(expected, (1000, 1000), (1, 1), word_left(Stop::End, false));
}

#[test]
fn cursor_word_right_simple() {
    let expected = "    \tMy| First| Line|\t |\n\tMy| Second| Line|\n    Third| Line🐶|\n|\n1|";
    check_moves(expected, (1, 1), (5, 2), word_right(Stop::End, false));
}

#[test]
fn cursor_word_right_selection() {
    let mut t = lines(&FIVE_LINES);
    t.set_selections(&[pos(1, 1)]);
    t.run(word_right(Stop::End, true));
    t.assert_cursor(&[sel(1, 1, 1, 8)]);
}

#[test]
fn cursor_word_right_issue_832() {
    let expected = "   /*| Just| some|   more|   text| a|+=| 3| +5|-3| +| 7| */|  |";
    check_moves(expected, (1, 1), (1, 50), word_right(Stop::End, false));
}

#[test]
fn cursor_word_right_issue_41199() {
    check_moves(
        "console|.log|(err|)|",
        (1, 1),
        (1, 17),
        word_right(Stop::End, false),
    );
}

#[test]
fn cursor_word_right_does_not_recognize_words() {
    check_moves(
        "/*| これはテストです|/*|",
        (1, 1),
        (1, 14),
        word_right(Stop::End, false),
    );
}

/// `cursorWordEndRight`: the same stops as `cursorWordRight`.
#[test]
fn move_word_end_right() {
    let expected = "   /*| Just| some|   more|   text| a|+=| 3| +5|-3| +| 7| */|  |";
    check_moves(expected, (1, 1), (1, 50), word_right(Stop::End, false));
}

#[test]
fn move_word_start_right() {
    let expected = "   |/* |Just |some   |more   |text |a|+= |3 |+|5|-|3 |+ |7 |*/  |";
    check_moves(expected, (1, 1), (1, 50), word_right(Stop::Start, false));
}

#[test]
fn issue_51119_cursor_word_start_right_regression() {
    check_moves(
        "this|.|is|.|a|.|test|",
        (1, 1),
        (1, 15),
        word_right(Stop::Start, false),
    );
}

#[test]
fn issue_64810_cursor_word_start_right_skips_first_word_after_newline() {
    check_moves(
        "Hello |World|\n|Hei |mailman|",
        (1, 1),
        (2, 12),
        word_right(Stop::Start, false),
    );
}

/// VS Code's test helper runs the selecting command for `select: false`
/// (it swaps them); the stops are the head's either way.
#[test]
fn cursor_word_accessibility_left() {
    let expected = "|   /* |Just |some   |more   |text |a+= |3 +|5-|3 + |7 */  ";
    check_moves(
        expected,
        (1000, 1000),
        (1, 1),
        word_left(Stop::Accessibility, true),
    );
}

#[test]
fn cursor_word_accessibility_right() {
    let expected = "   /* |Just |some   |more   |text |a+= |3 +|5-|3 + |7 */  |";
    check_moves(
        expected,
        (1, 1),
        (1, 50),
        word_right(Stop::Accessibility, true),
    );
}

fn delete_left_word() -> Command {
    Command::DeleteWordLeft {
        stop: Stop::Start,
        blanks: true,
    }
}

fn delete_right_word() -> Command {
    Command::DeleteWordRight {
        stop: Stop::End,
        blanks: true,
    }
}

#[test]
fn delete_word_left_and_right_at_places() {
    // (name, selection, left, line, text after, head after)
    let cases: [(&str, [usize; 4], bool, usize, &str, (usize, usize)); 10] = [
        (
            "deleteWordLeft for non-empty selection",
            sel(3, 7, 3, 9),
            true,
            3,
            "    Thd Line🐶",
            (3, 7),
        ),
        (
            "deleteWordLeft for cursor at beginning of document",
            pos(1, 1),
            true,
            1,
            "    \tMy First Line\t ",
            (1, 1),
        ),
        (
            "deleteWordLeft for cursor at end of whitespace",
            pos(3, 11),
            true,
            3,
            "    Line🐶",
            (3, 5),
        ),
        (
            "deleteWordLeft for cursor just behind a word",
            pos(2, 11),
            true,
            2,
            "\tMy  Line",
            (2, 5),
        ),
        (
            "deleteWordLeft for cursor inside of a word",
            pos(1, 12),
            true,
            1,
            "    \tMy st Line\t ",
            (1, 9),
        ),
        (
            "deleteWordRight for non-empty selection",
            sel(3, 7, 3, 9),
            false,
            3,
            "    Thd Line🐶",
            (3, 7),
        ),
        (
            "deleteWordRight for cursor at end of document",
            pos(5, 3),
            false,
            5,
            "1",
            (5, 2),
        ),
        (
            "deleteWordRight for cursor at beggining of whitespace",
            pos(3, 1),
            false,
            3,
            "Third Line🐶",
            (3, 1),
        ),
        (
            "deleteWordRight for cursor just before a word",
            pos(2, 5),
            false,
            2,
            "\tMy  Line",
            (2, 5),
        ),
        (
            "deleteWordRight for cursor inside of a word",
            pos(1, 11),
            false,
            1,
            "    \tMy Fi Line\t ",
            (1, 11),
        ),
    ];
    for (name, s, left, line, after, (hl, hc)) in cases {
        let mut t = lines(&FIVE_LINES);
        t.set_selections(&[s]);
        t.run(if left {
            delete_left_word()
        } else {
            delete_right_word()
        });
        assert_eq!(t.line(line), after, "{name}");
        assert_eq!(head(&t), t.at(hl, hc), "{name}");
    }
}

/// A repeated delete from VS Code's `start` until the text is empty,
/// recording the head (`left`) or how much was deleted (right).
#[track_caller]
fn check_deletes(expected: &str, start: (usize, usize), left: bool, command: Command) {
    let (text, _) = pipes(expected);
    let len = text.len();
    let stops = repeated(
        &text,
        start,
        |t| t.run(command.clone()),
        |t| {
            if left {
                head(t)
            } else {
                Position::new(0, len - t.raw().len())
            }
        },
        |t| t.raw().is_empty(),
    );
    assert_eq!(serialize(&text, stops), expected);
}

#[test]
fn delete_word_left_issue_832() {
    check_deletes(
        "|   |/* |Just |some |text |a|+= |3 |+|5 |*/|  ",
        (1000, 10000),
        true,
        delete_left_word(),
    );
}

#[test]
fn delete_word_start_left() {
    let command = Command::DeleteWordLeft {
        stop: Stop::Start,
        blanks: false,
    };
    check_deletes(
        "|   |/* |Just |some |text |a|+= |3 |+|5 |*/  ",
        (1000, 10000),
        true,
        command,
    );
}

#[test]
fn delete_word_end_left() {
    let command = Command::DeleteWordLeft {
        stop: Stop::End,
        blanks: false,
    };
    check_deletes(
        "|   /*| Just| some| text| a|+=| 3| +|5| */|  ",
        (1000, 10000),
        true,
        command,
    );
}

#[test]
fn delete_word_left_issue_24947() {
    for command in [
        delete_left_word(),
        Command::DeleteWordLeft {
            stop: Stop::Start,
            blanks: false,
        },
        Command::DeleteWordLeft {
            stop: Stop::End,
            blanks: false,
        },
    ] {
        let mut t = lines(&["{", "}"]);
        t.set_selections(&[pos(2, 1)]);
        t.run(command);
        assert_eq!(t.line(1), "{}");
    }
}

#[test]
fn delete_word_right_issue_832() {
    check_deletes(
        "   |/*| |Just| |some| |text| |a|+=| |3| |+|5|-|3| |*/|  |",
        (1, 1),
        false,
        delete_right_word(),
    );
}

#[test]
fn delete_word_right_issue_3882() {
    for command in [
        delete_right_word(),
        Command::DeleteWordRight {
            stop: Stop::Start,
            blanks: false,
        },
        Command::DeleteWordRight {
            stop: Stop::End,
            blanks: false,
        },
    ] {
        let mut t = lines(&["public void Add( int x,", "                 int y )"]);
        t.set_selections(&[pos(1, 24)]);
        t.run(command);
        assert_eq!(t.line(1), "public void Add( int x,int y )");
    }
}

#[test]
fn delete_word_start_right() {
    let command = Command::DeleteWordRight {
        stop: Stop::Start,
        blanks: false,
    };
    check_deletes(
        "   |/* |Just |some |text |a|+= |3 |+|5|-|3 |*/  |",
        (1, 1),
        false,
        command,
    );
}

#[test]
fn delete_word_end_right() {
    let command = Command::DeleteWordRight {
        stop: Stop::End,
        blanks: false,
    };
    check_deletes(
        "   /*| Just| some| text| a|+=| 3| +|5|-|3| */|  |",
        (1, 1),
        false,
        command,
    );
}

#[test]
fn delete_word_issue_3882_ctrl_delete_removing_entire_line_at_the_end_of_line() {
    let mut t = lines(&["A line with text.", "   And another one"]);
    t.set_selections(&[pos(1, 18)]);
    t.run(delete_right_word());
    assert_eq!(t.line(1), "A line with text.And another one");
    let mut t = lines(&["A line with text.", "   And another one"]);
    t.set_selections(&[pos(2, 1)]);
    t.run(delete_left_word());
    assert_eq!(t.line(1), "A line with text.   And another one");
}

fn delete_inside(t: &mut Ed, only_word: bool) {
    t.run(Command::DeleteInsideWord { only_word });
}

#[test]
fn delete_inside_word() {
    let mut t = lines(&["Line1", "", "Line2"]);
    t.set_selections(&[pos(2, 1)]);
    delete_inside(&mut t, false);
    assert_eq!(t.raw(), "Line1\nLine2", "empty line");

    for text in ["Just  some text.", "Just     some text."] {
        let mut t = lines(&[text]);
        t.set_selections(&[pos(1, 6)]);
        delete_inside(&mut t, false);
        assert_eq!(t.raw(), "Justsome text.", "in whitespace: {text}");
    }

    let cases: [(&str, (usize, usize), &[&str]); 4] = [
        (
            "Just     \"some text.",
            (1, 6),
            &[
                "Just\"some text.",
                "\"some text.",
                "some text.",
                "text.",
                ".",
                "",
                "",
            ],
        ),
        (
            "x=3+4+5+6",
            (1, 7),
            &["x=3+45+6", "x=3++6", "x=36", "x=", "x", "", ""],
        ),
        (
            "This is interesting",
            (1, 7),
            &["This interesting", "This", "", ""],
        ),
        (
            "This  is  interesting",
            (1, 7),
            &["This  interesting", "This", "", ""],
        ),
    ];
    for (text, (l, c), steps) in cases {
        let mut t = lines(&[text]);
        t.set_selections(&[pos(l, c)]);
        for expected in steps {
            delete_inside(&mut t, false);
            assert_eq!(t.raw(), *expected, "{text}");
        }
    }
}

#[test]
fn delete_inside_word_only_word() {
    let mut t = lines(&["hello world"]);
    t.set_selections(&[pos(1, 9)]);
    delete_inside(&mut t, true);
    assert_eq!(t.raw(), "hello ");
    let mut t = lines(&["This is interesting"]);
    t.set_selections(&[pos(1, 7)]);
    delete_inside(&mut t, true);
    assert_eq!(t.raw(), "This  interesting");
}

#[test]
fn delete_word_left_issue_91855_matching_doesnt_get_deleted_when_hitting_ctrl_backspace() {
    let language = language(r#"{ "autoClosingPairs": [["\"", "\""]] }"#, "[]");
    let options = Options {
        auto_closing_delete: AutoClosed::Always,
        ..Options::default()
    };
    let mut t = with_language(language, "a \"\"", options);
    t.move_to(1, 4, false);
    t.run(Command::DeleteWordLeft {
        stop: Stop::Start,
        blanks: true,
    });
    assert_eq!(t.line(1), "a ");
}
