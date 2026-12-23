# Terminals

```rust
use forgo_lib_syntax_highlight::{Highlighter, Language, Theme, ansi};

let mut h = Highlighter::new(Language::plain_text());
let out = h.to_ansi("hello\n", &ansi::Options::new(Theme::solarized_dark()).with_colors(ansi::Colors::Ansi256));
assert_eq!(out, "\x1b[38;5;246mhello\x1b[0m\n");
```

`ansi::Colors` is 24-bit colour (`TrueColor`), the 256-colour palette
(`Ansi256`) or the 16 basic colours (`Ansi16`). Each line is reset at its
end, so a pager or `grep` can cut the output anywhere between lines.
Escape characters in the code are shown, not sent to the terminal.
