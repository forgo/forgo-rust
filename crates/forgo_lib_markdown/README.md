# forgo_lib_markdown

Markdown ([CommonMark 0.31.2](https://spec.commonmark.org/0.31.2/), and
[GitHub Flavored Markdown](https://github.github.com/gfm/)'s extensions)
for Rust: a document as a tree of blocks and inlines that knows where each
is written, and HTML. No dependencies (front matter's YAML and TOML,
optional, come from this workspace's own crates), no `unsafe`.

- **Complete CommonMark.** All 652 of the spec's examples are written
  exactly as the spec writes them, byte for byte
  ([COMPLIANCE.md](COMPLIANCE.md)). Blocks are parsed line by line and
  inlines with the delimiter algorithm, as the reference implementation
  does, tabs, Unicode punctuation and all.
- **GitHub's extensions**, each on its own: tables, task lists,
  strikethrough, autolinks without `<>`, footnotes and the tag filter,
  written as github.com's cmark-gfm writes them (all 52 of its examples
  of them).
- **For websites.** YAML or TOML front matter, read with
  forgo_lib_yaml or forgo_lib_toml and edited in place; heading ids as
  GitHub makes them; a hook for highlighting code blocks; and a safe
  mode for Markdown from people you don't trust.
- **Where everything is.** Each block and inline knows its byte range in
  the text, and each block the line it starts on, for editors, linters
  and error messages.
- **Hardened.** 66,000 cut and changed versions of the spec's examples
  parse without a panic into well-formed trees, and 50 inputs built to
  be slow (100,000 nested block quotes, 50,000 unmatched link openers,
  unclosed comments and quotes repeated) each parse in milliseconds.
  Deep nesting costs heap, not stack.

Status: CommonMark, GitHub's extensions, front matter and the HTML
options are complete. [The benchmarks](../forgo_lib_markdown_bench/RESULTS.md)
compare it with pulldown-cmark, comrak and markdown-rs. It is the only
one of them to write every example of both specs exactly (comrak and
markdown-rs write all of CommonMark's, but not all of GFM's). It writes
HTML faster than all three on Rust's release notes, the awesome-rust
README, a generated document and a small README (9–34% faster than
pulldown-cmark, the fastest of them, in a quick run), and level with
pulldown-cmark on the CommonMark spec itself, while building a tree that
knows where everything is written, which pulldown-cmark doesn't.

## Install

```sh
cargo add forgo_lib_markdown
```

Features (none on by default): `yaml` reads front matter with
forgo_lib_yaml, `toml` with forgo_lib_toml.

## Quick start

```rust
use forgo_lib_markdown::{BlockKind, Document};

let doc = Document::parse("# Notes\n\n- one\n- two\n");
assert_eq!(
    doc.to_html(),
    "<h1>Notes</h1>\n<ul>\n<li>one</li>\n<li>two</li>\n</ul>\n"
);

let heading = doc.root().children().next().unwrap();
assert_eq!(heading.kind(), BlockKind::Heading { level: 1, setext: false });
assert_eq!(&doc.text()[heading.span()], "# Notes");
```

## Read

`Document::parse` reads any text: every text is Markdown, so it doesn't
fail. The document's `root()` holds its blocks; each [`Block`] has a
`kind()`, its `children()`, its `parent()`, its `span()` (bytes of the
text) and `line()`, a leaf's `content()`, and a paragraph's or heading's
`inlines()`.

```rust
use forgo_lib_markdown::{BlockKind, Document};

let text = "> Quote\n>\n> ```rust\n> let x = 1;\n> ```\n\n1. first\n2. second\n";
let doc = Document::parse(text);
let blocks: Vec<_> = doc.root().children().collect();

// A block quote holding a paragraph and a code block.
assert_eq!(blocks[0].kind(), BlockKind::BlockQuote);
let inside: Vec<_> = blocks[0].children().collect();
assert_eq!(inside[0].content(), "Quote");
assert_eq!(inside[1].kind(), BlockKind::CodeBlock { fenced: true, info: "rust" });
assert_eq!(inside[1].content(), "let x = 1;\n");

// An ordered list, tight (no blank lines between its items).
let BlockKind::List(list) = blocks[1].kind() else { unreachable!() };
assert!(list.is_ordered() && list.is_tight() && list.start() == 1);
assert_eq!(blocks[1].line(), 7);
```

- **Kinds**: `BlockQuote`, `List` and `Item` (with the list's marker,
  start number and tightness), `Paragraph`, `Heading` (level, and
  whether underlined), `ThematicBreak`, `CodeBlock` (fenced or indented,
  and the info string with its escapes decoded), `HtmlBlock`.
- **Content** is a leaf's text: a code or HTML block's lines as they
  read (indentation and container markers taken off, `\n` after each), a
  paragraph's or heading's lines joined by `\n`.
- **Link reference definitions** aren't blocks: `definition(label)`
  finds one as links match labels (case and spacing don't matter), and
  `definitions()` lists them all.

A paragraph's or heading's [`Inline`]s are text, line breaks, code,
raw HTML, emphasis, links and images, each with its `kind()`,
`children()`, `parent()` and `span()`:

```rust
use forgo_lib_markdown::{Document, InlineKind, LinkKind};

let text = "See [the docs](https://example.com \"Docs\") and `cargo doc`.\n";
let doc = Document::parse(text);
let paragraph = doc.root().children().next().unwrap();
let inlines: Vec<_> = paragraph.inlines().collect();

assert_eq!(inlines[0].kind(), InlineKind::Text("See "));
let InlineKind::Link(link) = inlines[1].kind() else { unreachable!() };
assert_eq!(link.destination(), "https://example.com");
assert_eq!(link.title(), Some("Docs"));
assert_eq!(link.kind(), LinkKind::Inline);
assert_eq!(&text[inlines[1].span()], "[the docs](https://example.com \"Docs\")");
assert_eq!(inlines[3].kind(), InlineKind::Code("cargo doc"));
```

- **Text** comes with its backslash escapes and character references
  decoded (`&copy;` is `©`); pieces next to each other in the text are
  one.
- **Links** say how they are written (`LinkKind`: inline, a reference
  in full, collapsed or shortcut, an autolink, an email): reference
  links carry their definition's destination and title.
- **Images**' descriptions are their children.

`{:?}` writes a document as an outline of its blocks.

## Write

`to_html()` writes the document as HTML, exactly as the CommonMark spec's
examples do: `<p>` left out in tight lists, `class="language-rust"` on
code with an info string, link destinations percent-encoded as the
reference implementation does, an image's description as its `alt`
text, and HTML (blocks and inline) as written.

`to_html_with(&HtmlOptions)` writes it as the options say:

```rust
use forgo_lib_markdown::{CodeBlock, Document, HtmlOptions, RawHtml};

let text = "## Install\n\n<iframe src=\"https://example.com/ad\"></iframe>\n\n[x](javascript:alert(1))\n\n```sh\ncargo add x\n```\n";
let doc = Document::parse(text);

let highlight = |code: &CodeBlock, out: &mut String| {
    if code.language() != "sh" {
        return false;
    }
    out.push_str("<pre class=\"shell\"><code>$ ");
    forgo_lib_markdown::escape_html(code.text(), out);
    out.push_str("</code></pre>\n");
    true
};
let options = HtmlOptions::safe()
    .with_heading_ids(true)
    .with_highlighter(&highlight);
assert_eq!(
    doc.to_html_with(&options),
    "<h2 id=\"install\">Install</h2>\n\
     <!-- raw HTML omitted -->\n\
     <p><a href=\"\">x</a></p>\n\
     <pre class=\"shell\"><code>$ cargo add x\n</code></pre>\n"
);
```

- **Raw HTML** (`RawHtml`): kept (the default), escaped to show as
  text, or left out (`<!-- raw HTML omitted -->`).
- **Safe URLs**: link and image destinations that browsers would run or
  that reach outside the web (`javascript:`, `vbscript:`, `file:`, and
  `data:` but for PNG, GIF, JPEG and WebP images) are written as `""`,
  however they are spelled (`&#106;avascript:` too).
- **`HtmlOptions::safe()`** is both: for Markdown from people you don't
  trust. It doesn't sanitize HTML (there is none left to sanitize).
- **Heading ids**: `id="getting-started"`, as GitHub (and github-slugger)
  makes them: the heading's text lowercased, spaces as `-`, only
  letters, marks, digits, `-` and `_` kept; `-1`, `-2` after an id
  already given; with a prefix if you like. `Slugger` makes the same ids
  for a table of contents, from `Block::plain_text`.
- **Hard breaks**: every line ending in a paragraph as `<br />`, as
  GitHub writes comments.
- **Code blocks** go to a `Highlighter` (a closure will do) with their
  language, info string and text; it writes the whole block, or returns
  `false` for the usual `<pre><code>`.
- **Links and images** go to a `Urls` (a closure too), which may give
  another destination: a site's page for a file, a CDN's address for an
  image.

## Front matter

With `ParseOptions::front_matter`, YAML between `---` lines (or `---`
and `...`) or TOML between `+++` lines at the very start is front
matter: the document's first block, left out of the HTML. With the
`yaml` or `toml` feature, it parses into a forgo_lib_yaml or
forgo_lib_toml document, whose edits keep its comments and layout:

```rust
# #[cfg(feature = "yaml")]
# fn main() -> Result<(), forgo_lib_yaml::Error> {
use forgo_lib_markdown::{Document, ParseOptions};

let text = "---\ntitle: Notes  # shown in the page title\ndraft: true\n---\n# Notes\n";
let doc = Document::parse_with(text, &ParseOptions::gfm().with_front_matter(true));
let front = doc.front_matter().unwrap();
assert_eq!(doc.to_html(), "<h1>Notes</h1>\n");

let mut yaml = front.yaml()?;
assert_eq!(yaml.get_as::<String>("title")?, "Notes");

// Publish: change one value, and write it back where it was.
yaml.set("draft", false)?;
let mut published = text.to_string();
published.replace_range(front.text_span(), &yaml.to_string());
assert_eq!(published, "---\ntitle: Notes  # shown in the page title\ndraft: false\n---\n# Notes\n");
# Ok(())
# }
# #[cfg(not(feature = "yaml"))]
# fn main() {}
```

Errors from `yaml()` and `toml()` give their line and column in the
Markdown file. Without a closing fence there is no front matter, and
the text is Markdown (`---` a thematic break).

## GitHub Flavored Markdown

`Document::parse_with(text, &ParseOptions::gfm())` reads GitHub's
extensions; each can also be turned on alone (`with_tables`, ...).

```rust
use forgo_lib_markdown::{Align, BlockKind, Document, InlineKind, ParseOptions};

let text = "| Task | Done |\n| :--- | :--: |\n| ~~old~~ | yes |\n\n- [x] ship it[^1]\n\n[^1]: See www.example.com.\n";
let doc = Document::parse_with(text, &ParseOptions::gfm());
let blocks: Vec<_> = doc.root().children().collect();

let BlockKind::Table { columns } = blocks[0].kind() else { unreachable!() };
assert_eq!(columns, 2);
let header = blocks[0].children().next().unwrap();
let cells: Vec<_> = header.children().map(|c| c.kind()).collect();
assert_eq!(cells[1], BlockKind::TableCell { align: Align::Center });

let item = blocks[1].children().next().unwrap();
let BlockKind::Item(list) = item.kind() else { unreachable!() };
assert_eq!(list.task(), Some(true));

let html = doc.to_html();
assert!(html.contains("<td align=\"left\"><del>old</del></td>"));
assert!(html.contains("<a href=\"http://www.example.com\">www.example.com</a>"));
assert!(html.contains("<section class=\"footnotes\" data-footnotes>"));
```

- **Tables**: a header row, a delimiter row (`:--`, `:-:`, `--:` for
  alignment) and rows until a blank line or another block; cells hold
  inlines, and `\|` is a pipe in them, in code too.
- **Task lists**: `- [ ]` and `- [x]` items, with `List::task`.
- **Strikethrough**: `~one~` or `~~two~~` tildes (the same on both sides).
- **Autolinks**: `www.`, `http://`, `https://` and `ftp://` addresses and
  email addresses, without `<>`; trailing punctuation is left out, and
  parentheses balanced.
- **Footnotes**: `[^label]` refers to a `[^label]:` definition (its
  blocks indented by four); notes are numbered in the order first
  referred to and written in a section at the end, with links back to
  each reference.
- **The tag filter** escapes `<` before `title`, `textarea`, `style`,
  `xmp`, `iframe`, `noembed`, `noframes`, `script` and `plaintext` in
  raw HTML, as GitHub does.

## Threads

A `Document` is `Send` and `Sync`: parse once, read and write it from
any thread.

## Limits and spec choices

- **Raw HTML is written as it is** by `to_html()`, as CommonMark says,
  and so is every link destination (`javascript:` included). For
  Markdown from people you don't trust, use `HtmlOptions::safe()`.

- **Line endings**: `\n`, `\r\n` and `\r`, mixed or not. HTML is
  written with `\n`.
- **A byte order mark** at the start is skipped.
- **NUL** (U+0000) is written as U+FFFD, as the spec asks for safety.
- **Tabs** count to the next multiple of four columns where they make
  block structure, as the spec says; a tab only partly taken by
  indentation leaves its other columns as spaces in code.
- **Nesting** has no limit, and costs heap, not stack: parsing, writing
  HTML and `{:?}` all walk the tree without recursion.
- **Ordered list numbers** have at most nine digits, as the spec says.
- **Character references** are HTML5's 2,125 named ones written with a
  `;`, and numeric ones; an invalid code point is U+FFFD.
- **Unicode** punctuation and whitespace, for emphasis, and the letters,
  marks and digits heading ids keep, follow Unicode 16.0.
- **GFM** is GitHub's extensions on this crate's CommonMark 0.31.2 (GFM's
  spec builds on 0.29: where they differ, as in what counts as an HTML
  comment, 0.31.2 is followed).

## MSRV and license

Rust 1.88 or newer. MIT license.

[`Block`]: https://docs.rs/forgo_lib_markdown/latest/forgo_lib_markdown/struct.Block.html
[`Inline`]: https://docs.rs/forgo_lib_markdown/latest/forgo_lib_markdown/struct.Inline.html
