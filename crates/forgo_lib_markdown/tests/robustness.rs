//! Parsing anything: every CommonMark spec example (when fetched) and some
//! documents of our own, cut short and with one character changed at every
//! position. No panic, the same HTML every time, and a well-formed tree:
//! spans inside the text, inside their parent's, in order; lists holding
//! only items. And inputs built to be slow, in time.

use forgo_lib_markdown::{Block, BlockKind, CodeBlock, Document, HtmlOptions, ParseOptions};
use std::path::PathBuf;
use std::time::{Duration, Instant};

const OURS: &[&str] = &[
    "# Title\n\nText *with* `code`.\n\n- one\n- two\n\n  more\n\n> quote\n> > deeper\n\n```rust\nfn main() {}\n```\n",
    "1. a\n   1. b\n      - c\n\n        code\n2. d\n\n<div>\n\nx\n</div>\n\n[ref]: /url 'title'\n",
    "\t- tab\n\t\t- tabs\n>\t> mixed\n    indented\n***\n___\nSetext\n===\n",
    "| a | b |\n|:-|-:|\n| `c\\|d` | ~~e~~ |\nf\n\n- [ ] task www.x.org\n- [x] done a@b.co\n\nNote[^1].\n\n[^1]: The note\n    more <style>x</style>\n",
    "---\ntitle: x\n...\n# x\n\n## x\n\n```js\na\n```\n[j](javascript:x)\n",
    "\u{feff}+++\r\na = 1\r\n+++\r\n<b>x</b>\r\n",
];

/// Characters that make and break blocks.
const PROBES: &[char] = &[
    ' ', '\t', '\n', '\r', '>', '-', '`', '<', '*', '[', '#', '=', '\0',
];

/// The documents: the spec's examples (and GFM's), if fetched, and ours.
fn documents() -> Vec<String> {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests");
    let mut docs: Vec<String> = OURS.iter().map(|s| s.to_string()).collect();
    for gfm in ["gfm-spec-data/spec.txt", "gfm-spec-data/extensions.txt"] {
        let Ok(text) = std::fs::read_to_string(dir.join(gfm)) else {
            continue;
        };
        let fence = "`".repeat(32);
        let mut lines = text.lines();
        while let Some(line) = lines.next() {
            let Some(kind) = line.strip_prefix(&format!("{fence} example")) else {
                continue;
            };
            let mut md = String::new();
            for line in lines.by_ref() {
                if line == "." {
                    break;
                }
                md.push_str(line);
                md.push('\n');
            }
            // The extension examples only (the core ones are CommonMark's).
            if gfm.ends_with("extensions.txt") || !kind.trim().is_empty() {
                docs.push(md.replace('→', "\t"));
            }
        }
    }
    let path = dir.join("commonmark-spec-data/spec.txt");
    match std::fs::read_to_string(path) {
        Ok(spec) => {
            let fence = "`".repeat(32);
            let open = format!("{fence} example");
            let mut lines = spec.lines();
            while let Some(line) = lines.next() {
                if line == open {
                    let mut md = String::new();
                    for line in lines.by_ref() {
                        if line == "." {
                            break;
                        }
                        md.push_str(line);
                        md.push('\n');
                    }
                    docs.push(md.replace('→', "\t"));
                }
            }
        }
        Err(e) if std::env::var_os("COMMONMARK_SPEC_REQUIRED").is_some() => {
            panic!("the CommonMark spec is required: {e}")
        }
        Err(_) => {}
    }
    docs
}

/// Parse (as CommonMark, as GFM, and with front matter), write, and
/// check the tree.
fn check(text: &str) {
    check_with(text, &ParseOptions::default());
    check_with(text, &ParseOptions::gfm().with_front_matter(true));
}

fn check_with(text: &str, options: &ParseOptions) {
    let doc = Document::parse_with(text, options);
    let html = doc.to_html();
    assert_eq!(
        Document::parse_with(text, options).to_html(),
        html,
        "{text:?}"
    );
    // Every HTML option at once, and a code block hook.
    let hook = |code: &CodeBlock<'_>, out: &mut String| {
        out.push_str(code.language());
        code.text().len() % 2 == 0
    };
    let all = HtmlOptions::safe()
        .with_heading_id_prefix("h-")
        .with_hard_breaks(true)
        .with_highlighter(&hook);
    let _ = doc.to_html_with(&all);
    if let Some(front) = doc.front_matter() {
        assert_eq!(&text[front.text_span()], front.text());
        assert_eq!(front.block(), doc.root().children().next().unwrap());
    }
    let root = doc.root();
    assert_eq!(root.span(), 0..text.len());
    // Without recursion: deep inputs.
    let mut todo: Vec<Block<'_>> = vec![root];
    while let Some(block) = todo.pop() {
        let span = block.span();
        assert!(
            span.start <= span.end && span.end <= text.len(),
            "{text:?}: {span:?}"
        );
        assert!(text.is_char_boundary(span.start) && text.is_char_boundary(span.end));
        let _ = block.content();
        let _ = block.plain_text();
        let mut prev_end = span.start;
        for child in block.children() {
            let c = child.span();
            assert!(
                c.start >= prev_end && c.end <= span.end,
                "{text:?}: {c:?} in {span:?}"
            );
            prev_end = c.end;
            assert_eq!(child.parent(), Some(block));
            let in_list = matches!(block.kind(), BlockKind::List(_));
            let item = matches!(child.kind(), BlockKind::Item(_));
            assert_eq!(in_list, item, "{text:?}: lists hold items, and only lists");
            let in_table = matches!(block.kind(), BlockKind::Table { .. });
            let row = matches!(child.kind(), BlockKind::TableRow { .. });
            assert_eq!(in_table, row, "{text:?}: tables hold rows, and only tables");
            if let BlockKind::Table { columns } = block.kind() {
                assert_eq!(
                    child.children().count(),
                    columns,
                    "{text:?}: a cell per column"
                );
            }
            todo.push(child);
        }
    }
}

#[test]
fn every_cut_and_change() {
    let docs = documents();
    let mut n = 0;
    for doc in &docs {
        let cuts: Vec<usize> = (0..=doc.len())
            .filter(|&i| doc.is_char_boundary(i))
            .collect();
        for (k, &i) in cuts.iter().enumerate() {
            check(&doc[..i]);
            let probe = PROBES[k % PROBES.len()];
            // Inserted, and in place of the character there.
            let mut inserted = doc.clone();
            inserted.insert(i, probe);
            check(&inserted);
            if i < doc.len() {
                let len = doc[i..].chars().next().map_or(0, char::len_utf8);
                let mut replaced = doc.clone();
                replaced.replace_range(i..i + len, &probe.to_string());
                check(&replaced);
            }
            n += 3;
        }
    }
    eprintln!("{} documents, about {n} variants", docs.len());
}

/// Inputs that are slow to parse if anything is quadratic.
#[test]
fn pathological_inputs_parse_in_time() {
    let cases = [
        ("nested block quotes", format!("{}a\n", ">".repeat(100_000))),
        (
            "nested lists",
            (0..1000)
                .map(|i| format!("{}- a\n", "  ".repeat(i)))
                .collect(),
        ),
        (
            "list markers on one line",
            format!("{}a\n", "- ".repeat(50_000)),
        ),
        (
            "ordered markers on one line",
            format!("{}a\n", "1. ".repeat(30_000)),
        ),
        ("many lines", "a\n".repeat(200_000)),
        ("many blank lines", "\n".repeat(200_000)),
        (
            "many definitions",
            (0..20_000).map(|i| format!("[l{i}]: /u{i}\n")).collect(),
        ),
        ("long label", format!("[{}]: /u\n", "a".repeat(100_000))),
        ("unclosed fences", "```\n".repeat(50_000)),
        ("many HTML starts", "<div>\n".repeat(50_000)),
        (
            "quote and list markers",
            "> - > - > - ".repeat(10_000) + "a\n",
        ),
        ("tabs", "\t".repeat(100_000) + "a\n"),
        // Inlines: cmark's pathological cases, and unclosed quotes.
        (
            "nested strong emphasis",
            "*a **a ".repeat(10_000) + "b" + &" a** a*".repeat(10_000),
        ),
        ("emphasis closers, no openers", "a_ ".repeat(30_000)),
        ("emphasis openers, no closers", "_a ".repeat(30_000)),
        ("mismatched openers and closers", "*a_ ".repeat(50_000)),
        (
            "closers a multiple of three",
            "a**b".to_string() + &"c* ".repeat(50_000),
        ),
        ("link openers and emphasis closers", "[ a_".repeat(50_000)),
        ("link closers, no openers", "a]".repeat(50_000)),
        ("link openers, no closers", "[a".repeat(50_000)),
        ("[ (]( repeated", "[ (](".repeat(80_000)),
        ("![[]() repeated", "![[]()".repeat(80_000)),
        (
            "nested brackets",
            "[".repeat(50_000) + "a" + &"]".repeat(50_000),
        ),
        (
            "nested emphasis runs",
            "*".repeat(50_000) + "a" + &"*".repeat(50_000),
        ),
        ("undefined references", "[a]".repeat(50_000)),
        (
            "backtick runs",
            (1..5000).map(|i| format!("e{}", "`".repeat(i))).collect(),
        ),
        ("unclosed links A", "[a](<b".repeat(30_000)),
        ("unclosed links B", "[a](b".repeat(30_000)),
        ("unclosed titles", "[a](b \"".repeat(30_000)),
        (
            "unclosed comments",
            "</".to_string() + &"<!--".repeat(100_000),
        ),
        ("unclosed processing", "<?".repeat(100_000)),
        ("unclosed CDATA", "<![CDATA[".repeat(50_000)),
        ("unclosed declarations", "<!A".repeat(100_000)),
        ("unclosed attribute quotes", "<a b=\"".repeat(30_000)),
        ("NUL", "abc\0de\0".repeat(10_000)),
        ("same headings", "# a\n# a-1\n".repeat(20_000)),
        (
            "unclosed front matter",
            "---\n".to_string() + &"a: 1\n".repeat(100_000),
        ),
    ];
    for (name, text) in cases {
        let start = Instant::now();
        let options = ParseOptions::default().with_front_matter(true);
        let doc = Document::parse_with(&text, &options);
        let _ = doc.to_html();
        let _ = doc.to_html_with(&HtmlOptions::safe().with_heading_ids(true));
        let elapsed = start.elapsed();
        // Generous for debug builds; each takes milliseconds in release.
        assert!(elapsed < Duration::from_secs(10), "{name}: {elapsed:?}");
    }
    let gfm_cases = [
        (
            "table columns",
            "|a".repeat(20_000) + "|\n" + &"|-".repeat(20_000) + "|\n",
        ),
        (
            "rows wider than the header",
            "|a|\n|-|\n".to_string() + &format!("{}\n", "|b".repeat(50_000)).repeat(20),
        ),
        (
            "many table rows",
            "|a|b|\n|-|-|\n".to_string() + &"|c|d|\n".repeat(50_000),
        ),
        ("tildes", "~a ".repeat(50_000) + &"~~b~ ".repeat(20_000)),
        ("www repeated", "www.a.com ".repeat(30_000)),
        ("www with no end", "www.".to_string() + &"a.".repeat(50_000)),
        ("schemes", "http://".repeat(50_000)),
        ("at signs", "a@".repeat(50_000)),
        ("emails", "a.b@c.de ".repeat(30_000)),
        ("long local parts", ("x".repeat(1000) + "@").repeat(200)),
        (
            "footnote references",
            "[^n]".repeat(50_000) + "\n\n[^n]: note\n",
        ),
        (
            "footnote definitions",
            (0..20_000).map(|i| format!("[^{i}]: n\n")).collect(),
        ),
    ];
    for (name, text) in gfm_cases {
        let start = Instant::now();
        let doc = Document::parse_with(&text, &ParseOptions::gfm());
        let _ = doc.to_html();
        let elapsed = start.elapsed();
        assert!(
            elapsed < Duration::from_secs(10),
            "{name} (GFM): {elapsed:?}"
        );
    }
}
