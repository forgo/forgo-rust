# Languages and grammars

72 languages come built in: VS Code's own grammars. Find one by name, file
name or first line:

```rust
use forgo_lib_syntax_highlight::Language;

assert_eq!(Language::find("rust").unwrap().name(), "rust");
assert_eq!(Language::for_path("src/app.tsx").unwrap().name(), "typescriptreact");
assert_eq!(Language::for_first_line("#!/usr/bin/env python3").unwrap().name(), "python");
assert!(Language::find("no such language").is_none());
```

Each is a feature (`lang-` and its VS Code id). To build only some:

```sh
cargo add forgo_lib_syntax_highlight --no-default-features --features themes,fast,lang-rust,lang-json
```

## Fast lexers

With the `fast` feature (on by default), Rust and JSON are read by lexers
written in Rust, with no regex engine: 2 and 3 times as fast as their
grammars, and with the same scopes for every character. Tests hold each to
that, on VS Code's fixtures and on random text.

## Your own grammars

Any TextMate grammar loads at runtime, with VS Code's to include:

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

`Grammars::add_plist` reads the older `.tmLanguage` form.
