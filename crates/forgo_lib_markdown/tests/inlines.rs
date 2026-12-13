//! Inlines through the API: kinds, nesting, spans, links and images,
//! code, raw HTML, breaks, escapes and character references.

use forgo_lib_markdown::{Document, Inline, InlineKind, LinkKind};

/// The inlines of the first block.
fn inlines(doc: &Document) -> Vec<Inline<'_>> {
    doc.root().children().next().unwrap().inlines().collect()
}

#[test]
fn text_emphasis_and_spans() {
    let text = "Some *em* and **strong** _too_.\n";
    let doc = Document::parse(text);
    let i = inlines(&doc);
    let kinds: Vec<InlineKind> = i.iter().map(|i| i.kind()).collect();
    assert_eq!(
        kinds,
        [
            InlineKind::Text("Some "),
            InlineKind::Emphasis,
            InlineKind::Text(" and "),
            InlineKind::Strong,
            InlineKind::Text(" "),
            InlineKind::Emphasis,
            InlineKind::Text("."),
        ]
    );
    assert_eq!(&text[i[1].span()], "*em*");
    assert_eq!(&text[i[3].span()], "**strong**");
    let inner: Vec<InlineKind> = i[3].children().map(|c| c.kind()).collect();
    assert_eq!(inner, [InlineKind::Text("strong")]);
    let strong_text = i[3].children().next().unwrap();
    assert_eq!(strong_text.parent(), Some(i[3]));
    assert_eq!(i[3].parent(), None);
}

#[test]
fn nested_emphasis() {
    let doc = Document::parse("***both*** and *a **b** c*\n");
    let i = inlines(&doc);
    // `***both***` is emphasis around strong emphasis.
    assert_eq!(i[0].kind(), InlineKind::Emphasis);
    let strong = i[0].children().next().unwrap();
    assert_eq!(strong.kind(), InlineKind::Strong);
    let inner: Vec<InlineKind> = i[2].children().map(|c| c.kind()).collect();
    assert_eq!(
        inner,
        [
            InlineKind::Text("a "),
            InlineKind::Strong,
            InlineKind::Text(" c")
        ]
    );
}

#[test]
fn links_of_every_kind() {
    let text = "[inline](/a \"T\") [full][Ref] [ref][] [ref] <https://x.org> <me@x.org>\n\n[ref]: /r 'R'\n";
    let doc = Document::parse(text);
    let links: Vec<(LinkKind, &str, Option<&str>, String)> = inlines(&doc)
        .iter()
        .filter_map(|i| match i.kind() {
            InlineKind::Link(l) => Some((
                l.kind(),
                l.destination(),
                l.title(),
                text[i.span()].to_string(),
            )),
            _ => None,
        })
        .collect();
    assert_eq!(
        links,
        [
            (
                LinkKind::Inline,
                "/a",
                Some("T"),
                "[inline](/a \"T\")".to_string()
            ),
            (
                LinkKind::Reference,
                "/r",
                Some("R"),
                "[full][Ref]".to_string()
            ),
            (LinkKind::Collapsed, "/r", Some("R"), "[ref][]".to_string()),
            (LinkKind::Shortcut, "/r", Some("R"), "[ref]".to_string()),
            (
                LinkKind::Autolink,
                "https://x.org",
                None,
                "<https://x.org>".to_string()
            ),
            (
                LinkKind::Email,
                "mailto:me@x.org",
                None,
                "<me@x.org>".to_string()
            ),
        ]
    );
    // A link's children are its text.
    let first = inlines(&doc)[0];
    let text_kinds: Vec<InlineKind> = first.children().map(|c| c.kind()).collect();
    assert_eq!(text_kinds, [InlineKind::Text("inline")]);
}

#[test]
fn images_code_html_and_breaks() {
    let text = "![a *b*](/i.png) `x  y` <span class=\"c\">  \nnext\\\nlast\nend\n";
    let doc = Document::parse(text);
    let i = inlines(&doc);
    let InlineKind::Image(image) = i[0].kind() else {
        panic!("an image")
    };
    assert_eq!(image.destination(), "/i.png");
    assert_eq!(
        i[0].children().count(),
        2,
        "its description: text and emphasis"
    );
    assert_eq!(i[2].kind(), InlineKind::Code("x  y"));
    assert_eq!(i[4].kind(), InlineKind::Html("<span class=\"c\">"));
    assert_eq!(i[5].kind(), InlineKind::HardBreak);
    assert_eq!(i[7].kind(), InlineKind::HardBreak);
    assert_eq!(i[9].kind(), InlineKind::SoftBreak);
    assert_eq!(
        doc.to_html(),
        "<p><img src=\"/i.png\" alt=\"a b\" /> <code>x  y</code> <span class=\"c\"><br />\nnext<br />\nlast\nend</p>\n"
    );
}

#[test]
fn escapes_and_references() {
    let text = "\\*not\\* &amp; &copy; &#65;&#x42; &bogus; \\q\n";
    let doc = Document::parse(text);
    let joined: String = inlines(&doc)
        .iter()
        .map(|i| match i.kind() {
            InlineKind::Text(t) => t,
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(joined, "*not* & © AB &bogus; \\q");
    // An escaped character's span holds its backslash; the text after it
    // in the document joins it.
    let first = inlines(&doc)[0];
    assert_eq!(first.kind(), InlineKind::Text("*not"));
    assert_eq!(&text[first.span()], "\\*not");
    // In headings too, across a block quote's lines.
    let doc = Document::parse("> # A *b*\n> c [d\n> e](f)\n");
    let quote = doc.root().children().next().unwrap();
    let blocks: Vec<_> = quote.children().collect();
    assert!(
        blocks[0]
            .inlines()
            .any(|i| i.kind() == InlineKind::Emphasis)
    );
    let link = blocks[1]
        .inlines()
        .find(|i| matches!(i.kind(), InlineKind::Link(_)))
        .unwrap();
    assert_eq!(&doc.text()[link.span()], "[d\n> e](f)");
}

#[test]
fn text_pieces_are_joined() {
    // Brackets and `!` that make nothing stay one piece of text.
    let doc = Document::parse("Hello! [not a link] a * b\n");
    let kinds: Vec<InlineKind> = inlines(&doc).iter().map(|i| i.kind()).collect();
    assert_eq!(kinds, [InlineKind::Text("Hello! [not a link] a * b")]);
}

#[test]
fn blocks_without_inlines() {
    let doc = Document::parse("    code\n\n<div>\n");
    for block in doc.root().children() {
        assert_eq!(block.inlines().count(), 0);
    }
}
