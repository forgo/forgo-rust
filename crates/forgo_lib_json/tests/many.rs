//! `Document::parse_many`: concatenated JSON values, one document each.

use forgo_lib_json::{Document, ErrorKind, ParseOptions};

/// The documents of `text`, checked against parsing each value on its own
/// and against the text: their texts, one after another, are the text.
fn many(text: &str) -> Vec<Document> {
    let docs = Document::parse_many(text).unwrap_or_else(|e| panic!("{text:?}: {e}"));
    let joined: String = docs.iter().map(|d| d.to_string()).collect();
    if !docs.is_empty() {
        assert_eq!(joined, text, "the documents' texts make the text");
    }
    for doc in &docs {
        let alone = Document::parse(&doc.to_string()).unwrap();
        assert_eq!(&alone, doc, "{text:?}");
    }
    docs
}

fn values(text: &str) -> Vec<String> {
    many(text).iter().map(|d| d.root().to_string()).collect()
}

#[test]
fn values_one_after_another() {
    assert_eq!(values("1 2 3"), ["1", "2", "3"]);
    assert_eq!(
        values("{\"a\": 1}\n[2, 3]\n\"four\"\n"),
        [r#"{"a":1}"#, "[2,3]", r#""four""#]
    );
    assert_eq!(
        values("[1][2]{}{}\"a\"\"b\""),
        ["[1]", "[2]", "{}", "{}", r#""a""#, r#""b""#]
    );
    assert_eq!(values("1[2]"), ["1", "[2]"]);
    assert_eq!(values("true\"x\"null{}"), ["true", r#""x""#, "null", "{}"]);
    assert_eq!(values("1 -2\t3.5e1\r\n-0"), ["1", "-2", "3.5e1", "-0"]);
    // Pretty values over several lines.
    assert_eq!(
        values("{\n  \"a\": [\n    1\n  ]\n}\n{\n  \"b\": null\n}\n"),
        [r#"{"a":[1]}"#, r#"{"b":null}"#]
    );
}

#[test]
fn nothing_is_no_values() {
    assert!(many("").is_empty());
    assert!(many(" \n\t\r\n").is_empty());
    let jsonc = ParseOptions::jsonc();
    assert!(
        Document::parse_many_with("// nothing\n/* here */", &jsonc)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn numbers_and_literals_need_a_gap() {
    for text in ["1-2", "true1", "nulltrue", "1 2x", "falsenull", "0 1.5.5"] {
        let err = Document::parse_many(text).unwrap_err();
        assert_eq!(err.kind(), ErrorKind::Syntax, "{text}");
    }
    let err = Document::parse_many("1 2x").unwrap_err();
    assert_eq!((err.line(), err.column()), (Some(1), Some(4)));
    assert!(
        err.to_string()
            .contains("expected a space between two values"),
        "{err}"
    );
    // A literal run into a word is an unquoted string, as in a document.
    let err = Document::parse_many("1 true1").unwrap_err();
    assert_eq!((err.line(), err.column()), (Some(1), Some(3)));
    assert!(err.to_string().contains("a string is quoted"), "{err}");
}

#[test]
fn errors_are_where_they_are_in_the_whole_text() {
    // On the first line, after another value.
    let err = Document::parse_many("1 [x]").unwrap_err();
    assert_eq!((err.line(), err.column()), (Some(1), Some(4)));
    // On a later line, and after other characters on it.
    let err = Document::parse_many("[1]\n\"é\" {\"a\" 1}").unwrap_err();
    assert_eq!((err.line(), err.column()), (Some(2), Some(10)));
    // A value's own errors, after the parse, are placed the same way.
    let docs = many("{\"a\": 1}\n  {\"b\": \"x\"}");
    let err = docs[1].get_as::<u8>("b").unwrap_err();
    assert_eq!((err.line(), err.column()), (Some(2), Some(9)));
    // Too deep, in the second value.
    let deep = format!("1 {}1{}", "[".repeat(600), "]".repeat(600));
    let err = Document::parse_many(&deep).unwrap_err();
    assert_eq!(err.kind(), ErrorKind::Depth);
}

#[test]
fn jsonc_comments_between_values() {
    let jsonc = ParseOptions::jsonc();
    let docs = Document::parse_many_with("1 // one\n/* two: */ 2/*x*/3 [4,]", &jsonc).unwrap();
    let values: Vec<String> = docs.iter().map(|d| d.root().to_string()).collect();
    assert_eq!(values, ["1", "2", "3", "[4]"]);
    assert_eq!(docs[1].to_string(), " // one\n/* two: */ 2");
    let err = Document::parse_many_with("1 /* open", &jsonc).unwrap_err();
    assert!(err.to_string().contains("comment"), "{err}");
    // Plain JSON points a comment out, as `Document::parse` does.
    assert!(Document::parse_many("1 // no").is_err());
}

#[test]
fn byte_order_mark_and_utf8() {
    let docs = Document::parse_many("\u{feff}1 \"日本\" 3").unwrap();
    assert_eq!(docs.len(), 3);
    assert_eq!(docs[1].root().as_str(), Some("日本"));
}

#[test]
fn many_small_values() {
    let text: String = (0..20_000).map(|i| format!("{{\"n\": {i}}}\n")).collect();
    let docs = many(&text);
    assert_eq!(docs.len(), 20_000);
    assert_eq!(docs[19_999].get_as::<u32>("n").unwrap(), 19_999);
}
