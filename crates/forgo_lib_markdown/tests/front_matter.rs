//! Front matter: YAML between `---` lines and TOML between `+++` lines at
//! the start of a document, off unless asked for.

use forgo_lib_markdown::{BlockKind, Document, FrontMatterFormat, ParseOptions};

fn parse(text: &str) -> Document {
    Document::parse_with(text, &ParseOptions::default().with_front_matter(true))
}

#[test]
fn yaml_front_matter() {
    let text = "---\ntitle: Hi\ndate: 2026-12-13\n---\n# Hi\n\nText\n";
    let doc = parse(text);
    let front = doc.front_matter().unwrap();
    assert_eq!(front.format(), FrontMatterFormat::Yaml);
    assert_eq!(front.text(), "title: Hi\ndate: 2026-12-13\n");
    assert_eq!(front.text_span(), 4..31);
    // It's the first block: its span takes in the fences.
    let blocks: Vec<_> = doc.root().children().collect();
    assert_eq!(
        blocks[0].kind(),
        BlockKind::FrontMatter {
            format: FrontMatterFormat::Yaml
        }
    );
    assert_eq!(blocks[0], front.block());
    assert_eq!(
        &text[blocks[0].span()],
        "---\ntitle: Hi\ndate: 2026-12-13\n---"
    );
    assert_eq!(blocks[0].line(), 1);
    assert_eq!(blocks[0].content(), front.text());
    // The Markdown after it, with its lines counted from the file's start.
    assert_eq!(
        blocks[1].kind(),
        BlockKind::Heading {
            level: 1,
            setext: false
        }
    );
    assert_eq!(blocks[1].line(), 5);
    assert_eq!(&text[blocks[2].span()], "Text");
    assert_eq!(blocks[2].line(), 7);
    assert_eq!(doc.to_html(), "<h1>Hi</h1>\n<p>Text</p>\n");
    assert_eq!(
        format!("{doc:?}"),
        "Document\n  FrontMatter { format: Yaml } \"title: Hi\\ndate: 2026-12-13\\n\"\n  \
         Heading { level: 1, setext: false } \"Hi\"\n  Paragraph \"Text\""
    );
}

#[test]
fn closing_fences() {
    let doc = parse("---\na: 1\n...\nText\n");
    assert_eq!(doc.front_matter().unwrap().text(), "a: 1\n");
    assert_eq!(doc.to_html(), "<p>Text</p>\n");
    let doc = parse("+++\na = 1\n+++\nText\n");
    let front = doc.front_matter().unwrap();
    assert_eq!(front.format(), FrontMatterFormat::Toml);
    assert_eq!(front.text(), "a = 1\n");
    // `...` closes YAML only.
    let doc = parse("+++\na = 1\n...\n+++\n");
    assert_eq!(doc.front_matter().unwrap().text(), "a = 1\n...\n");
    // Spaces and tabs may follow a fence.
    let doc = parse("--- \t\na: 1\n---\t\nText");
    assert_eq!(doc.front_matter().unwrap().text(), "a: 1\n");
    // Empty, and at the very end.
    assert_eq!(parse("---\n---\n").front_matter().unwrap().text(), "");
    assert_eq!(parse("---\n---\n").to_html(), "");
    let doc = parse("---\na: 1\n---");
    assert_eq!(doc.front_matter().unwrap().text(), "a: 1\n");
    assert_eq!(doc.front_matter().unwrap().block().span(), 0..12);
}

#[test]
fn not_front_matter() {
    // Off by default, and not part of GFM.
    let text = "---\ntitle: Hi\n---\n";
    for doc in [
        Document::parse(text),
        Document::parse_with(text, &ParseOptions::gfm()),
    ] {
        assert!(doc.front_matter().is_none());
        assert_eq!(doc.to_html(), "<hr />\n<h2>title: Hi</h2>\n");
    }
    // Without a closing fence, it's Markdown.
    let doc = parse("---\ntitle: Hi\n\nText\n");
    assert!(doc.front_matter().is_none());
    assert_eq!(doc.to_html(), "<hr />\n<p>title: Hi</p>\n<p>Text</p>\n");
    // Only at the very start, and only three of `-` or `+`, unindented.
    for text in [
        "\n---\na: 1\n---\n",
        " ---\na: 1\n---\n",
        "----\na: 1\n----\n",
        "***\na: 1\n***\n",
        "--- a\nb: 1\n---\n",
        "+++\na = 1\n---\n",
    ] {
        assert!(parse(text).front_matter().is_none(), "{text:?}");
    }
    // A fence only closes when it's the whole line.
    let doc = parse("---\na: 1\n --- \n----\n---\n");
    assert_eq!(doc.front_matter().unwrap().text(), "a: 1\n --- \n----\n");
}

#[test]
fn line_endings_and_byte_order_mark() {
    let text = "\u{feff}---\r\na: 1\r\n---\r\n# Hi\r\n";
    let doc = parse(text);
    let front = doc.front_matter().unwrap();
    assert_eq!(front.text(), "a: 1\r\n");
    assert_eq!(front.text_span(), 8..14);
    assert_eq!(front.block().span(), 3..17);
    let heading = doc.root().children().nth(1).unwrap();
    assert_eq!(heading.line(), 4);
    assert_eq!(doc.to_html(), "<h1>Hi</h1>\n");
    let doc = parse("---\ra: 1\r---\rText");
    assert_eq!(doc.front_matter().unwrap().text(), "a: 1\r");
    assert_eq!(doc.to_html(), "<p>Text</p>\n");
}

#[test]
fn with_gfm() {
    let options = ParseOptions::gfm().with_front_matter(true);
    let text = "---\ntags: [a]\n---\n| a |\n| - |\n| b |\n";
    let doc = Document::parse_with(text, &options);
    assert!(doc.front_matter().is_some());
    assert!(doc.to_html().starts_with("<table>"));
}

#[cfg(feature = "yaml")]
#[test]
fn yaml_values_and_edits() {
    let text = "---\ntitle: Hello   # the title\ndraft: true\n---\nText\n";
    let doc = parse(text);
    let front = doc.front_matter().unwrap();
    let mut yaml = front.yaml().unwrap();
    assert_eq!(yaml.get_as::<String>("title").unwrap(), "Hello");
    assert!(yaml.get_as::<bool>("draft").unwrap());
    // Edit it and write it back in place: the rest stays as it was.
    yaml.set("draft", false).unwrap();
    let mut edited = text.to_string();
    edited.replace_range(front.text_span(), &yaml.to_string());
    assert_eq!(
        edited,
        "---\ntitle: Hello   # the title\ndraft: false\n---\nText\n"
    );
    // Errors say where they are in the Markdown.
    let text = "\u{feff}---\r\ntitle: Hi\r\nlist: [a, b\r\n---\r\n";
    let err = parse(text).front_matter().unwrap().yaml().unwrap_err();
    assert_eq!(err.line(), Some(3), "{err}");
    let err = parse("---\na: 1\nb: \"x\n---\n")
        .front_matter()
        .unwrap()
        .yaml();
    let err = err.unwrap_err();
    assert_eq!(
        (err.line(), err.column(), err.offset()),
        (Some(3), Some(4), Some(12))
    );
    // TOML's fences, read as YAML anyway.
    let doc = parse("+++\na: 1\n+++\n");
    assert_eq!(
        doc.front_matter()
            .unwrap()
            .yaml()
            .unwrap()
            .get_as::<i64>("a")
            .unwrap(),
        1
    );
}

#[cfg(feature = "toml")]
#[test]
fn toml_values_and_edits() {
    let text = "+++\ntitle = \"Hello\" # the title\nweight = 3\n+++\nText\n";
    let doc = parse(text);
    let front = doc.front_matter().unwrap();
    let mut toml = front.toml().unwrap();
    assert_eq!(toml.get_as::<String>("title").unwrap(), "Hello");
    assert_eq!(toml.get_as::<i64>("weight").unwrap(), 3);
    toml.set("weight", 4).unwrap();
    let mut edited = text.to_string();
    edited.replace_range(front.text_span(), &toml.to_string());
    assert_eq!(
        edited,
        "+++\ntitle = \"Hello\" # the title\nweight = 4\n+++\nText\n"
    );
    let err = parse("+++\na = 1\nb = \"x\n+++\n")
        .front_matter()
        .unwrap()
        .toml();
    let err = err.unwrap_err();
    assert_eq!(
        (err.line(), err.column(), err.offset()),
        (Some(3), Some(5), Some(14))
    );
}
