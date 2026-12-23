# Coming from other highlighters

What you call today, and what to call here.

| With `syntect` | With forgo_lib_syntax_highlight |
|---|---|
| `syntaxes.find_syntax_by_token("rust")` | `Language::find("rust")` |
| `syntaxes.find_syntax_by_extension("rs")` | `Language::for_path("main.rs")` |
| `highlighted_html_for_string(code, ...)` | `Highlighter::new(language).to_html(code, &html::Options::inline(theme))` |
| `ClassedHTMLGenerator` | `to_html(code, &html::Options::scopes())` |
| `css_for_theme_with_class_style(...)` | `theme.css(&CssOptions::scopes())` |
| `as_24_bit_terminal_escaped(...)` | `to_ansi(code, &ansi::Options::new(theme))` |
| `ThemeSet::get_theme("x.tmTheme")` | `Theme::read("x.json")` (a VS Code theme) |

| With Shiki (JavaScript) | With forgo_lib_syntax_highlight |
|---|---|
| `codeToHtml(code, { lang, theme })` | `to_html` with `html::Options::inline(theme)` |
| `themes: { light, dark }` | `html::Options::scopes()` and a stylesheet for each ([HTML and CSS](10-html.md#light-and-dark-on-one-page)) |
| `codeToTokens(...)` | your own `Render` |

In a browser, use
[forgo_lib_syntax_highlight_wasm](../../forgo_lib_syntax_highlight_wasm).
