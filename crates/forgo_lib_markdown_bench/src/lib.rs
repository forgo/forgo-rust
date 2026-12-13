//! Inputs, contenders and measurements for the Markdown benchmarks.

pub mod measure;

use std::path::{Path, PathBuf};

/// The benchmark inputs: name, and what it is.
pub const INPUTS: &[(&str, &str)] = &[
    (
        "spec.txt",
        "the CommonMark spec 0.31.2: prose, and 652 examples in fenced code blocks (real)",
    ),
    (
        "RELEASES.md",
        "Rust's release notes: lists, inline code, thousands of reference links (real)",
    ),
    (
        "awesome-rust",
        "the awesome-rust README: nested lists of links and badges (real)",
    ),
    (
        "mixed 2 MB",
        "headings, paragraphs with emphasis, links and code, lists, quotes, code blocks, tables (generated)",
    ),
    ("README 1 KB", "a small project README"),
];

/// The inputs of the GFM section: those that use GFM's extensions.
pub const GFM_INPUTS: &[&str] = &["awesome-rust", "mixed 2 MB", "README 1 KB"];

fn crate_dir() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

/// Where forgo_lib_markdown's tests keep the fetched specs.
pub fn spec_dir(which: &str) -> PathBuf {
    crate_dir().join("../forgo_lib_markdown/tests").join(which)
}

/// A real input fetched by `scripts/fetch-inputs.sh` (or, for the
/// CommonMark spec, by forgo_lib_markdown's `fetch-commonmark-spec.sh`).
pub fn real(name: &str) -> Result<String, String> {
    let path = match name {
        "spec.txt" => spec_dir("commonmark-spec-data").join("spec.txt"),
        "RELEASES.md" => crate_dir().join("inputs/RELEASES.md"),
        "awesome-rust" => crate_dir().join("inputs/awesome-rust.md"),
        other => return Err(format!("no real input {other}")),
    };
    std::fs::read_to_string(&path).map_err(|e| {
        format!(
            "{}: {e} (run scripts/fetch-inputs.sh, and crates/forgo_lib_markdown/scripts/fetch-commonmark-spec.sh)",
            path.display()
        )
    })
}

/// An input's text, by name.
pub fn input_text(name: &str) -> Result<String, String> {
    match name {
        "spec.txt" | "RELEASES.md" | "awesome-rust" => real(name),
        "mixed 2 MB" => Ok(mixed(2 * 1024 * 1024)),
        "README 1 KB" => Ok(README.to_string()),
        other => Err(format!("no input {other}")),
    }
}

/// A document of about `bytes` with a bit of everything, GFM's extensions
/// included: sections of headings, paragraphs (emphasis, links, code,
/// autolinks, strikethrough), lists (task lists among them), block
/// quotes, fenced code and tables.
pub fn mixed(bytes: usize) -> String {
    let mut s = String::from("# Generated document\n\n");
    let mut i = 0usize;
    while s.len() < bytes {
        s.push_str(&format!(
            "## Section {i}: *emphasis* and `code`\n\n\
             Paragraph {i} has **strong text**, _emphasis_, a [link](https://example.com/{i} \"title {i}\"),\n\
             a [reference link][ref{r}], `inline code {i}`, an autolink <https://example.org/a/{i}>,\n\
             a bare link www.example.net/{i}, ~~struck text~~, and an entity &copy; &#{e};.\n\
             It goes on over a third line with \\*escaped\\* characters and a hard break  \n\
             before a last line.\n\n\
             - item one with `code`\n\
             - item two with *emphasis*\n  \
               - nested item [link](/nested/{i})\n  \
               - nested item two\n\
             - [x] a task done\n\
             - [ ] a task to do\n\n\
             1. first\n\
             2. second\n\n\
             > A block quote with **strong** text\n\
             > over two lines.\n\n\
             ```rust\n\
             fn section_{i}() -> u32 {{\n    let x = {i};\n    x * 2\n}}\n\
             ```\n\n\
             | Name | Value | Notes |\n\
             | :--- | ----: | :---: |\n\
             | a{i} | {i} | *x* |\n\
             | b{i} | {v} | `y` |\n\n\
             [ref{r}]: https://example.com/ref/{r}\n\n",
            r = i % 50,
            e = 0x2190 + i % 16,
            v = i * 7 % 1000,
        ));
        i += 1;
    }
    s
}

/// A small project README (about 1 KiB).
pub const README: &str = r#"# demo

[![CI](https://github.com/example/demo/actions/workflows/ci.yml/badge.svg)](https://github.com/example/demo/actions)
[![crates.io](https://img.shields.io/crates/v/demo.svg)](https://crates.io/crates/demo)

A small library that does **one thing** well. See the [docs] for more.

## Install

```sh
cargo add demo
```

## Usage

```rust
use demo::Thing;

let thing = Thing::new();
assert!(thing.works());
```

## Features

- Fast: *no* allocations on the hot path
- Safe: `#![forbid(unsafe_code)]`
- [x] Tested on Linux, macOS and Windows
- [ ] WebAssembly

| Feature | Default | Notes |
|---|:-:|---|
| `std` | yes | the standard library |
| `serde` | no | `Serialize` and `Deserialize` |

## Contributing

Issues and pull requests are welcome. Please run `cargo test` and
`cargo clippy` before sending a change, and add a line to the
[changelog](CHANGELOG.md) under *Unreleased*.

## License

MIT or Apache-2.0, at your option.

[docs]: https://docs.rs/demo
"#;

// ---------------------------------------------------------------------------
// The crates compared
// ---------------------------------------------------------------------------

/// A Markdown crate under comparison.
pub struct Contender {
    pub name: &'static str,
    pub version: &'static str,
    /// What its parser produces.
    pub produces: &'static str,
    /// The document as HTML, as CommonMark has it (raw HTML kept, no link
    /// left out).
    pub html: fn(&str) -> String,
    /// The same, with the GFM extensions the crate has.
    pub gfm: fn(&str) -> String,
    /// Parse, and visit every node of the result: a number that depends
    /// on all of them.
    pub walk: fn(&str) -> u64,
    /// Parse, and while holding the result call
    /// `forgo_bench_harness::alloc::checkpoint` (to count what it keeps).
    pub hold: fn(&str),
}

/// Folds what a walk reads into one number, so nothing is optimized away.
#[derive(Default)]
pub struct Sum(u64);

impl Sum {
    fn node(&mut self) {
        self.0 = self.0.wrapping_mul(31).wrapping_add(1);
    }

    fn text(&mut self, s: &str) {
        self.0 = self.0.wrapping_mul(31).wrapping_add(s.len() as u64);
    }
}

fn forgo_gfm() -> forgo_lib_markdown::ParseOptions {
    forgo_lib_markdown::ParseOptions::gfm()
}

/// Every block and inline of a forgo_lib_markdown document.
pub fn walk_forgo(doc: &forgo_lib_markdown::Document) -> u64 {
    use forgo_lib_markdown::InlineKind;
    let mut sum = Sum::default();
    let mut blocks = vec![doc.root()];
    let mut inlines = Vec::new();
    while let Some(block) = blocks.pop() {
        sum.node();
        if let forgo_lib_markdown::BlockKind::CodeBlock { .. }
        | forgo_lib_markdown::BlockKind::HtmlBlock = block.kind()
        {
            sum.text(&block.content());
        }
        blocks.extend(block.children());
        inlines.extend(block.inlines());
        while let Some(inline) = inlines.pop() {
            sum.node();
            match inline.kind() {
                InlineKind::Text(t) | InlineKind::Code(t) | InlineKind::Html(t) => sum.text(t),
                InlineKind::Link(l) | InlineKind::Image(l) => sum.text(l.destination()),
                _ => {}
            }
            inlines.extend(inline.children());
        }
    }
    sum.0
}

fn pulldown_options(gfm: bool) -> pulldown_cmark::Options {
    use pulldown_cmark::Options;
    if gfm {
        Options::ENABLE_TABLES
            | Options::ENABLE_STRIKETHROUGH
            | Options::ENABLE_TASKLISTS
            | Options::ENABLE_FOOTNOTES
    } else {
        Options::empty()
    }
}

fn pulldown_html(text: &str, gfm: bool) -> String {
    let parser = pulldown_cmark::Parser::new_ext(text, pulldown_options(gfm));
    let mut out = String::with_capacity(text.len() + text.len() / 4);
    pulldown_cmark::html::push_html(&mut out, parser);
    out
}

/// Every event of pulldown-cmark's parser.
pub fn walk_pulldown(text: &str) -> u64 {
    use pulldown_cmark::{Event, Tag};
    let mut sum = Sum::default();
    for event in pulldown_cmark::Parser::new(text) {
        sum.node();
        match event {
            Event::Text(t) | Event::Code(t) | Event::Html(t) | Event::InlineHtml(t) => sum.text(&t),
            Event::Start(Tag::Link { dest_url, .. } | Tag::Image { dest_url, .. }) => {
                sum.text(&dest_url)
            }
            _ => {}
        }
    }
    sum.0
}

fn comrak_options(gfm: bool) -> comrak::Options<'static> {
    let mut options = comrak::Options::default();
    options.render.r#unsafe = true;
    if gfm {
        options.extension.table = true;
        options.extension.strikethrough = true;
        options.extension.autolink = true;
        options.extension.tasklist = true;
        options.extension.footnotes = true;
    }
    options
}

/// Every node of comrak's tree.
pub fn walk_comrak(text: &str) -> u64 {
    use comrak::nodes::NodeValue;
    let arena = comrak::Arena::new();
    let root = comrak::parse_document(&arena, text, &comrak_options(false));
    let mut sum = Sum::default();
    for node in root.descendants() {
        sum.node();
        match &node.data().value {
            NodeValue::Text(t) => sum.text(t),
            NodeValue::Code(c) => sum.text(&c.literal),
            NodeValue::CodeBlock(c) => sum.text(&c.literal),
            NodeValue::HtmlInline(h) => sum.text(h),
            NodeValue::HtmlBlock(h) => sum.text(&h.literal),
            NodeValue::Link(l) | NodeValue::Image(l) => sum.text(&l.url),
            _ => {}
        }
    }
    sum.0
}

fn markdown_options(gfm: bool) -> markdown::Options {
    let mut options = if gfm {
        markdown::Options::gfm()
    } else {
        markdown::Options::default()
    };
    options.compile.allow_dangerous_html = true;
    options.compile.allow_dangerous_protocol = true;
    options
}

fn markdown_html(text: &str, gfm: bool) -> String {
    markdown::to_html_with_options(text, &markdown_options(gfm)).unwrap_or_default()
}

/// Every node of markdown-rs's syntax tree (mdast).
pub fn walk_markdown(text: &str) -> u64 {
    use markdown::mdast::Node;
    let Ok(root) = markdown::to_mdast(text, &markdown::ParseOptions::default()) else {
        return 0;
    };
    let mut sum = Sum::default();
    let mut todo = vec![&root];
    while let Some(node) = todo.pop() {
        sum.node();
        match node {
            Node::Text(t) => sum.text(&t.value),
            Node::InlineCode(c) => sum.text(&c.value),
            Node::Code(c) => sum.text(&c.value),
            Node::Html(h) => sum.text(&h.value),
            Node::Link(l) => sum.text(&l.url),
            Node::Image(i) => sum.text(&i.url),
            _ => {}
        }
        if let Some(children) = node.children() {
            todo.extend(children.iter());
        }
    }
    sum.0
}

pub const FORGO: &str = "forgo_lib_markdown";

pub const CONTENDERS: &[Contender] = &[
    Contender {
        name: FORGO,
        version: "this repository",
        produces: "a tree of blocks and inlines (an arena) that knows where each is written",
        html: |text| forgo_lib_markdown::Document::parse(text).to_html(),
        gfm: |text| forgo_lib_markdown::Document::parse_with(text, &forgo_gfm()).to_html(),
        walk: |text| walk_forgo(&forgo_lib_markdown::Document::parse(text)),
        hold: |text| {
            let doc = forgo_lib_markdown::Document::parse(text);
            forgo_bench_harness::alloc::checkpoint();
            std::hint::black_box(&doc);
        },
    },
    Contender {
        name: "pulldown-cmark",
        version: "0.13.6",
        produces: "a stream of events (a pull parser); no tree",
        html: |text| pulldown_html(text, false),
        gfm: |text| pulldown_html(text, true),
        walk: walk_pulldown,
        hold: |text| {
            let events: Vec<_> = pulldown_cmark::Parser::new(text).collect();
            forgo_bench_harness::alloc::checkpoint();
            std::hint::black_box(&events);
        },
    },
    Contender {
        name: "comrak",
        version: "1.4.0",
        produces: "a tree of nodes in an arena (a port of cmark-gfm)",
        html: |text| comrak::markdown_to_html(text, &comrak_options(false)),
        gfm: |text| comrak::markdown_to_html(text, &comrak_options(true)),
        walk: walk_comrak,
        hold: |text| {
            let arena = comrak::Arena::new();
            let root = comrak::parse_document(&arena, text, &comrak_options(false));
            forgo_bench_harness::alloc::checkpoint();
            std::hint::black_box(root);
        },
    },
    Contender {
        name: "markdown",
        version: "1.0.0",
        produces: "events, then HTML or a syntax tree (mdast); a port of micromark",
        html: |text| markdown_html(text, false),
        gfm: |text| markdown_html(text, true),
        walk: walk_markdown,
        hold: |text| {
            let tree = markdown::to_mdast(text, &markdown::ParseOptions::default());
            forgo_bench_harness::alloc::checkpoint();
            std::hint::black_box(&tree);
        },
    },
];

/// A contender by name.
pub fn contender(name: &str) -> Option<&'static Contender> {
    CONTENDERS.iter().find(|c| c.name == name)
}

// ---------------------------------------------------------------------------
// Spec examples, for compliance
// ---------------------------------------------------------------------------

/// An example of a spec: its Markdown and the HTML it should be.
pub struct Example {
    pub markdown: String,
    pub html: String,
    /// The extension it tests (`table`, `footnotes`...), or empty.
    pub extension: String,
}

impl Example {
    /// Whether `html` is what the example says (any HTML, for the examples
    /// that only check nothing crashes); `loosely`, but for line breaks
    /// between tags.
    pub fn matches(&self, html: &str, loosely: bool) -> bool {
        self.html == "<IGNORE>\n"
            || html == self.html
            || (loosely && normalized(html) == normalized(&self.html))
    }
}

/// The examples in a spec file (``` ```` example ``` blocks, `→` for tab).
pub fn examples(text: &str) -> Vec<Example> {
    let fence = "`".repeat(32);
    let mut out = Vec::new();
    let mut lines = text.lines();
    while let Some(line) = lines.next() {
        let Some(rest) = line.strip_prefix(&format!("{fence} example")) else {
            continue;
        };
        let (mut markdown, mut html) = (String::new(), String::new());
        let mut in_html = false;
        for line in lines.by_ref() {
            if line == fence {
                break;
            }
            if line == "." && !in_html {
                in_html = true;
                continue;
            }
            let target = if in_html { &mut html } else { &mut markdown };
            target.push_str(line);
            target.push('\n');
        }
        out.push(Example {
            markdown: markdown.replace('→', "\t"),
            html: html.replace('→', "\t"),
            extension: rest.trim().to_string(),
        });
    }
    out
}

/// The CommonMark spec's examples, if fetched.
pub fn commonmark_examples() -> Vec<Example> {
    std::fs::read_to_string(spec_dir("commonmark-spec-data").join("spec.txt"))
        .map(|t| examples(&t))
        .unwrap_or_default()
}

/// GFM's extension examples, if fetched: the GFM spec's (tables,
/// strikethrough, autolinks, the tag filter) and cmark-gfm's
/// `extensions.txt`.
pub fn gfm_examples() -> Vec<Example> {
    let dir = spec_dir("gfm-spec-data");
    let mut out: Vec<Example> = std::fs::read_to_string(dir.join("spec.txt"))
        .map(|t| examples(&t))
        .unwrap_or_default()
        .into_iter()
        .filter(|e| !e.extension.is_empty() && !e.extension.contains("disabled"))
        .collect();
    if let Ok(t) = std::fs::read_to_string(dir.join("extensions.txt")) {
        out.extend(
            examples(&t)
                .into_iter()
                .filter(|e| !e.extension.contains("disabled")),
        );
    }
    out
}

/// HTML with the line breaks between tags taken out, so output that
/// differs only in where it breaks lines compares equal.
pub fn normalized(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut lines = html.lines().map(str::trim_end).peekable();
    while let Some(line) = lines.next() {
        out.push_str(line);
        if let Some(next) = lines.peek()
            && !(line.ends_with('>') && next.starts_with('<'))
        {
            out.push('\n');
        }
    }
    out
}
