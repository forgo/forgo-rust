//! Blocks through the API: their kinds, where they are, their content,
//! lists, code blocks, definitions, line endings.

use forgo_lib_markdown::{Block, BlockKind, Document};

fn blocks(doc: &Document) -> Vec<Block<'_>> {
    doc.root().children().collect()
}

#[test]
fn kinds_spans_and_lines() {
    let text = "# Title\n\nSome text\nover two lines.\n\n---\n\n    code\n";
    let doc = Document::parse(text);
    let b = blocks(&doc);
    assert_eq!(b.len(), 4);
    assert_eq!(
        b[0].kind(),
        BlockKind::Heading {
            level: 1,
            setext: false
        }
    );
    assert_eq!(&text[b[0].span()], "# Title");
    assert_eq!(b[0].content(), "Title");
    assert_eq!(b[1].kind(), BlockKind::Paragraph);
    assert_eq!(&text[b[1].span()], "Some text\nover two lines.");
    assert_eq!(b[1].content(), "Some text\nover two lines.");
    assert_eq!(b[1].line(), 3);
    assert_eq!(b[2].kind(), BlockKind::ThematicBreak);
    assert_eq!(&text[b[2].span()], "---");
    assert_eq!(
        b[3].kind(),
        BlockKind::CodeBlock {
            fenced: false,
            info: ""
        }
    );
    assert_eq!(b[3].content(), "code\n");
    assert_eq!(b[3].line(), 8);
    for block in &b {
        assert_eq!(block.parent(), Some(doc.root()));
    }
    assert_eq!(doc.root().parent(), None);
    assert_eq!(doc.root().span(), 0..text.len());
}

#[test]
fn headings_of_both_kinds() {
    let doc = Document::parse("## Two ##\nSetext\n---\n###### six\n####### seven\n");
    let b = blocks(&doc);
    assert_eq!(b[0].content(), "Two");
    assert_eq!(
        b[1].kind(),
        BlockKind::Heading {
            level: 2,
            setext: true
        }
    );
    assert_eq!(&doc.text()[b[1].span()], "Setext\n---");
    assert_eq!(
        b[2].kind(),
        BlockKind::Heading {
            level: 6,
            setext: false
        }
    );
    // Seven `#`s are a paragraph, which the heading line above doesn't
    // continue.
    assert_eq!(b[3].kind(), BlockKind::Paragraph);
    assert_eq!(b[3].content(), "####### seven");
}

#[test]
fn lists_tight_and_loose() {
    let doc = Document::parse("- a\n- b\n\n1) x\n2) y\n\n   z\n\n7. seven\n");
    let b = blocks(&doc);
    let BlockKind::List(bullets) = b[0].kind() else {
        panic!("a list")
    };
    assert!(!bullets.is_ordered() && bullets.is_tight());
    assert_eq!(bullets.marker(), '-');
    assert_eq!(b[0].children().count(), 2);
    let BlockKind::List(numbers) = b[1].kind() else {
        panic!("a list")
    };
    assert!(numbers.is_ordered() && !numbers.is_tight());
    assert_eq!((numbers.marker(), numbers.start()), (')', 1));
    let second = b[1].children().nth(1).unwrap();
    assert_eq!(second.children().count(), 2, "y and z");
    // A different delimiter starts a new list.
    let BlockKind::List(seven) = b[2].kind() else {
        panic!("a list")
    };
    assert_eq!((seven.marker(), seven.start()), ('.', 7));
    // Items say their list's tightness.
    let BlockKind::Item(item) = second.kind() else {
        panic!("an item")
    };
    assert!(!item.is_tight());
    assert_eq!(
        doc.to_html(),
        "<ul>\n<li>a</li>\n<li>b</li>\n</ul>\n<ol>\n<li>\n<p>x</p>\n</li>\n<li>\n<p>y</p>\n<p>z</p>\n</li>\n</ol>\n<ol start=\"7\">\n<li>seven</li>\n</ol>\n"
    );
    // Lists and items end with their last block, not the blank line after.
    assert_eq!(&doc.text()[b[0].span()], "- a\n- b");
}

#[test]
fn nesting() {
    let text = "> quote\n> - item\n>   more\n>\n>   ```\n>   code\n>   ```\nafter\n";
    let doc = Document::parse(text);
    let quote = blocks(&doc)[0];
    assert_eq!(quote.kind(), BlockKind::BlockQuote);
    assert_eq!(
        &text[quote.span()],
        "> quote\n> - item\n>   more\n>\n>   ```\n>   code\n>   ```"
    );
    let inside: Vec<Block> = quote.children().collect();
    assert_eq!(inside[0].content(), "quote");
    let item = inside[1].children().next().unwrap();
    let in_item: Vec<Block> = item.children().collect();
    assert_eq!(in_item[0].content(), "item\nmore");
    assert_eq!(
        in_item[1].kind(),
        BlockKind::CodeBlock {
            fenced: true,
            info: ""
        }
    );
    assert_eq!(in_item[1].content(), "code\n");
    assert_eq!(&text[in_item[1].span()], "```\n>   code\n>   ```");
    assert_eq!(blocks(&doc)[1].content(), "after");
}

#[test]
fn code_blocks() {
    let doc = Document::parse(
        "```  rust   extra\nfn main() {}\n\n```\n~~~ a\\*b&amp;\n~~~\n```\nunclosed\n",
    );
    let b = blocks(&doc);
    assert_eq!(
        b[0].kind(),
        BlockKind::CodeBlock {
            fenced: true,
            info: "rust   extra"
        }
    );
    assert_eq!(b[0].content(), "fn main() {}\n\n");
    // Backslash escapes are decoded in info strings.
    assert!(matches!(b[1].kind(), BlockKind::CodeBlock { info, .. } if info.starts_with("a*b")));
    assert_eq!(b[1].content(), "");
    // An unclosed fence runs to the end of the document.
    assert_eq!(b[2].content(), "unclosed\n");
    // Tabs taken in part by the indentation leave their spaces.
    let doc = Document::parse("- foo\n\n\t\tbar\n");
    let item = blocks(&doc)[0].children().next().unwrap();
    let code = item.children().nth(1).unwrap();
    assert_eq!(code.content(), "  bar\n");
    // Trailing blank lines aren't part of an indented code block.
    let doc = Document::parse("    a\n\n    b\n   \n\nc\n");
    assert_eq!(blocks(&doc)[0].content(), "a\n\nb\n");
    assert_eq!(&doc.text()[blocks(&doc)[0].span()], "    a\n\n    b");
}

#[test]
fn html_blocks() {
    let doc = Document::parse("<div>\n*hi*\n</div>\n\n<!-- a\n\nb -->\nafter\n");
    let b = blocks(&doc);
    assert_eq!(b[0].kind(), BlockKind::HtmlBlock);
    assert_eq!(b[0].content(), "<div>\n*hi*\n</div>\n");
    assert_eq!(b[1].content(), "<!-- a\n\nb -->\n");
    assert_eq!(&doc.text()[b[1].span()], "<!-- a\n\nb -->");
    assert_eq!(b[2].content(), "after");
}

#[test]
fn link_reference_definitions() {
    let text = "[Docs]: https://example.com \"The docs\"\n[docs]: /second\n> [quoted\n> label]: </a b> 'it\\'s'\n\nText.\n";
    let doc = Document::parse(text);
    // Definitions aren't blocks: only the quote (now empty) and the text.
    let b = blocks(&doc);
    assert_eq!(b.len(), 2);
    assert_eq!(b[0].children().count(), 0);
    assert_eq!(doc.definitions().len(), 3);
    let docs = doc.definition("  DOCS ").unwrap();
    assert_eq!(docs.label(), "Docs");
    assert_eq!(docs.destination(), "https://example.com");
    assert_eq!(docs.title(), Some("The docs"));
    let quoted = doc.definition("Quoted Label").unwrap();
    assert_eq!(quoted.label(), "quoted\nlabel");
    assert_eq!(quoted.destination(), "/a b");
    assert_eq!(quoted.title(), Some("it's"));
    assert!(doc.definition("missing").is_none());
    let labels: Vec<&str> = doc.definitions().map(|d| d.label()).collect();
    assert_eq!(labels, ["Docs", "docs", "quoted\nlabel"]);
    // A paragraph that starts with definitions keeps the rest.
    let doc = Document::parse("[a]: /a\nthen text\n");
    assert_eq!(blocks(&doc)[0].content(), "then text");
    assert_eq!(&doc.text()[blocks(&doc)[0].span()], "then text");
}

#[test]
fn line_endings_bom_and_nul() {
    for text in [
        "# a\r\nb\r\n\r\n- c\r\n",
        "# a\rb\r\r- c\r",
        "\u{feff}# a\nb\n\n- c\n",
    ] {
        let doc = Document::parse(text);
        assert_eq!(
            doc.to_html(),
            "<h1>a</h1>\n<p>b</p>\n<ul>\n<li>c</li>\n</ul>\n",
            "{text:?}"
        );
    }
    let doc = Document::parse("a\0b\n\n    \0\n");
    assert_eq!(
        doc.to_html(),
        "<p>a\u{fffd}b</p>\n<pre><code>\u{fffd}\n</code></pre>\n"
    );
    assert_eq!(Document::parse("").to_html(), "");
    assert_eq!(Document::parse("\n\n  \n").root().children().count(), 0);
}

#[test]
fn debug_is_an_outline() {
    let doc = Document::parse("> - one\n");
    assert_eq!(
        format!("{doc:?}"),
        "Document\n  BlockQuote\n    List(List { marker: '-', tight: true })\n      Item(List { marker: '-', tight: true })\n        Paragraph \"one\""
    );
}

#[test]
fn fenced_code_lines() {
    // Lines of a top-level fenced block: plain ones, blank ones, ones that
    // start with the fence character but don't close it, indented ones.
    let text = "```\nplain\n\n`` not a close\n  indented\n\ttab\n~~~\n````\nafter\n";
    let doc = Document::parse(text);
    let blocks: Vec<_> = doc.root().children().collect();
    assert_eq!(
        blocks[0].content(),
        "plain\n\n`` not a close\n  indented\n\ttab\n~~~\n"
    );
    assert_eq!(
        &text[blocks[0].span()],
        &text[..text.find("````").unwrap() + 4]
    );
    assert_eq!(blocks[1].content(), "after");
    // An indented fence takes up to its indentation off each line.
    let doc = Document::parse("  ```\n  a\n b\nc\n  ```\n");
    assert_eq!(doc.root().children().next().unwrap().content(), "a\nb\nc\n");
    // In a list item the full rules apply.
    let doc = Document::parse("- ```\n  x\n y\n");
    let html = doc.to_html();
    assert_eq!(
        html,
        "<ul>\n<li>\n<pre><code>x\n</code></pre>\n</li>\n</ul>\n<p>y</p>\n"
    );
}
