# forgo_lib_syntax_highlight

Syntax highlighting for Rust: code coloured exactly as VS Code colours it,
written as HTML (with classes or inline styles) or for a terminal. No
dependencies outside this repository, no `unsafe`.

- **VS Code's languages, as VS Code highlights them.** 72 languages come
  built in: VS Code's own grammars, run as VS Code runs them (a port of
  vscode-textmate, on a regex engine with Oniguruma's meaning), so every
  token and scope is the one VS Code gives. Find a language by name, file
  name or first line; any other TextMate grammar loads at runtime.
- **Fast lexers of our own** for the most used languages (JSON and Rust
  so far, more coming): plain Rust, no regex engine, giving every character the
  scopes VS Code's grammar gives it. Tests hold each to that, against
  the grammar, on VS Code's fixtures and on random text.
- **VS Code's colours, exactly.** Any VS Code colour theme loads, and each
  scope gets the style VS Code gives it. Matching follows vscode-textmate
  rule for rule (its theme tests are ported here), and theme files are
  read as VS Code reads them: the editor's colours as defaults, `include`s,
  TextMate's older form, and VS Code's leniency with odd entries.
- **Three kinds of HTML.**
  - Scope classes (`<span class="hl-keyword.control.rust">`), nested as
    scopes nest, with a stylesheet from any theme. One page can switch
    themes, light and dark, with CSS alone.
  - Pygments' short classes (`<span class="k">`): the smallest HTML, and
    stylesheets written for Pygments, Rouge, Chroma or Hugo work with it.
  - Inline styles, for email, feeds and anywhere CSS can't go.
- **Terminals:** 24-bit colour, the 256-colour palette or the 16 basic
  colours, each line reset at its end. Escape characters in the code are
  shown, not sent to the terminal.
- **Seven themes built in:** GitHub Light and Dark (github.com's default
  themes) and their high-contrast versions, One Dark Pro, and Solarized
  Light and Dark.
- **Bring your own scopes.** The writers take scopes and text from
  anything (another parser, a language server), through one small trait.

Status: the TextMate backend is complete. On VS Code's own colorize
tests it gives every token and scope VS Code gives, and with VS Code's
default themes every colour (see [COMPLIANCE.md](COMPLIANCE.md)). Fast
lexers for the common languages are coming one by one, each checked
against it ([DESIGN.md](DESIGN.md)); JSON's and Rust's are done.

## Quick start

```rust
use forgo_lib_syntax_highlight::{Highlighter, Language, Theme, html};

let rust = Language::find("rust").unwrap();
let options = html::Options::inline(Theme::github_dark_default()).with_pre(false);
let html = Highlighter::new(rust).to_html("let x = 1;", &options);
assert_eq!(
    html,
    "<span style=\"color:#ff7b72\">let</span> x <span style=\"color:#ff7b72\">=</span> \
     <span style=\"color:#79c0ff\">1</span>;"
);
```

With scope classes, and a stylesheet that colours them as GitHub's dark
theme does:

```rust
use forgo_lib_syntax_highlight::{CssOptions, Highlighter, Language, Theme, html};

let yaml = Language::for_path("config/settings.yml").unwrap();
let html = Highlighter::new(yaml).to_html("a: 1\n", &html::Options::scopes());
assert!(html.contains("<span class=\"hl-entity.name.tag.yaml\">a</span>"));

let css = Theme::github_dark_default().css(&CssOptions::scopes());
assert!(css.starts_with(".hl{color:#e6edf3;background-color:#0d1117}"));
```

Bring your own scopes, from anything (another parser, a language server):

```rust
use forgo_lib_syntax_highlight::{Render, Scope, html};

let mut w = html::Writer::new(&html::Options::scopes());
w.push(Scope::new("source.rust"));
w.push(Scope::new("keyword.other.fn.rust"));
w.text("fn");
w.pop();
w.text(" main() {}");
w.pop();
let html = w.finish();
assert_eq!(
    html,
    "<pre class=\"hl\"><code><span class=\"hl-source.rust\">\
     <span class=\"hl-keyword.other.fn.rust\">fn</span> main() {}</span></code></pre>"
);
```

Any TextMate grammar, with VS Code's to include:

```rust
use forgo_lib_syntax_highlight::{Grammars, Highlighter, html};

let mut grammars = Grammars::builtin();
let scope = grammars.add_json(r#"{
    "scopeName": "text.demo",
    "patterns": [
        { "begin": "^```js$", "end": "^```$", "patterns": [{ "include": "source.js" }] }
    ]
}"#)?;
let demo = grammars.language(&scope).unwrap();
let html = Highlighter::new(&demo).to_html("```js\nlet a\n```\n", &html::Options::scopes());
assert!(html.contains("<span class=\"hl-storage.type.js\">let</span>"));
# Ok::<(), forgo_lib_syntax_highlight::Error>(())
```

Load any VS Code theme, and ask it for a scope's style:

```rust
use forgo_lib_syntax_highlight::{Color, FontStyle, Scope, Theme};

let theme = Theme::from_vscode_json(r##"{
    "type": "dark",
    "colors": { "editor.foreground": "#d4d4d4", "editor.background": "#1e1e1e" },
    "tokenColors": [
        // Comments and trailing commas, as VS Code allows.
        { "scope": "comment", "settings": { "foreground": "#6a9955", "fontStyle": "italic" } },
    ]
}"##)?;
let style = theme.style(&[Scope::new("source.js"), Scope::new("comment.line.double-slash.js")]);
assert_eq!(style.foreground, Color::rgb(0x6a, 0x99, 0x55));
assert_eq!(style.font_style, FontStyle::ITALIC);
# Ok::<(), forgo_lib_syntax_highlight::Error>(())
```

For a terminal:

```rust
use forgo_lib_syntax_highlight::{Highlighter, Language, Theme, ansi};

let mut h = Highlighter::new(Language::plain_text());
let out = h.to_ansi("hello\n", &ansi::Options::new(Theme::solarized_dark()).with_colors(ansi::Colors::Ansi256));
assert_eq!(out, "\x1b[38;5;246mhello\x1b[0m\n");
```

## While editing

A `Document` keeps an edited text's highlighting up to date: an edit
highlights its lines again, and the lines after it only as far as their
highlighting changes.

```rust
use forgo_lib_syntax_highlight::{Document, Language, Position, html};

let mut doc = Document::new(Language::find("c").unwrap(), "/* a */\nint x;\n");
// Taking the comment's end away puts the next line in the comment.
doc.edit(Position::new(0, 5), Position::new(0, 7), "");
doc.highlight(usize::MAX);
assert_eq!(doc.take_changed(), Some(0..3));
let mut w = html::Writer::new(&html::Options::scopes().with_pre(false));
doc.render_line(1, &mut w);
assert!(w.finish().contains("hl-comment.block.c"));
```

## Markdown's code blocks

With the `markdown` feature, HTML options are a highlighter for
[forgo_lib_markdown](../forgo_lib_markdown): each code block in a language
the build has comes out highlighted, the others as Markdown writes them.

```rust
# #[cfg(feature = "markdown")] {
use forgo_lib_markdown::{Document, HtmlOptions};
use forgo_lib_syntax_highlight::html;

let doc = Document::parse("```js\nlet a = 1\n```\n");
let code = html::Options::scopes();
let page = doc.to_html_with(&HtmlOptions::default().with_highlighter(&code));
assert!(page.starts_with("<pre class=\"hl\"><code class=\"language-js\">"));
# }
```

## In the browser

[forgo_lib_syntax_highlight_wasm](../forgo_lib_syntax_highlight_wasm) is
this crate as WebAssembly, with a JavaScript wrapper: HTML or the CSS
Custom Highlight API, and grammars fetched on demand.

## Light and dark on one page

Each stylesheet colours the HTML inside its selector, so two themes can
share a page:

```rust
use forgo_lib_syntax_highlight::{CssOptions, Theme};

let light = Theme::github_light_default().css(&CssOptions::scopes());
let dark = Theme::github_dark_default().css(&CssOptions::scopes());
let css = format!("{light}@media (prefers-color-scheme: dark) {{\n{dark}}}\n");
assert!(css.contains("@media"));
```

## How scope classes are coloured

A theme's rules become selectors that match a scope and every scope that
starts with it, after any parent scopes the rule names
(`meta.tag entity` becomes a selector for an `entity` span inside a
`meta.tag` one). All have the same specificity, and come in the order
VS Code ranks the rules, so the cascade picks the rule VS Code picks; a
rule that leaves a setting unset says `inherit`. A test runs a CSS
cascade over thousands of scope stacks for every built-in theme and finds
every colour, italic and bold as VS Code has them. One difference is
CSS's own: an underline or strikethrough on a scope also marks the scopes
inside it, even where VS Code takes it off (in about 1 in 100 random
scope stacks, for the built-in themes).

To style the HTML yourself, select scopes by prefix:
`[class^="hl-keyword."], [class="hl-keyword"]`.

## Install

Not published yet. In this repository:

```toml
[dependencies]
forgo_lib_syntax_highlight = { path = "crates/forgo_lib_syntax_highlight" }
```

## Licence

MIT. The built-in themes keep their own licences (all MIT):
[THIRD-PARTY.md](THIRD-PARTY.md).
