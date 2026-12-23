# Editors, Markdown and the browser

## While editing

A `State` carries what's open from one line to the next
(`Highlighter::render_line`), so an editor highlights again only from an
edit until a line ends as it did before.
[forgo_lib_code](../../forgo_lib_code)'s `Document` does that for you, with
brackets, folding, an outline, and VS Code's editing rules for the
language.

## Markdown's code blocks

With the `markdown` feature, HTML options are a highlighter for
[forgo_lib_markdown](../../forgo_lib_markdown): each code block in a language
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

[forgo_lib_syntax_highlight_wasm](../../forgo_lib_syntax_highlight_wasm) is
this crate as WebAssembly, with a JavaScript wrapper: HTML or the CSS
Custom Highlight API, and grammars fetched on demand.
