# Coming from other crates

What you call today, and what to call here.

**Raw HTML is kept by `to_html()`**, as CommonMark says. comrak and markdown
are safe by default, so coming from them, use `HtmlOptions::safe()` for
Markdown from people you don't trust ([HTML](20-html.md)).

| With `pulldown-cmark` | With forgo_lib_markdown |
|---|---|
| `html::push_html(&mut out, Parser::new(s))` | `Document::parse(s).to_html()` |
| `Parser::new_ext(s, options)` | `Document::parse_with(s, &ParseOptions::gfm())`, or each extension alone |
| matching on `Event::Start(Tag::Heading { .. })` | walking `doc.root().children()`, matching on `kind()` |
| `into_offset_iter()` | `span()` on every block and inline |

| With `comrak` / `markdown` | With forgo_lib_markdown |
|---|---|
| `comrak::markdown_to_html(s, &options)` | `Document::parse(s).to_html_with(&HtmlOptions::safe())` |
| `comrak::parse_document(&arena, s, &options)` | `Document::parse(s)` (no arena to keep) |
| comrak's `SyntaxHighlighterAdapter` | `HtmlOptions::with_highlighter`, which takes a closure |
| comrak's `front_matter_delimiter` | `ParseOptions::with_front_matter(true)` |
| `markdown::to_html(s)` | `Document::parse(s).to_html_with(&HtmlOptions::safe())` |
| `markdown::to_mdast(s, &options)` | `Document::parse(s)` |
