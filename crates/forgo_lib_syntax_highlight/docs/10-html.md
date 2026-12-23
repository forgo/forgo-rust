# HTML and CSS

Three kinds of HTML, from the same scopes:

| Options | Writes | For |
|---|---|---|
| `html::Options::scopes()` | `<span class="hl-keyword.control.rust">`, nested as scopes nest | pages with a stylesheet from any theme |
| `html::Options::short()` | `<span class="k">`, Pygments' classes | the smallest HTML; stylesheets made for Pygments, Rouge, Chroma or Hugo |
| `html::Options::inline(theme)` | `<span style="color:#ff7b72">` | email, feeds and anywhere CSS can't go |

`with_pre(false)` leaves out the `<pre>` around it. With scope classes, a
theme makes the stylesheet:

```rust
use forgo_lib_syntax_highlight::{CssOptions, Highlighter, Language, Theme, html};

let yaml = Language::for_path("config/settings.yml").unwrap();
let html = Highlighter::new(yaml).to_html("a: 1\n", &html::Options::scopes());
assert!(html.contains("<span class=\"hl-entity.name.tag.yaml\">a</span>"));

let css = Theme::github_dark_default().css(&CssOptions::scopes());
assert!(css.starts_with(".hl{color:#e6edf3;background-color:#0d1117}"));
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
