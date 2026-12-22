//! VS Code's editing rules in its own languages: pairs, Enter, Backspace and
//! comments, by the configurations the registry has. (VS Code's tests of the
//! rules themselves, with languages of their own, are in `vscode/`.)

use forgo_lib_code::{Command, Editor, Language, Position, Selection};

fn p(line: usize, column: usize) -> Position {
    Position::new(line, column)
}

/// The text and the selection after `commands`, with `selection` in `text`;
/// `None` without the language.
fn after(
    language: &str,
    text: &str,
    selection: (Position, Position),
    commands: &[Command],
) -> Option<(String, Position, Position)> {
    let mut e = Editor::new(Language::find(language)?, text);
    e.document_mut().highlight(usize::MAX);
    e.set_selections(&[Selection::new(selection.0, selection.1)]);
    for c in commands {
        e.run(c.clone());
    }
    let s = e.selections()[0];
    Some((e.text().to_string(), s.anchor, s.head))
}

fn keys(text: &str) -> Vec<Command> {
    text.chars().map(|c| Command::Type(c.into())).collect()
}

/// Typing `text` at a caret: the text after, and the caret.
#[track_caller]
fn typed(language: &str, before: &str, at: Position, text: &str, expected: (&str, Position)) {
    if let Some((text, _, head)) = after(language, before, (at, at), &keys(text)) {
        assert_eq!((text.as_str(), head), expected);
    }
}

#[test]
fn pairs_close_as_typed() {
    let ts = |before, at, text, expected| typed("typescript", before, at, text, expected);
    ts("f", p(0, 1), "(", ("f()", p(0, 2)));
    // Not before a word.
    ts("fx", p(0, 1), "(", ("f(x", p(0, 2)));
    // Before a closing, or a character in `autoCloseBefore`.
    ts("a)", p(0, 1), "[", ("a[])", p(0, 2)));
    ts("a;", p(0, 1), "{", ("a{};", p(0, 2)));
    // A quote after a word character isn't closed.
    ts("don", p(0, 3), "'", ("don'", p(0, 4)));
    ts("x = ", p(0, 4), "'", ("x = ''", p(0, 5)));
    // Not inside a string or comment the pair isn't closed in.
    ts("s = \"a \"", p(0, 7), "'", ("s = \"a '\"", p(0, 8)));
    ts("// a ", p(0, 5), "'", ("// a '", p(0, 6)));
    ts("// a ", p(0, 5), "(", ("// a ()", p(0, 6)));
    // A quote that ends a string isn't closed again.
    ts("s = \"abc", p(0, 8), "\"", ("s = \"abc\"", p(0, 9)));
    // Openings of several characters.
    ts("/*", p(0, 2), "*", ("/** */", p(0, 3)));
    ts("`a $", p(0, 4), "{", ("`a ${}", p(0, 5)));
    // Typed over, when the editor put it in.
    ts("f", p(0, 1), "()", ("f()", p(0, 3)));
    ts("f()", p(0, 2), ")", ("f())", p(0, 3)));
}

#[test]
fn python_prefixed_strings() {
    typed("python", "x = f", p(0, 5), "\"", ("x = f\"\"", p(0, 6)));
    typed("python", "x = ", p(0, 4), "\"", ("x = \"\"", p(0, 5)));
}

#[test]
fn selections_wrapped() {
    let wrap = |text, from, to, key, expected: (&str, Position, Position)| {
        if let Some(got) = after("typescript", text, (from, to), &keys(key)) {
            assert_eq!((got.0.as_str(), got.1, got.2), expected);
        }
    };
    wrap(
        "a bc d",
        p(0, 2),
        p(0, 4),
        "(",
        ("a (bc) d", p(0, 3), p(0, 5)),
    );
    // Whitespace isn't wrapped; a quote over a quote is a quote.
    wrap(
        "a bc d",
        p(0, 1),
        p(0, 2),
        "(",
        ("a(bc d", p(0, 2), p(0, 2)),
    );
    wrap("'", p(0, 0), p(0, 1), "\"", ("\"", p(0, 1), p(0, 1)));
}

#[test]
fn backspace() {
    let delete = |text, at, before: &str, expected: (&str, Position)| {
        let mut commands = keys(before);
        commands.push(Command::DeleteLeft);
        if let Some((text, _, head)) = after("typescript", text, (at, at), &commands) {
            assert_eq!((text.as_str(), head), expected);
        }
    };
    // Between a pair the editor closed: both. One the user typed: one.
    delete("f", p(0, 1), "(", ("f", p(0, 1)));
    delete("f()", p(0, 2), "", ("f)", p(0, 1)));
    // In indentation: to the last stop. At a line's start: joined.
    delete("a\n        x", p(1, 8), "", ("a\n    x", p(1, 4)));
    delete("a\n        x", p(1, 0), "", ("a        x", p(0, 1)));
}

#[test]
fn enter() {
    let ts = |before, at, expected| typed("typescript", before, at, "\n", expected);
    // Between brackets: the caret on its own line, indented to the next stop.
    ts("  if (x) {}", p(0, 10), ("  if (x) {\n    \n  }", p(1, 4)));
    // After an opening: indented. Otherwise the indentation kept.
    ts("  f(", p(0, 4), ("  f(\n    ", p(1, 4)));
    ts("  x;", p(0, 4), ("  x;\n  ", p(1, 2)));
    // A bracket in a string doesn't count.
    ts("s = \"{\"", p(0, 7), ("s = \"{\"\n", p(1, 0)));
    // A doc comment continues.
    ts("/** a */", p(0, 5), ("/** a\n * \n */", p(1, 3)));
    typed(
        "python",
        "def f():",
        p(0, 8),
        "\n",
        ("def f():\n    ", p(1, 4)),
    );
    // Rust's rule continues a line comment.
    typed("rust", "// a b", p(0, 4), "\n", ("// a\n//  b", p(1, 3)));
}

#[test]
fn line_comments() {
    let toggled = |text, from, to, expected: (&str, Position, Position)| {
        let toggle = [Command::ToggleLineComment];
        if let Some(got) = after("typescript", text, (from, to), &toggle) {
            assert_eq!((got.0.as_str(), got.1, got.2), expected);
        }
    };
    let (plain, commented) = ("    a;\n\n      b;", "    // a;\n\n    //   b;");
    toggled(plain, p(0, 5), p(2, 7), (commented, p(0, 8), p(2, 10)));
    // At an indent stop, not past it.
    toggled("  a;", p(0, 0), p(0, 0), ("//   a;", p(0, 3), p(0, 3)));
    // The last line isn't taken (the selection ends at its start).
    let first = "    a;\n\n    //   b;";
    toggled(commented, p(0, 0), p(2, 0), (first, p(0, 0), p(2, 0)));
    toggled(commented, p(0, 0), p(2, 1), (plain, p(0, 0), p(2, 1)));
}
