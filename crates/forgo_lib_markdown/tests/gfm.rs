//! GitHub Flavored Markdown through the API: tables, task lists,
//! strikethrough, autolinks, footnotes and the tag filter, each on its own
//! and off by default.

use forgo_lib_markdown::{Align, BlockKind, Document, InlineKind, LinkKind, ParseOptions};

fn gfm(text: &str) -> Document {
    Document::parse_with(text, &ParseOptions::gfm())
}

#[test]
fn tables() {
    let text = "| Name | Count |\n| :--- | ----: |\n| *a* | 1 |\n| b \\| c |\n";
    let doc = gfm(text);
    let table = doc.root().children().next().unwrap();
    assert_eq!(table.kind(), BlockKind::Table { columns: 2 });
    assert_eq!(&text[table.span()], text.trim_end());
    let rows: Vec<_> = table.children().collect();
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[0].kind(), BlockKind::TableRow { header: true });
    assert_eq!(rows[1].kind(), BlockKind::TableRow { header: false });
    let header: Vec<_> = rows[0].children().collect();
    assert_eq!(
        header[0].kind(),
        BlockKind::TableCell { align: Align::Left }
    );
    assert_eq!(
        header[1].kind(),
        BlockKind::TableCell {
            align: Align::Right
        }
    );
    assert_eq!(&text[header[1].span()], "Count");
    // Cells hold inlines; `\|` is a pipe; short rows get empty cells.
    let cell = rows[1].children().next().unwrap();
    assert_eq!(cell.inlines().next().unwrap().kind(), InlineKind::Emphasis);
    let piped: Vec<_> = rows[2].children().collect();
    assert_eq!(piped.len(), 2);
    assert_eq!(
        piped[0]
            .inlines()
            .map(|i| format!("{:?}", i.kind()))
            .collect::<String>(),
        "Text(\"b | c\")"
    );
    assert_eq!(piped[1].inlines().count(), 0);
    // The header and delimiter rows must have as many cells.
    assert!(!gfm("| a | b |\n| - |\n").to_html().contains("<table>"));
}

#[test]
fn task_lists() {
    let doc = gfm("- [ ] todo\n- [x] done\n- [X] also\n- [y] not\n\n1. [ ] numbered\n");
    let items: Vec<Option<bool>> = doc
        .root()
        .children()
        .flat_map(|list| list.children().collect::<Vec<_>>())
        .map(|item| match item.kind() {
            BlockKind::Item(list) => list.task(),
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(
        items,
        [Some(false), Some(true), Some(true), None, Some(false)]
    );
    let html = doc.to_html();
    assert!(html.contains("<li><input type=\"checkbox\" disabled=\"\" /> todo</li>"));
    assert!(html.contains("<li>[y] not</li>"));
    // Loose: the checkbox, then the paragraph.
    assert_eq!(
        gfm("- [x] a\n\n- b\n").to_html(),
        "<ul>\n<li><input type=\"checkbox\" checked=\"\" disabled=\"\" /> \n<p>a</p>\n</li>\n<li>\n<p>b</p>\n</li>\n</ul>\n"
    );
}

#[test]
fn strikethrough() {
    let doc = gfm("~~gone~~ ~one~ ~~~three~~~ ~mixed~~\n");
    let paragraph = doc.root().children().next().unwrap();
    let kinds: Vec<_> = paragraph.inlines().map(|i| i.kind()).collect();
    assert_eq!(kinds[0], InlineKind::Strikethrough);
    assert_eq!(kinds[2], InlineKind::Strikethrough);
    assert_eq!(
        doc.to_html(),
        "<p><del>gone</del> <del>one</del> ~~~three~~~ ~mixed~~</p>\n"
    );
}

#[test]
fn autolinks() {
    let text = "Visit www.example.com/a, https://x.org/b_(c). Mail me@x.org or mailto:you@y.co!\n";
    let doc = gfm(text);
    let links: Vec<(LinkKind, String, String)> = doc
        .root()
        .children()
        .next()
        .unwrap()
        .inlines()
        .filter_map(|i| match i.kind() {
            InlineKind::Link(l) => Some((
                l.kind(),
                l.destination().to_string(),
                text[i.span()].to_string(),
            )),
            _ => None,
        })
        .collect();
    assert_eq!(
        links,
        [
            (
                LinkKind::Autolink,
                "http://www.example.com/a".into(),
                "www.example.com/a".into()
            ),
            (
                LinkKind::Autolink,
                "https://x.org/b_(c)".into(),
                "https://x.org/b_(c)".into()
            ),
            (LinkKind::Email, "mailto:me@x.org".into(), "me@x.org".into()),
            (
                LinkKind::Email,
                "mailto:you@y.co".into(),
                "mailto:you@y.co".into()
            ),
        ]
    );
    // Not in link text, nor without the option.
    assert!(
        !gfm("[www.a.com](/x)\n")
            .to_html()
            .contains("http://www.a.com")
    );
    assert!(!Document::parse(text).to_html().contains("<a"));
}

#[test]
fn footnotes() {
    let text = "One[^b] two[^a] again[^b] none[^c].\n\n[^a]: First *note*.\n[^b]:\n    > quoted\n";
    let doc = gfm(text);
    let refs: Vec<(String, u32)> = doc
        .root()
        .children()
        .next()
        .unwrap()
        .inlines()
        .filter_map(|i| match i.kind() {
            InlineKind::FootnoteReference { label, number } => Some((label.to_string(), number)),
            _ => None,
        })
        .collect();
    // Numbered by first reference; `[^c]` has no definition: text.
    assert_eq!(refs, [("b".into(), 1), ("a".into(), 2), ("b".into(), 1)]);
    let defs: Vec<BlockKind> = doc.root().children().skip(1).map(|b| b.kind()).collect();
    assert_eq!(
        defs,
        [
            BlockKind::FootnoteDefinition { label: "a" },
            BlockKind::FootnoteDefinition { label: "b" }
        ]
    );
    let html = doc.to_html();
    assert!(html.contains("none[^c].</p>"), "{html}");
    assert!(html.contains("<li id=\"fn-b\">\n<blockquote>"), "{html}");
    assert!(html.contains("id=\"fnref-b-2\""), "{html}");
    assert!(html.ends_with("</ol>\n</section>\n"), "{html}");
}

#[test]
fn tag_filter_and_defaults() {
    let text = "<script>x</script>\n\na <title>b</title> <div>\n";
    let html = gfm(text).to_html();
    assert_eq!(
        html,
        "&lt;script>x&lt;/script>\n<p>a &lt;title>b&lt;/title> <div></p>\n"
    );
    // Off by default: CommonMark alone.
    assert_eq!(
        Document::parse(text).to_html(),
        "<script>x</script>\n<p>a <title>b</title> <div></p>\n"
    );
    // Each extension on its own.
    let tables_only = ParseOptions::default().with_tables(true);
    let html = Document::parse_with("|a|\n|-|\n~~b~~\n", &tables_only).to_html();
    assert!(html.contains("<table>") && html.contains("~~b~~"), "{html}");
}
