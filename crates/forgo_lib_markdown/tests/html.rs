//! Writing HTML with options: raw HTML kept, escaped or left out, unsafe
//! links dropped, heading ids, hard breaks, and the hooks for code blocks and
//! links.

use std::cell::RefCell;

use forgo_lib_markdown::{
    BlockKind, CodeBlock, Document, Highlighter, HtmlOptions, Inline, InlineKind, ParseOptions,
    RawHtml, Slugger, escape_html,
};

fn html(text: &str, options: &HtmlOptions<'_>) -> String {
    Document::parse(text).to_html_with(options)
}

#[test]
fn defaults_are_commonmark() {
    let text =
        "# Hi\n\n<div>\n*x*\n</div>\n\n[a](javascript:x) <b>b</b>\nc\n\n```rust\nfn f() {}\n```\n";
    let doc = Document::parse(text);
    assert_eq!(doc.to_html_with(&HtmlOptions::default()), doc.to_html());
    assert!(doc.to_html().contains("<a href=\"javascript:x\">"));
}

#[test]
fn raw_html() {
    let text = "<div class=\"x\">\n  <p>hi</p>\n</div>\n\nSome <b>bold</b> and <!-- note -->.\n";
    let with = |raw| html(text, &HtmlOptions::default().with_raw_html(raw));
    assert_eq!(
        with(RawHtml::Keep),
        "<div class=\"x\">\n  <p>hi</p>\n</div>\n<p>Some <b>bold</b> and <!-- note -->.</p>\n"
    );
    assert_eq!(
        with(RawHtml::Escape),
        "&lt;div class=&quot;x&quot;&gt;\n  &lt;p&gt;hi&lt;/p&gt;\n&lt;/div&gt;\n\
         <p>Some &lt;b&gt;bold&lt;/b&gt; and &lt;!-- note --&gt;.</p>\n"
    );
    assert_eq!(
        with(RawHtml::Omit),
        "<!-- raw HTML omitted -->\n<p>Some <!-- raw HTML omitted -->bold\
         <!-- raw HTML omitted --> and <!-- raw HTML omitted -->.</p>\n"
    );
    // Escaped, the tag filter has nothing to do; kept, it still applies.
    let doc = Document::parse_with("<script>x</script>\n", &ParseOptions::gfm());
    assert_eq!(doc.to_html(), "&lt;script>x&lt;/script>\n");
    let escape = HtmlOptions::default().with_raw_html(RawHtml::Escape);
    assert_eq!(
        doc.to_html_with(&escape),
        "&lt;script&gt;x&lt;/script&gt;\n"
    );
    // In an image's description, raw HTML is text either way.
    assert_eq!(
        html("![a <b>c</b>](i.png)\n", &HtmlOptions::safe()),
        "<p><img src=\"i.png\" alt=\"a &lt;b&gt;c&lt;/b&gt;\" /></p>\n"
    );
}

#[test]
fn safe_urls() {
    let safe = HtmlOptions::default().with_safe_urls(true);
    for (text, expected) in [
        ("[a](javascript:alert(1))", "<a href=\"\">a</a>"),
        ("[a](JAVASCRIPT:alert(1))", "<a href=\"\">a</a>"),
        ("[a](&#106;avascript:alert(1))", "<a href=\"\">a</a>"),
        (
            "[a](java&#x09;script:x)",
            "<a href=\"java%09script:x\">a</a>",
        ),
        ("[a](<javascript:x y>)", "<a href=\"\">a</a>"),
        (
            "<javascript:alert(1)>",
            "<a href=\"\">javascript:alert(1)</a>",
        ),
        ("[a](vbscript:x)", "<a href=\"\">a</a>"),
        ("[a](file:///etc/passwd)", "<a href=\"\">a</a>"),
        (
            "[a](data:text/html;base64,PHNjcmlwdD4=)",
            "<a href=\"\">a</a>",
        ),
        (
            "![a](data:image/svg+xml;base64,x)",
            "<img src=\"\" alt=\"a\" />",
        ),
        (
            "![a](data:image/png;base64,iVBO)",
            "<img src=\"data:image/png;base64,iVBO\" alt=\"a\" />",
        ),
        (
            "[a](https://example.com)",
            "<a href=\"https://example.com\">a</a>",
        ),
        ("[a](/javascript:x)", "<a href=\"/javascript:x\">a</a>"),
        ("[a](#javascript:x)", "<a href=\"#javascript:x\">a</a>"),
        ("[a][r]\n\n[r]: javascript:x", "<a href=\"\">a</a>"),
    ] {
        let out = html(text, &safe);
        assert_eq!(out, format!("<p>{expected}</p>\n"), "{text:?}");
        let out = html(text, &HtmlOptions::default());
        assert!(
            !out.contains("href=\"\"") && !out.contains("src=\"\""),
            "{text:?}"
        );
    }
    // GFM's autolinks, too.
    let doc = Document::parse_with("a@b.c www.x.com\n", &ParseOptions::gfm());
    assert_eq!(
        doc.to_html_with(&safe),
        "<p><a href=\"mailto:a@b.c\">a@b.c</a> <a href=\"http://www.x.com\">www.x.com</a></p>\n"
    );
}

#[test]
fn heading_ids() {
    let text = "# Hello, World!\n\n## Hello world\n\n> ### Hello *World*\n\n- #### `hello-world`\n\n\
                Setext\nheading\n---\n\n#\n\n# ?\n\n# Ünïcödé & 日本語\n";
    let ids = HtmlOptions::default().with_heading_ids(true);
    assert_eq!(
        html(text, &ids),
        "<h1 id=\"hello-world\">Hello, World!</h1>\n\
         <h2 id=\"hello-world-1\">Hello world</h2>\n\
         <blockquote>\n<h3 id=\"hello-world-2\">Hello <em>World</em></h3>\n</blockquote>\n\
         <ul>\n<li>\n<h4 id=\"hello-world-3\"><code>hello-world</code></h4>\n</li>\n</ul>\n\
         <h2 id=\"setextheading\">Setext\nheading</h2>\n\
         <h1></h1>\n\
         <h1 id=\"-1\">?</h1>\n\
         <h1 id=\"ünïcödé--日本語\">Ünïcödé &amp; 日本語</h1>\n"
    );
    // The same ids from a Slugger, for a table of contents.
    let doc = Document::parse(text);
    let mut slugger = Slugger::new();
    let mut todo = vec![doc.root()];
    let mut found = Vec::new();
    while let Some(block) = todo.pop() {
        if let BlockKind::Heading { .. } = block.kind() {
            found.push(slugger.slug(&block.plain_text()));
        }
        let mut children: Vec<_> = block.children().collect();
        children.reverse();
        todo.extend(children);
    }
    assert_eq!(
        found[..4],
        [
            "hello-world",
            "hello-world-1",
            "hello-world-2",
            "hello-world-3"
        ]
    );
    // A prefix, escaped.
    let prefixed = HtmlOptions::default().with_heading_id_prefix("user-content-\"");
    assert_eq!(
        html("# A\n", &prefixed),
        "<h1 id=\"user-content-&quot;a\">A</h1>\n"
    );
    // Links' and footnotes' text counts; images and raw HTML don't.
    let doc = Document::parse_with(
        "# [Go](/go) ![img](i.png) <span>here</span>[^1]\n\n[^1]: Note\n",
        &ParseOptions::gfm(),
    );
    assert!(doc.to_html_with(&ids).starts_with("<h1 id=\"go--here1\">"));
    // Each document gets ids of its own.
    assert_eq!(html("# A\n", &ids), html("# A\n", &ids));
}

#[test]
fn hard_breaks() {
    let breaks = HtmlOptions::default().with_hard_breaks(true);
    assert_eq!(html("a\nb  \nc\n", &breaks), "<p>a<br />\nb<br />\nc</p>\n");
    assert_eq!(
        html("![a\nb](i.png)\n", &breaks),
        "<p><img src=\"i.png\" alt=\"a b\" /></p>\n"
    );
    assert_eq!(html("a\nb\n", &HtmlOptions::default()), "<p>a\nb</p>\n");
}

#[test]
fn highlighters() {
    // A closure, given each code block; false for the usual output (and
    // anything it wrote before is taken back).
    let seen = RefCell::new(Vec::new());
    let hook = |code: &CodeBlock<'_>, out: &mut String| {
        seen.borrow_mut().push((
            code.language().to_string(),
            code.info().to_string(),
            code.text().to_string(),
            code.block().line(),
        ));
        if code.language() == "shout" {
            out.push_str("<pre class=\"shout\">");
            escape_html(&code.text().to_uppercase(), out);
            out.push_str("</pre>");
            return true;
        }
        out.push_str("half-written");
        false
    };
    let text =
        "```shout extra\na < b\n```\n\n    indented\n\tcode\n\n> ~~~ rust\n> fn f() {}\n> ~~~\n";
    let doc = Document::parse(text);
    let out = doc.to_html_with(&HtmlOptions::default().with_highlighter(&hook));
    assert_eq!(
        out,
        "<pre class=\"shout\">A &lt; B\n</pre>\n\
         <pre><code>indented\ncode\n</code></pre>\n\
         <blockquote>\n<pre><code class=\"language-rust\">fn f() {}\n</code></pre>\n</blockquote>\n"
    );
    assert_eq!(
        seen.into_inner(),
        [
            ("shout".into(), "shout extra".into(), "a < b\n".into(), 1),
            ("".into(), "".into(), "indented\ncode\n".into(), 5),
            ("rust".into(), "rust".into(), "fn f() {}\n".into(), 8),
        ]
    );

    // A type of one's own.
    struct Lines;
    impl Highlighter for Lines {
        fn highlight(&self, code: &CodeBlock<'_>, out: &mut String) -> bool {
            out.push_str("<pre>");
            for line in code.text().lines() {
                out.push_str("<span class=\"line\">");
                escape_html(line, out);
                out.push_str("</span>\n");
            }
            out.push_str("</pre>\n");
            true
        }
    }
    let doc = Document::parse("```\na\nb\n```\n");
    assert_eq!(
        doc.to_html_with(&HtmlOptions::default().with_highlighter(&Lines)),
        "<pre><span class=\"line\">a</span>\n<span class=\"line\">b</span>\n</pre>\n"
    );
}

#[test]
fn plain_text() {
    let doc = Document::parse_with(
        "*a* **b** ~~c~~ `d` [e](/f) ![g](h) <i>j</i>\\\nk &amp; l\n",
        &ParseOptions::gfm(),
    );
    let paragraph = doc.root().children().next().unwrap();
    assert_eq!(paragraph.plain_text(), "a b c d e  j\nk & l");
    // Blocks without inlines have none.
    let doc = Document::parse("> quote\n\n```\ncode\n```\n");
    let blocks: Vec<_> = doc.root().children().collect();
    assert_eq!(blocks[0].plain_text(), "");
    assert_eq!(blocks[1].plain_text(), "");
}

#[test]
fn safe_preset() {
    let text = "<iframe src=x></iframe>\n\n[x](javascript:y) <img src=x onerror=alert(1)>\n";
    assert_eq!(
        html(text, &HtmlOptions::safe()),
        "<!-- raw HTML omitted -->\n<p><a href=\"\">x</a> <!-- raw HTML omitted --></p>\n"
    );
    assert_eq!(
        format!("{:?}", HtmlOptions::safe()),
        "HtmlOptions { raw_html: Omit, safe_urls: true, heading_ids: false, \
         heading_id_prefix: \"\", hard_breaks: false, highlighter: None, urls: None }"
    );
}

#[test]
fn urls_give_other_destinations() {
    let doc = Document::parse(
        "[a](a.md) ![b [c](c.md)](b.png \"t\") <https://x.test> [r]\n\n[r]: r.md 'title'\n",
    );
    let seen = RefCell::new(Vec::new());
    let urls = |link: Inline<'_>, url: &str| {
        let image = matches!(link.kind(), InlineKind::Image(_));
        seen.borrow_mut()
            .push((image, doc.text()[link.span()].to_string()));
        url.strip_suffix(".md").map(|p| format!("/{p}?a&b c"))
    };
    assert_eq!(
        doc.to_html_with(&HtmlOptions::default().with_urls(&urls)),
        "<p><a href=\"/a?a&amp;b%20c\">a</a> <img src=\"b.png\" alt=\"b c\" title=\"t\" /> \
         <a href=\"https://x.test\">https://x.test</a> \
         <a href=\"/r?a&amp;b%20c\" title=\"title\">r</a></p>\n"
    );
    // A link in an image's description isn't written, so isn't asked for.
    assert_eq!(
        seen.into_inner(),
        [
            (false, "[a](a.md)".to_string()),
            (true, "![b [c](c.md)](b.png \"t\")".to_string()),
            (false, "<https://x.test>".to_string()),
            (false, "[r]".to_string()),
        ]
    );
}

#[test]
fn a_given_destination_is_dropped_when_unsafe() {
    let doc = Document::parse("[a](a) [b](javascript:b)\n");
    let urls = |_: Inline<'_>, url: &str| match url {
        "a" => Some("javascript:a".to_string()),
        _ => Some("b.html".to_string()),
    };
    assert_eq!(
        doc.to_html_with(&HtmlOptions::safe().with_urls(&urls)),
        "<p><a href=\"\">a</a> <a href=\"b.html\">b</a></p>\n"
    );
}
