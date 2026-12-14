//! A web page with highlighted code that follows the reader's light or
//! dark setting: HTML with scope classes, and two themes' stylesheets.
//!
//! `cargo run --example page > page.html`, then open it.

use forgo_lib_syntax_highlight::{CssOptions, Highlighter, Language, Theme, html};

const CODE: &str = r#"fn main() {
    // say hello
    println!("hello, {}\n", 42);
}
"#;

fn main() {
    let rust = Language::find("rust").expect("the lang-rust feature");
    let options = html::Options::scopes().with_lines(true);
    let body = Highlighter::new(rust).to_html(CODE, &options);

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
