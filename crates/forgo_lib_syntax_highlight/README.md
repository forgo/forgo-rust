# forgo_lib_syntax_highlight

Syntax highlighting for Rust: code coloured exactly as VS Code colours it,
written as HTML (with classes or inline styles) or for a terminal. No
dependencies outside this repository, no `unsafe`.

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

Status: themes, HTML and ANSI output are complete, and so is the regex
engine VS Code's grammars need (Oniguruma's syntax and meaning, checked
against the real Oniguruma on every pattern of those grammars). The
grammars come next: VS Code's run by that engine, then fast lexers of our
own for the common languages ([DESIGN.md](DESIGN.md)). Until then the
only language is plain text.

## Quick start

```rust
use forgo_lib_syntax_highlight::{CssOptions, Render, Scope, Theme, html};

// Scopes and text, from anything.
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

// And a stylesheet that colours them as GitHub's dark theme does.
let css = Theme::github_dark_default().css(&CssOptions::scopes());
assert!(css.starts_with(".hl{color:#e6edf3;background-color:#0d1117}"));
```

Inline styles need no stylesheet:

```rust
use forgo_lib_syntax_highlight::{Render, Scope, Theme, html};

let theme = Theme::one_dark_pro();
let mut w = html::Writer::new(&html::Options::inline(theme));
w.push(Scope::new("string.quoted.double.rust"));
w.text("\"hi\"");
w.pop();
assert_eq!(
    w.finish(),
    "<pre class=\"hl\" style=\"color:#abb2bf;background-color:#282c34\"><code>\
     <span style=\"color:#98c379\">&quot;hi&quot;</span></code></pre>"
);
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
