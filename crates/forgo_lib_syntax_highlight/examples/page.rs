//! A web page with highlighted code that follows the reader's light or
//! dark setting: HTML with scope classes, and two themes' stylesheets.
//!
//! `cargo run --example page > page.html`, then open it.

use forgo_lib_syntax_highlight::{CssOptions, Render, Scope, Theme, html};

fn main() {
    // Scopes as a Rust grammar gives them (the grammars come next).
    let code: &[(&[&str], &str)] = &[
        (&["storage.type.function.rust"], "fn"),
        (&[], " "),
        (&["entity.name.function.rust"], "main"),
        (&["punctuation.brackets.round.rust"], "()"),
        (&[], " {\n    "),
        (&["comment.line.double-slash.rust"], "// say hello"),
        (&[], "\n    "),
        (&["support.macro.rust"], "println!"),
        (&["punctuation.brackets.round.rust"], "("),
        (&["string.quoted.double.rust"], "\"hello, {}\\n\""),
        (&[], ", "),
        (&["constant.numeric.decimal.rust"], "42"),
        (&["punctuation.brackets.round.rust"], ")"),
        (&[], ";\n}\n"),
    ];
    let mut w = html::Writer::new(&html::Options::scopes().with_lines(true));
    w.push(Scope::new("source.rust"));
    for (scopes, text) in code {
        for s in *scopes {
            w.push(Scope::new(s));
        }
        w.text(text);
        for _ in *scopes {
            w.pop();
        }
    }
    w.pop();
    let body = w.finish();

    let light = Theme::github_light_default().css(&CssOptions::scopes());
    let dark = Theme::github_dark_default().css(&CssOptions::scopes());
    let page = format!(
        "<!doctype html>\n<meta charset=\"utf-8\">\n<title>Highlighted</title>\n\
         <style>\n.hl {{ padding: 1em; }}\n{light}@media (prefers-color-scheme: dark) {{\n{dark}}}\n</style>\n\
         {body}\n"
    );

    assert!(page.contains("<span class=\"hl-entity.name.function.rust\">main</span>"));
    assert!(page.contains("@media (prefers-color-scheme: dark)"));
    // Four lines, each wrapped.
    assert_eq!(body.matches("<span class=\"line\">").count(), 4);
    print!("{page}");
}
