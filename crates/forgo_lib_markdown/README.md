# forgo_lib_markdown

Markdown for Rust, [CommonMark](https://spec.commonmark.org/0.31.2/) and
[GitHub's](https://github.github.com/gfm/): a document as a tree that knows
where everything is written, and HTML. No required dependencies, no
`unsafe`.

- **Complete.** Writes every example of both specs exactly, byte for byte;
  the only one of the crates compared that does
  ([COMPLIANCE.md](COMPLIANCE.md)).
- **Made for websites.** Front matter you can read and edit, heading ids as
  GitHub makes them, a hook for highlighting code, and a safe mode for
  Markdown from people you don't trust.
- **Knows where.** Every block and inline has its byte range in the text, for
  editors, linters and error messages.
- **Fast.** 15 to 32% faster than pulldown-cmark on four of five inputs, and
  level with it on the fifth ([comparison](docs/70-comparison.md)).

## Install

```sh
cargo add forgo_lib_markdown                       # CommonMark, GitHub's extensions, HTML
cargo add forgo_lib_markdown --features yaml,toml  # and front matter as documents
```

## Quick start

```rust
use forgo_lib_markdown::{BlockKind, Document, HtmlOptions};

let doc = Document::parse("# Notes\n\n- one\n- two\n");
assert_eq!(
    doc.to_html(),
    "<h1>Notes</h1>\n<ul>\n<li>one</li>\n<li>two</li>\n</ul>\n"
);

// The tree, and where each part is written.
let heading = doc.root().children().next().unwrap();
assert_eq!(heading.kind(), BlockKind::Heading { level: 1, setext: false });
assert_eq!(&doc.text()[heading.span()], "# Notes");

// Markdown from people you don't trust.
let doc = Document::parse("[x](javascript:alert(1))");
assert_eq!(doc.to_html_with(&HtmlOptions::safe()), "<p><a href=\"\">x</a></p>\n");
```

`to_html()` keeps raw HTML and every link, as CommonMark says.

## Guides

| Guide | What it covers |
|---|---|
| [Reading](docs/10-reading.md) | blocks, inlines, links and their positions |
| [HTML](docs/20-html.md) | safe mode, heading ids, highlighting, links |
| [GitHub Flavored Markdown](docs/30-gfm.md) | tables, task lists, footnotes and the rest |
| [Front matter](docs/40-front-matter.md) | reading and editing a page's YAML or TOML |
| [Limits and spec choices](docs/60-limits.md) | raw HTML, tabs, nesting, Unicode, threads |
| [How it compares](docs/70-comparison.md) | compliance and speed against the other crates |
| [Coming from other crates](docs/80-migrating.md) | `pulldown-cmark`, `comrak` and `markdown`, call by call |

## MSRV and license

Rust 1.88 or newer. MIT license.
