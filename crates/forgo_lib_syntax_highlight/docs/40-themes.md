# Themes

Seven come built in: GitHub Light and Dark (github.com's default themes)
and their high-contrast versions, One Dark Pro, and Solarized Light and
Dark. Any VS Code theme loads from its JSON, and can be asked for a scope's
style:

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

`Theme::read(path)` reads a file, with the files it `include`s.
What a theme may hold, and what isn't read (`.tmTheme` files, semantic
token colours), is in [COMPLIANCE.md](../COMPLIANCE.md).
