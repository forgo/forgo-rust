# HTML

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
