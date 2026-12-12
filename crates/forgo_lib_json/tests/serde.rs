//! serde: deserializing straight from the text and from documents,
//! serializing to text and to items; errors with paths and positions; and
//! agreement with the parser on every JSONTestSuite case.

use forgo_lib_json::{
    Document, ErrorKind, Item, Lines, NumberBuf, ParseOptions, from_document, from_slice, from_str,
    from_str_with, from_value, to_item, to_string, to_string_pretty,
};
use serde::de::IgnoredAny;
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap};

#[derive(Debug, PartialEq, Deserialize, Serialize)]
struct Config {
    name: String,
    port: u16,
    #[serde(default)]
    debug: bool,
    tags: Vec<String>,
    limits: Option<Limits>,
    mode: Mode,
}

#[derive(Debug, PartialEq, Deserialize, Serialize)]
struct Limits {
    rate: f64,
    burst: u32,
}

#[derive(Debug, PartialEq, Deserialize, Serialize)]
enum Mode {
    Off,
    Fixed(u32),
    Range(u32, u32),
    Custom { min: u32, max: u32 },
}

const CONFIG: &str = r#"{
  "name": "api",
  "port": 8080,
  "tags": ["web", "eu"],
  "limits": {"rate": 2.5, "burst": 10},
  "mode": {"Custom": {"min": 1, "max": 9}}
}"#;

fn config() -> Config {
    Config {
        name: "api".into(),
        port: 8080,
        debug: false,
        tags: vec!["web".into(), "eu".into()],
        limits: Some(Limits {
            rate: 2.5,
            burst: 10,
        }),
        mode: Mode::Custom { min: 1, max: 9 },
    }
}

#[test]
fn derived_types_round_trip() {
    let c: Config = from_str(CONFIG).unwrap();
    assert_eq!(c, config());
    let doc = Document::parse(CONFIG).unwrap();
    assert_eq!(from_document::<Config>(&doc).unwrap(), c);
    let compact = to_string(&c).unwrap();
    assert_eq!(
        compact,
        r#"{"name":"api","port":8080,"debug":false,"tags":["web","eu"],"limits":{"rate":2.5,"burst":10},"mode":{"Custom":{"min":1,"max":9}}}"#
    );
    assert_eq!(from_str::<Config>(&compact).unwrap(), c);
    let pretty = to_string_pretty(&c).unwrap();
    assert_eq!(
        pretty,
        format!("{:#}", Document::parse(&compact).unwrap().root())
    );
    assert_eq!(from_str::<Config>(&pretty).unwrap(), c);
    // The item is the same JSON.
    let item = to_item(&c).unwrap();
    assert_eq!(item.to_string(), compact);
}

#[test]
fn enums_in_every_form() {
    for (mode, text) in [
        (Mode::Off, r#""Off""#),
        (Mode::Fixed(3), r#"{"Fixed":3}"#),
        (Mode::Range(1, 2), r#"{"Range":[1,2]}"#),
        (
            Mode::Custom { min: 0, max: 1 },
            r#"{"Custom":{"min":0,"max":1}}"#,
        ),
    ] {
        assert_eq!(to_string(&mode).unwrap(), text);
        assert_eq!(from_str::<Mode>(text).unwrap(), mode);
        assert_eq!(
            from_document::<Mode>(&Document::parse(text).unwrap()).unwrap(),
            mode
        );
        assert_eq!(to_item(&mode).unwrap().to_string(), text);
    }
    assert_eq!(
        to_string_pretty(&Mode::Range(1, 2)).unwrap(),
        "{\n  \"Range\": [\n    1,\n    2\n  ]\n}"
    );
    #[derive(Debug, PartialEq, Deserialize, Serialize)]
    #[serde(tag = "type", rename_all = "lowercase")]
    enum Shape {
        Circle { r: f64 },
        Square { side: f64 },
    }
    let shapes: Vec<Shape> =
        from_str(r#"[{"type": "circle", "r": 1.5}, {"side": 2, "type": "square"}]"#).unwrap();
    assert_eq!(
        shapes,
        [Shape::Circle { r: 1.5 }, Shape::Square { side: 2.0 }]
    );
    assert_eq!(
        to_string(&shapes[0]).unwrap(),
        r#"{"type":"circle","r":1.5}"#
    );
    let err = from_str::<Mode>(r#"{"Fixed": 1, "Off": null}"#).unwrap_err();
    assert_eq!(err.kind(), ErrorKind::Type);
}

#[test]
fn strings_borrow_when_they_can() {
    #[derive(Debug, Deserialize)]
    struct Borrowed<'a> {
        plain: &'a str,
        #[serde(borrow)]
        any: Cow<'a, str>,
    }
    let text = r#"{"plain": "no escapes", "any": "tab\there"}"#;
    let b: Borrowed = from_str(text).unwrap();
    assert_eq!(b.plain, "no escapes");
    assert!(text.as_bytes().as_ptr_range().contains(&b.plain.as_ptr()));
    assert_eq!(b.any, "tab\there");
    // A `&str` can't hold a string with escapes from the text; from a
    // document it can.
    let err = from_str::<Borrowed>(r#"{"plain": "a\nb", "any": ""}"#).unwrap_err();
    assert_eq!(err.kind(), ErrorKind::Type);
    assert_eq!(err.path().map(|p| p.to_string()).as_deref(), Some("plain"));
    let doc = Document::parse(r#"{"plain": "a\nb", "any": ""}"#).unwrap();
    assert_eq!(from_document::<Borrowed>(&doc).unwrap().plain, "a\nb");
}

#[test]
fn errors_say_where_and_at_what_path() {
    let cases: &[(&str, ErrorKind, &str)] = &[
        (
            r#"{"name": "a", "port": "80", "tags": [], "mode": "Off"}"#,
            ErrorKind::Type,
            "`port`: invalid type: string \"80\", expected u16 at line 1, column 23",
        ),
        (
            r#"{"name": "a", "port": 70000, "tags": [], "mode": "Off"}"#,
            ErrorKind::Type,
            "`port`: invalid value: integer `70000`, expected u16 at line 1, column 23",
        ),
        (
            r#"{"name": "a", "port": 1, "tags": ["x", 2], "mode": "Off"}"#,
            ErrorKind::Type,
            "`tags[1]`: invalid type: integer `2`, expected a string at line 1, column 40",
        ),
        (
            r#"{"name": "a", "port": 1, "tags": [], "mode": "Off", "limits": {"rate": 1}}"#,
            ErrorKind::NotFound,
            "`limits`: missing field `burst` at line 1, column 63",
        ),
        (
            r#"{"name": "a", "port": 1, "tags": []}"#,
            ErrorKind::NotFound,
            "missing field `mode` at line 1, column 1",
        ),
        (
            r#"{"name": "a", "port": 1, "tags": [], "mode": "Sideways"}"#,
            ErrorKind::Type,
            "`mode`: unknown variant `Sideways`, expected one of `Off`, `Fixed`, `Range`, `Custom` at line 1, column 46",
        ),
    ];
    for &(text, kind, message) in cases {
        let err = from_str::<Config>(text).unwrap_err();
        assert_eq!(err.to_string(), message, "{text}");
        assert_eq!(err.kind(), kind, "{text}");
        // From a document: the same path, and a position.
        let doc = Document::parse(text).unwrap();
        let err = from_document::<Config>(&doc).unwrap_err();
        assert_eq!(err.kind(), kind, "{text}");
        assert!(err.line().is_some(), "{text}: {err}");
    }
    #[derive(Debug, Deserialize)]
    #[serde(deny_unknown_fields)]
    #[allow(dead_code)]
    struct Strict {
        a: u8,
    }
    let err = from_str::<Vec<Strict>>("[{\"a\": 1}, {\"a\": 2, \"b\": 3}]").unwrap_err();
    assert_eq!(
        err.to_string(),
        "`[1].b`: unknown field `b`, expected `a` at line 1, column 21"
    );
}

#[test]
fn invalid_text_gets_the_parsers_error() {
    for text in [
        "{\"a\": 1,}",
        "[1, 2",
        "{\"a\": tru}",
        "[\"a\\x\"]",
        "{} {}",
        "",
        "[01]",
        "{\"a\" 1}",
        "\"\\uD800\"",
        "[1] // comment",
    ] {
        let expected = Document::parse(text).unwrap_err();
        assert_eq!(from_str::<Item>(text).unwrap_err(), expected, "{text}");
        assert_eq!(
            from_str::<IgnoredAny>(text).unwrap_err(),
            expected,
            "{text}"
        );
        assert_eq!(
            from_str::<Vec<IgnoredAny>>(text).unwrap_err().kind(),
            expected.kind(),
            "{text}"
        );
    }
    // A type that takes fewer items than there are.
    let err = from_str::<(u8,)>("[1, 2]").unwrap_err();
    assert_eq!(err.kind(), ErrorKind::Type);
}

#[test]
fn numbers_keep_their_text_in_items() {
    let text = "[1.50, 18446744073709551616, -0, 1e400, 123456789012345678901234567890]";
    let item: Item = from_str(text).unwrap();
    assert_eq!(item.to_string(), text.replace(", ", ","));
    let from_doc: Item = from_document(&Document::parse(text).unwrap()).unwrap();
    assert_eq!(from_doc.to_string(), item.to_string());
    let n: NumberBuf = from_str("2.50").unwrap();
    assert_eq!(n.as_str(), "2.50");
    assert!(from_str::<NumberBuf>("\"2\"").is_err());
    // Plain numbers: u64 and i64 where they fit, else f64.
    assert_eq!(from_str::<u64>("18446744073709551615").unwrap(), u64::MAX);
    assert_eq!(from_str::<i64>("-9223372036854775808").unwrap(), i64::MIN);
    assert_eq!(
        from_str::<f64>("18446744073709551616").unwrap(),
        18446744073709551616.0
    );
    assert_eq!(from_str::<f64>("1").unwrap(), 1.0);
    assert_eq!(from_str::<f32>("0.1").unwrap(), 0.1f32);
    assert!(from_str::<u8>("1.0").is_err());
    // Serialized: as the Rust number that holds it.
    assert_eq!(
        to_string(&from_str::<Item>("[1, -2, 1.5]").unwrap()).unwrap(),
        "[1,-2,1.5]"
    );
    assert_eq!(to_string(&u128::MAX).unwrap(), u128::MAX.to_string());
    assert_eq!(to_string(&f64::NAN).unwrap(), "null");
    assert_eq!(to_string(&[0.1f32, 1e21f32]).unwrap(), "[0.1,1e21]");
}

#[test]
fn maps_options_and_other_shapes() {
    let m: HashMap<u32, String> = from_str(r#"{"1": "a", "20": "b"}"#).unwrap();
    assert_eq!(m[&20], "b");
    let b: BTreeMap<bool, u8> = from_str(r#"{"true": 1, "false": 0}"#).unwrap();
    assert_eq!(b[&true], 1);
    assert!(from_str::<HashMap<u32, u8>>(r#"{"x": 1}"#).is_err());
    let keys: BTreeMap<u8, &str> = [(1, "a"), (2, "b")].into();
    assert_eq!(to_string(&keys).unwrap(), r#"{"1":"a","2":"b"}"#);
    assert_eq!(to_item(&keys).unwrap().to_string(), r#"{"1":"a","2":"b"}"#);
    let float_keys: BTreeMap<String, u8> = BTreeMap::new();
    assert_eq!(to_string(&float_keys).unwrap(), "{}");
    assert!(to_string(&HashMap::from([(vec![1], 1)])).is_err());
    let opts: Vec<Option<u8>> = from_str("[1, null]").unwrap();
    assert_eq!(opts, [Some(1), None]);
    assert_eq!(to_string(&opts).unwrap(), "[1,null]");
    assert_eq!(from_str::<()>("null").unwrap(), ());
    assert_eq!(from_str::<char>("\"é\"").unwrap(), 'é');
    assert_eq!(to_string(&'"').unwrap(), r#""\"""#);
    assert_eq!(
        from_str::<(u8, String)>("[1, \"x\"]").unwrap(),
        (1, "x".into())
    );
    assert_eq!(to_string(b"ab".as_slice()).unwrap(), "[97,98]");
    assert_eq!(to_string_pretty(&Vec::<u8>::new()).unwrap(), "[]");
    assert_eq!(to_string_pretty(&BTreeMap::<u8, u8>::new()).unwrap(), "{}");
    #[derive(Serialize, Deserialize, Debug, PartialEq)]
    struct Unit;
    #[derive(Serialize, Deserialize, Debug, PartialEq)]
    struct Wrap(u8);
    assert_eq!(to_string(&Unit).unwrap(), "null");
    assert_eq!(from_str::<Wrap>("7").unwrap(), Wrap(7));
    // A byte order mark, and whitespace around the value.
    assert_eq!(from_slice::<u8>(b"\xef\xbb\xbf \n 7 \t").unwrap(), 7);
}

#[test]
fn documents_values_and_lines_serialize() {
    let doc = Document::parse(r#"{"a": [1, 2.50, "x", null, true], "b": {}}"#).unwrap();
    assert_eq!(
        to_string(&doc).unwrap(),
        r#"{"a":[1,2.5,"x",null,true],"b":{}}"#
    );
    assert_eq!(
        to_string(&doc.get("a").unwrap()).unwrap(),
        r#"[1,2.5,"x",null,true]"#
    );
    let lines = Lines::parse("{\"n\": 1}\n{\"n\": 2}\n").unwrap();
    #[derive(Deserialize)]
    struct N {
        n: u8,
    }
    let ns: Vec<u8> = lines
        .iter()
        .map(|v| from_value::<N>(v).unwrap().n)
        .collect();
    assert_eq!(ns, [1, 2]);
    // JSONC, through a document.
    let c: Config = from_str_with(
        &CONFIG.replace("\"port\": 8080,", "\"port\": 8080, // the port\n"),
        &ParseOptions::jsonc(),
    )
    .unwrap();
    assert_eq!(c, config());
}

#[test]
fn nesting_is_limited_to_what_the_stack_holds() {
    let deep = |n: usize| format!("{}{}", "[".repeat(n), "]".repeat(n));
    // serde reads recurse, so they stop at 128 levels, as serde_json's
    // do: on a thread's ordinary stack, even in a debug build, deeper
    // input is an error, never an overflow.
    std::thread::spawn(move || {
        assert!(from_str::<Item>(&deep(128)).is_ok());
        assert!(from_str::<IgnoredAny>(&deep(128)).is_ok());
        let err = from_str::<Item>(&deep(129)).unwrap_err();
        assert_eq!(err.kind(), ErrorKind::Depth);
        assert_eq!(err.column(), Some(129));
        assert!(
            err.message().starts_with("nested deeper than 128 levels"),
            "{err}"
        );
        assert_eq!(
            from_str::<IgnoredAny>(&deep(100_000)).unwrap_err().kind(),
            ErrorKind::Depth
        );
        // A document parses deeper (without recursion); reading it with
        // serde stops at the same depth.
        let doc = Document::parse(&deep(512)).unwrap();
        assert_eq!(
            from_document::<Item>(&doc).unwrap_err().kind(),
            ErrorKind::Depth
        );
        let doc = Document::parse(&deep(128)).unwrap();
        assert!(from_document::<Item>(&doc).is_ok());
        let options = ParseOptions::default().with_max_depth(10);
        assert_eq!(
            from_str_with::<Item>(&deep(11), &options)
                .unwrap_err()
                .kind(),
            ErrorKind::Depth
        );
    })
    .join()
    .unwrap();
}

/// Every JSONTestSuite case, read three ways: the parser, and from_slice
/// building an `Item` and skipping (`IgnoredAny`). They accept and reject
/// the same documents, with the same errors, and the item is exactly the
/// document's value.
#[test]
fn agrees_with_the_parser_on_every_case() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/json-test-suite-data/test_parsing");
    let Ok(entries) = std::fs::read_dir(&dir) else {
        assert!(
            std::env::var("JSON_TEST_SUITE_REQUIRED").as_deref() != Ok("1"),
            "JSONTestSuite is missing; run scripts/fetch-json-test-suite.sh"
        );
        return;
    };
    let mut inputs: Vec<Vec<u8>> = Vec::new();
    for e in entries {
        let bytes = std::fs::read(e.unwrap().path()).unwrap();
        // Mutations of the smaller cases, too.
        if bytes.len() <= 64 {
            for i in 0..bytes.len() {
                inputs.push(bytes[..i].to_vec());
                for edit in [&b"\""[..], b"\\", b",", b"]", b"}", b"0", b"-", b"e", b" "] {
                    let mut changed = bytes.clone();
                    changed.splice(i..i + 1, edit.iter().copied());
                    inputs.push(changed);
                }
            }
        }
        inputs.push(bytes);
    }
    let mut checked = 0;
    for bytes in &inputs {
        let parsed = Document::from_slice(bytes);
        let item = from_slice::<Item>(bytes);
        let skipped = from_slice::<IgnoredAny>(bytes);
        match &parsed {
            // Deeper than serde reads go: a depth error, both ways.
            Ok(doc) if depth(doc.root()) > 128 => {
                assert_eq!(
                    item.as_ref().map_err(|e| e.kind()).err(),
                    Some(ErrorKind::Depth)
                );
                assert_eq!(
                    skipped.as_ref().map_err(|e| e.kind()).err(),
                    Some(ErrorKind::Depth)
                );
            }
            Ok(doc) => {
                let item =
                    item.unwrap_or_else(|e| panic!("{:?}: {e}", String::from_utf8_lossy(bytes)));
                assert_eq!(
                    item.to_string(),
                    doc.root().to_string(),
                    "{:?}",
                    String::from_utf8_lossy(bytes)
                );
                assert!(skipped.is_ok(), "{:?}", String::from_utf8_lossy(bytes));
            }
            Err(e) => {
                assert_eq!(
                    item.as_ref().err(),
                    Some(e),
                    "{:?}",
                    String::from_utf8_lossy(bytes)
                );
                assert_eq!(
                    skipped.as_ref().err(),
                    Some(e),
                    "{:?}",
                    String::from_utf8_lossy(bytes)
                );
            }
        }
        checked += 1;
    }
    println!("serde: {checked} inputs agree with the parser");
    assert!(checked > 10_000, "{checked}");
}

/// How many arrays and objects deep `v` goes.
fn depth(v: forgo_lib_json::Value<'_>) -> usize {
    match v {
        forgo_lib_json::Value::Array(a) => 1 + a.iter().map(depth).max().unwrap_or(0),
        forgo_lib_json::Value::Object(o) => 1 + o.values().map(depth).max().unwrap_or(0),
        _ => 0,
    }
}
