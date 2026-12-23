# forgo_lib_syntax_highlight

Syntax highlighting for Rust: code coloured exactly as VS Code colours it,
written as HTML or for a terminal. No dependencies outside this repository,
no `unsafe`.

- **VS Code's languages.** 72 built in, running VS Code's own grammars; any
  other TextMate grammar loads at runtime.
- **VS Code's colours, exactly.** Every token and colour of VS Code's own
  tests ([COMPLIANCE.md](COMPLIANCE.md)). Seven themes built in, and any VS
  Code theme loads.
- **HTML your way:** classes with a stylesheet from any theme, Pygments'
  short classes, or inline styles.
- **Fast.** 1.2 to 6 times as fast as tree-sitter-highlight on ordinary
  files, and 4 to 37 times as fast as Shiki
  ([comparison](docs/70-comparison.md)).

## Install

```sh
cargo add forgo_lib_syntax_highlight
```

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

## Guides

| Guide | What it covers |
|---|---|
| [HTML and CSS](docs/10-html.md) | classes, stylesheets, light and dark |
| [Terminals](docs/20-terminals.md) | 24-bit, 256 and 16 colours |
| [Languages and grammars](docs/30-languages.md) | finding one, building only some, adding your own |
| [Themes](docs/40-themes.md) | the built-in ones, and any of VS Code's |
| [Bring your own scopes](docs/50-scopes.md) | the writers, with another parser |
| [Editors, Markdown and the browser](docs/60-editors.md) | where it plugs in |
| [How it compares](docs/70-comparison.md) | colours, speed and memory against the others |
| [Coming from other highlighters](docs/80-migrating.md) | `syntect` and Shiki, call by call |

## MSRV and license

Rust 1.88 or newer. MIT license. The built-in themes and grammars keep their
own licenses: [THIRD-PARTY.md](THIRD-PARTY.md).
