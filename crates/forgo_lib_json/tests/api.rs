//! The API, and behaviour JSONTestSuite doesn't pin down: error kinds,
//! messages and positions, strings and numbers, large objects (hash
//! index), repeated keys, depth, encodings, output and threads.

use forgo_lib_json::{Document, ErrorKind, ParseOptions, Value};

fn parse(s: &str) -> Document {
    Document::parse(s).unwrap_or_else(|e| panic!("{s:?}: {e}"))
}

#[test]
fn errors_say_what_and_where() {
    let cases: &[(&str, ErrorKind, usize, usize, &str)] = &[
        (
            "",
            ErrorKind::Syntax,
            1,
            1,
            "expected a value, found the end of the text",
        ),
        (
            "{\n  \"a\": 1\n  \"b\": 2\n}",
            ErrorKind::Syntax,
            3,
            3,
            "expected `,` or `}`, found `\"`",
        ),
        (
            "[1, 2,]",
            ErrorKind::Syntax,
            1,
            7,
            "expected a value, found `]` (a trailing comma isn't allowed)",
        ),
        (
            "{a: 1}",
            ErrorKind::Syntax,
            1,
            2,
            "expected a key (a string), found `a` (keys are quoted: `\"a\"`)",
        ),
        (
            "['a']",
            ErrorKind::Syntax,
            1,
            2,
            "expected a value, found `'` (JSON strings are in double quotes)",
        ),
        (
            "[True]",
            ErrorKind::Syntax,
            1,
            2,
            "expected a value, found `True` (JSON writes it `true`)",
        ),
        (
            "[nul]",
            ErrorKind::Syntax,
            1,
            2,
            "expected a value, found `nul` (did you mean `null`?)",
        ),
        (
            "[None]",
            ErrorKind::Syntax,
            1,
            2,
            "expected a value, found `None` (JSON's is `null`)",
        ),
        (
            "[NaN]",
            ErrorKind::Syntax,
            1,
            2,
            "expected a value, found `NaN` (JSON numbers are finite)",
        ),
        (
            "[v1]",
            ErrorKind::Syntax,
            1,
            2,
            "expected a value, found `v1` (a string is quoted: `\"v1\"`)",
        ),
        (
            "[1 2]",
            ErrorKind::Syntax,
            1,
            4,
            "expected `,` or `]`, found `2`",
        ),
        (
            "{\"a\" 1}",
            ErrorKind::Syntax,
            1,
            6,
            "expected `:` after the key, found `1`",
        ),
        (
            "[\n  1,\n  2\n",
            ErrorKind::Syntax,
            4,
            1,
            "expected `,` or `]`, found the end of the text (the array at line 1, column 1 isn't closed)",
        ),
        (
            "{} {}",
            ErrorKind::Syntax,
            1,
            4,
            "expected the end of the text, found `{`",
        ),
        (
            "[1, // one\n2]",
            ErrorKind::Syntax,
            1,
            5,
            "expected a value, found `/` (JSON has no comments: for JSONC, use `Document::parse_jsonc`)",
        ),
        (
            "{/* c */}",
            ErrorKind::Syntax,
            1,
            2,
            "expected a key (a string), found `/` (JSON has no comments: for JSONC, use `Document::parse_jsonc`)",
        ),
        (
            "[1 /* c */]",
            ErrorKind::Syntax,
            1,
            4,
            "expected `,` or `]`, found `/` (JSON has no comments: for JSONC, use `Document::parse_jsonc`)",
        ),
        (
            "[1/2]",
            ErrorKind::Syntax,
            1,
            3,
            "expected `,` or `]`, found `/`",
        ),
        (
            "[01]",
            ErrorKind::Number,
            1,
            2,
            "a number can't start with a zero followed by digits",
        ),
        (
            "[1.]",
            ErrorKind::Number,
            1,
            4,
            "expected a digit after the decimal point, found `]`",
        ),
        (
            "[1e]",
            ErrorKind::Number,
            1,
            4,
            "expected a digit in the exponent, found `]`",
        ),
        (
            "[-]",
            ErrorKind::Number,
            1,
            3,
            "expected a digit after `-`, found `]`",
        ),
        (
            "[+1]",
            ErrorKind::Syntax,
            1,
            2,
            "expected a value, found `+` (a number starts with a digit or `-`)",
        ),
        (
            "[\"a\nb\"]",
            ErrorKind::String,
            1,
            4,
            "a line break in a string must be escaped (as `\\n`); is the string missing its closing quote?",
        ),
        (
            "[\"a\tb\"]",
            ErrorKind::String,
            1,
            4,
            "a tab in a string must be escaped (as `\\t`)",
        ),
        (
            "[\"\\x41\"]",
            ErrorKind::String,
            1,
            3,
            "invalid escape `\\x` (JSON's are `\\\"`, `\\\\`, `\\/`, `\\b`, `\\f`, `\\n`, `\\r`, `\\t` and `\\uXXXX`)",
        ),
        (
            "[\"\\u12\"]",
            ErrorKind::String,
            1,
            3,
            "`\\u` needs four hex digits",
        ),
        (
            "[\"\\uD800\"]",
            ErrorKind::String,
            1,
            3,
            "lone surrogate `\\uD800`: a high surrogate must be followed by a low one (`\\uDC00` to `\\uDFFF`)",
        ),
        (
            "[\"\\uDC00\"]",
            ErrorKind::String,
            1,
            3,
            "lone surrogate `\\uDC00`: a low surrogate must follow a high one (`\\uD800` to `\\uDBFF`)",
        ),
        ("[\"abc", ErrorKind::String, 1, 2, "unterminated string"),
        ("[\"a\\\"]", ErrorKind::String, 1, 2, "unterminated string"),
        (
            "é",
            ErrorKind::Syntax,
            1,
            1,
            "expected a value, found `é` (a string is quoted: `\"é\"`)",
        ),
        (
            "[\"é\", x]",
            ErrorKind::Syntax,
            1,
            7,
            "expected a value, found `x` (a string is quoted: `\"x\"`)",
        ),
    ];
    for &(text, kind, line, column, message) in cases {
        let err = Document::parse(text).expect_err(text);
        assert_eq!(err.message(), message, "{text:?}");
        assert_eq!(err.kind(), kind, "{text:?}");
        assert_eq!(
            (err.line(), err.column()),
            (Some(line), Some(column)),
            "{text:?}"
        );
        assert!(err.path().is_none() && err.file().is_none());
    }
}

#[test]
fn strings_decode_escapes_and_borrow_when_they_have_none() {
    let doc =
        parse(r#"["plain", "tab\there", "\u00e9\u20ac\ud83d\ude00", "\"\\\/\b\f\n\r\t", "é€😀"]"#);
    let a = doc.root().as_array().unwrap();
    let s = |i| a.get(i).unwrap().as_str().unwrap();
    assert_eq!(s(0), "plain");
    assert_eq!(s(1), "tab\there");
    assert_eq!(s(2), "é€😀");
    assert_eq!(s(3), "\"\\/\u{8}\u{c}\n\r\t");
    assert_eq!(s(4), "é€😀");
    // Without escapes, the string is the document's text.
    let src = doc.source().as_bytes().as_ptr_range();
    assert!(src.contains(&s(0).as_ptr()));
    assert!(!src.contains(&s(1).as_ptr()));
    // DEL and every character from U+0020 up need no escape.
    assert_eq!(
        parse("\"\u{7f}\u{80}\"").root().as_str(),
        Some("\u{7f}\u{80}")
    );
    // Long strings, with the escape after the first eight bytes.
    let long = format!("\"{}\\n{}\"", "x".repeat(37), "y".repeat(41));
    assert_eq!(
        parse(&long).root().as_str().map(str::len),
        Some(37 + 1 + 41)
    );
}

#[test]
fn numbers_are_kept_as_written() {
    let doc = parse(
        "[0, -0, 1.5, -1.5e-3, 1E+2, 18446744073709551615, -9223372036854775808, \
         170141183460469231731687303715884105727, 1e400, 0.1]",
    );
    let n: Vec<_> = doc
        .root()
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_number().unwrap())
        .collect();
    assert_eq!(n[0].as_i64(), Some(0));
    assert_eq!(n[1].as_str(), "-0");
    assert_eq!(n[1].as_i64(), Some(0));
    assert_eq!(n[2].as_f64(), 1.5);
    assert_eq!(n[2].as_i64(), None);
    assert!(!n[2].is_integer());
    assert_eq!(n[3].as_f64(), -0.0015);
    assert_eq!(n[4].as_f64(), 100.0);
    assert_eq!(n[4].as_i64(), None, "1E+2 is written as a float");
    assert_eq!(n[5].as_u64(), Some(u64::MAX));
    assert_eq!(n[5].as_i64(), None);
    assert_eq!(n[6].as_i64(), Some(i64::MIN));
    assert_eq!(n[7].as_i128(), Some(i128::MAX));
    assert_eq!(n[7].as_u128(), Some(i128::MAX as u128));
    assert!(n[8].as_f64().is_infinite());
    assert_eq!(n[9].as_f64(), 0.1);
    // Equal values, however written.
    assert!(n[0] == n[1]);
    assert_eq!(parse("[1, 1.0, 1e0, 10e-1]"), parse("[1, 1, 1, 1]"));
    assert_ne!(parse("[1]"), parse("[1.5]"));
    assert_eq!(doc.root().to_string().matches("e400").count(), 1);
}

#[test]
fn repeated_keys_keep_every_member_and_read_the_last() {
    let small = parse(r#"{"a": 1, "b": 2, "a": 3}"#);
    let o = small.root().as_object().unwrap();
    assert_eq!(o.len(), 3);
    assert_eq!(o.get("a").and_then(|v| v.as_i64()), Some(3));
    assert_eq!(small.root().to_string(), r#"{"a":1,"b":2,"a":3}"#);
    // Large objects use a hash index: the same answers.
    let mut text = String::from("{");
    for i in 0..100 {
        text.push_str(&format!("\"k{i}\": {i}, "));
    }
    text.push_str("\"k7\": \"again\"}");
    let large = parse(&text);
    let o = large.root().as_object().unwrap();
    assert_eq!(o.len(), 101);
    for i in 0..100 {
        let v = o.get(&format!("k{i}")).unwrap();
        if i == 7 {
            assert_eq!(v.as_str(), Some("again"));
        } else {
            assert_eq!(v.as_i64(), Some(i));
        }
    }
    assert!(o.get("k100").is_none() && !o.contains_key(""));
    // A clone builds its own index.
    let copy = large.clone();
    assert_eq!(copy.get_as::<&str>("k7").unwrap(), "again");
    assert_eq!(copy, large);
}

#[test]
fn objects_compare_in_any_order() {
    assert_eq!(
        parse(r#"{"a": 1, "b": [true, null]}"#),
        parse("{\"b\":[true,null],\n\"a\":1}")
    );
    assert_ne!(parse(r#"{"a": 1}"#), parse(r#"{"a": 1, "b": 2}"#));
    assert_ne!(parse(r#"{"a": 1, "b": 2}"#), parse(r#"{"a": 1, "c": 2}"#));
    // A repeated key counts by its last value.
    assert_eq!(parse(r#"{"a": 1, "a": 2}"#), parse(r#"{"a": 2}"#));
    assert_ne!(parse("[1, 2]"), parse("[2, 1]"));
    assert_ne!(parse("\"1\""), parse("1"));
}

#[test]
fn compact_output_parses_back_the_same() {
    let text = "{\n  \"s\": \"q\\\"b\\\\n\\n\\u0001\u{7f}é\",\n  \"n\": [1, -2.5e3, {}, [], [[]]],\n  \"o\": {\"\": null, \"t\": true, \"f\": false}\n}";
    let doc = parse(text);
    let out = doc.root().to_string();
    assert_eq!(
        out,
        "{\"s\":\"q\\\"b\\\\n\\n\\u0001\u{7f}é\",\"n\":[1,-2.5e3,{},[],[[]]],\"o\":{\"\":null,\"t\":true,\"f\":false}}"
    );
    assert_eq!(parse(&out), doc);
    assert_eq!(doc.get("n").unwrap().to_string(), "[1,-2.5e3,{},[],[[]]]");
    assert_eq!(
        format!("{:?}", doc.get("o").unwrap()),
        r#"{"": null, "t": true, "f": false}"#
    );
    assert_eq!(format!("{doc:?}").lines().count(), 1);
    for scalar in ["null", "true", "0", "\"x\"", "[]", "{}"] {
        assert_eq!(parse(scalar).root().to_string(), scalar);
        let spaced = format!(" \t\r\n{scalar}\n ");
        assert_eq!(parse(&spaced).root().to_string(), scalar);
        // The document itself writes its text as it is.
        assert_eq!(parse(&spaced).to_string(), spaced);
    }
}

#[test]
fn nesting_is_limited_without_using_stack() {
    let deep = |n: usize| format!("{}{}", "[".repeat(n), "]".repeat(n));
    assert!(Document::parse(&deep(512)).is_ok());
    let err = Document::parse(&deep(513)).unwrap_err();
    assert_eq!(err.kind(), ErrorKind::Depth);
    assert_eq!(
        err.message(),
        "arrays and objects nested deeper than 512 levels"
    );
    assert_eq!(err.column(), Some(513));
    let objects = format!("{}1{}", "{\"a\":".repeat(600), "}".repeat(600));
    assert_eq!(
        Document::parse(&objects).unwrap_err().kind(),
        ErrorKind::Depth
    );
    // A million levels parse, write and compare without recursion.
    let options = ParseOptions::default().with_max_depth(usize::MAX);
    let doc = Document::parse_with(&deep(1_000_000), &options).unwrap();
    assert_eq!(doc.root().to_string().len(), 2_000_000);
    let shallow = ParseOptions::default().with_max_depth(0);
    assert!(Document::parse_with("1", &shallow).is_ok());
    assert_eq!(
        Document::parse_with("[]", &shallow).unwrap_err().kind(),
        ErrorKind::Depth
    );
}

#[test]
fn bytes_must_be_utf8_with_an_optional_byte_order_mark() {
    let doc = Document::from_slice(b"\xef\xbb\xbf{\"a\": 1}").unwrap();
    assert_eq!(doc.get_as::<u8>("a").unwrap(), 1);
    assert!(Document::parse("\u{feff}[]").is_ok());
    assert!(Document::parse("\u{feff}\u{feff}[]").is_err());
    let err = Document::from_slice(b"[\"a\xff\"]").unwrap_err();
    assert_eq!(err.kind(), ErrorKind::Encoding);
    assert_eq!(err.to_string(), "invalid UTF-8 at line 1, column 4");
    let utf16: Vec<u8> = "[1]".encode_utf16().flat_map(u16::to_le_bytes).collect();
    let err = Document::from_slice(&utf16).unwrap_err();
    assert_eq!(err.kind(), ErrorKind::Encoding);
    assert!(err.message().contains("UTF-16"));
}

#[test]
fn documents_are_read_from_many_threads() {
    let mut text = String::from("{");
    for i in 0..1000 {
        text.push_str(&format!("\"key{i}\": [{i}, \"v{i}\"], "));
    }
    text.push_str("\"end\": null}");
    let doc = parse(&text);
    std::thread::scope(|s| {
        for t in 0..8 {
            let doc = &doc;
            s.spawn(move || {
                for i in (t..1000).step_by(8) {
                    let v: (u32, &str) = (
                        doc.get_as(format!("key{i}[0]")).unwrap(),
                        doc.get_as(format!("key{i}[1]")).unwrap(),
                    );
                    assert_eq!(v, (i as u32, format!("v{i}").as_str()));
                }
            });
        }
    });
}

#[test]
fn values_say_their_type() {
    let doc = parse(r#"[null, true, 1, "s", [], {}]"#);
    let names: Vec<&str> = doc
        .root()
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.type_name())
        .collect();
    assert_eq!(
        names,
        ["null", "boolean", "number", "string", "array", "object"]
    );
    let v = doc.root().as_array().unwrap().get(2).unwrap();
    assert!(matches!(v, Value::Number(_)));
    assert_eq!(v.as_str(), None);
    assert_eq!(v.as_bool(), None);
    assert!(v.as_array().is_none() && v.as_object().is_none() && !v.is_null());
}
