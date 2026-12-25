//! Paths, typed reads, selection, views, files and errors.

use forgo_lib_json::{Array, Document, ErrorKind, Number, Object, Path, Seg, Value};
use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap};

const PACKAGE: &str = r#"{
  "name": "demo",
  "version": "0.1.0",
  "private": true,
  "keywords": ["json", "parser"],
  "scripts": {"build": "tsc", "test": "vitest", "my.task": "echo"},
  "engines": {"node": ">=20"},
  "workspaces": null,
  "contributors": [
    {"name": "A", "email": "a@example.com"},
    {"name": "B"}
  ],
  "size": 12345678901234567890,
  "ratio": 0.5,
  "port": 300
}"#;

fn doc() -> Document {
    Document::parse(PACKAGE).unwrap()
}

// ---------------------------------------------------------------------
// The path syntax (shared with forgo_lib_toml and forgo_lib_yaml)
// ---------------------------------------------------------------------

#[test]
fn paths_read_keys_indexes_and_wildcards() {
    let p = Path::parse(r#"a."b.c".'d e'[0][12].*.f"#).unwrap();
    assert_eq!(
        p.segments(),
        [
            Seg::key("a"),
            Seg::key("b.c"),
            Seg::key("d e"),
            Seg::Index(0),
            Seg::Index(12),
            Seg::Wildcard,
            Seg::key("f"),
        ]
    );
    assert!(p.has_wildcard());
    assert_eq!(Path::parse("").unwrap(), Path::root());
    assert_eq!(
        Path::parse("  a . b  ").unwrap().segments(),
        [Seg::key("a"), Seg::key("b")]
    );
    assert_eq!(
        Path::parse("[0].name").unwrap().segments(),
        [Seg::Index(0), Seg::key("name")]
    );
    assert_eq!(
        Path::parse("list[*]").unwrap().segments(),
        [Seg::key("list"), Seg::Wildcard]
    );
    assert_eq!(
        Path::parse(r#"dependencies."@types/node""#)
            .unwrap()
            .segments(),
        [Seg::key("dependencies"), Seg::key("@types/node")]
    );
}

#[test]
fn quoted_keys_decode_escapes() {
    let p = Path::parse(r#""tab\there"."\u00e9""#).unwrap();
    assert_eq!(p.segments(), [Seg::key("tab\there"), Seg::key("é")]);
    let p = Path::parse(r#"'C:\path'"#).unwrap();
    assert_eq!(p.segments(), [Seg::key(r"C:\path")]);
}

#[test]
fn malformed_paths_say_where() {
    for (text, column) in [
        ("a..b", 3),
        ("a.", 3),
        (".a", 1),
        ("a[x]", 3),
        ("a[0", 4),
        ("\"open", 1),
        ("a b", 3),
        (r#""\q""#, 2),
    ] {
        let err = forgo_lib_json::Error::from(Path::parse(text).unwrap_err());
        assert_eq!(err.kind(), ErrorKind::Path, "{text}");
        assert!(
            err.message().ends_with(&format!("at column {column}")),
            "{text}: {}",
            err.message()
        );
    }
}

#[test]
fn paths_display_as_they_parse() {
    for text in [
        "compilerOptions.strict",
        r#"dependencies."@types/node""#,
        "contributors.*.name",
        "[3]",
        "*",
        r#""""#,
        r#""tab\there""#,
        r#""\u0001""#,
        "a[0][1].*.b",
    ] {
        let p = Path::parse(text).unwrap();
        assert_eq!(p.to_string(), text);
        assert_eq!(Path::parse(&p.to_string()).unwrap(), p);
    }
}

#[test]
fn keys_as_they_are_have_no_syntax() {
    let doc = Document::parse(r#"{"a.b": 1, "a": {"b": 2}}"#).unwrap();
    assert_eq!(doc.get(["a.b"]).and_then(|v| v.as_i64()), Some(1));
    assert_eq!(doc.get("a.b").and_then(|v| v.as_i64()), Some(2));
    assert_eq!(doc.get(r#""a.b""#).and_then(|v| v.as_i64()), Some(1));
    let keys = vec!["a".to_string(), "b".to_string()];
    assert_eq!(doc.get(&keys).and_then(|v| v.as_i64()), Some(2));
    assert_eq!(
        doc.get([Seg::key("a"), Seg::key("b")])
            .and_then(|v| v.as_i64()),
        Some(2)
    );
}

// ---------------------------------------------------------------------
// Reading
// ---------------------------------------------------------------------

#[test]
fn get_follows_objects_and_arrays() {
    let doc = doc();
    assert_eq!(doc.get("name").and_then(|v| v.as_str()), Some("demo"));
    assert_eq!(
        doc.get("contributors[1].name").and_then(|v| v.as_str()),
        Some("B")
    );
    assert_eq!(
        doc.get("keywords[1]").and_then(|v| v.as_str()),
        Some("parser")
    );
    assert!(doc.get("keywords[2]").is_none());
    assert!(doc.get("contributors[1].email").is_none());
    assert!(doc.get("name.first").is_none());
    assert!(doc.get("a..b").is_none());
    assert!(doc.get("workspaces").is_some_and(|v| v.is_null()));
    assert!(doc.contains("engines.node"));
    assert!(!doc.contains("engines.npm"));
    assert_eq!(doc.get("").map(|v| v.type_name()), Some("object"));
    let first = doc.get("contributors[*].name").and_then(|v| v.as_str());
    assert_eq!(first, Some("A"));
}

#[test]
fn get_as_reads_rust_types() {
    let doc = doc();
    let name: &str = doc.get_as("name").unwrap();
    let owned: String = doc.get_as("name").unwrap();
    let cow: Cow<str> = doc.get_as("name").unwrap();
    assert_eq!((name, owned.as_str(), &*cow), ("demo", "demo", "demo"));
    assert!(doc.get_as::<bool>("private").unwrap());
    assert_eq!(doc.get_as::<u16>("port").unwrap(), 300);
    assert_eq!(doc.get_as::<i128>("port").unwrap(), 300);
    assert_eq!(doc.get_as::<u64>("size").unwrap(), 12345678901234567890);
    assert_eq!(doc.get_as::<f64>("ratio").unwrap(), 0.5);
    assert_eq!(doc.get_as::<f32>("ratio").unwrap(), 0.5);
    assert_eq!(doc.get_as::<f64>("port").unwrap(), 300.0);
    assert_eq!(
        doc.get_as::<Vec<&str>>("keywords").unwrap(),
        ["json", "parser"]
    );
    let scripts: BTreeMap<String, String> = doc.get_as("scripts").unwrap();
    assert_eq!(scripts["build"], "tsc");
    let engines: HashMap<String, &str> = doc.get_as("engines").unwrap();
    assert_eq!(engines["node"], ">=20");
    assert_eq!(doc.get_as::<Option<&str>>("license").unwrap(), None);
    assert_eq!(
        doc.get_as::<Option<Vec<String>>>("workspaces").unwrap(),
        None
    );
    assert_eq!(doc.get_as::<Option<&str>>("name").unwrap(), Some("demo"));
    let size: Number = doc.get_as("size").unwrap();
    assert_eq!(size.as_str(), "12345678901234567890");
    assert_eq!(doc.get_as::<Object>("engines").unwrap().len(), 1);
    assert_eq!(doc.get_as::<Array>("contributors").unwrap().len(), 2);
    assert_eq!(
        doc.get_as::<Value>("version").unwrap().as_str(),
        Some("0.1.0")
    );
    let names: Vec<BTreeMap<String, String>> = doc.get_as("contributors").unwrap();
    assert_eq!(names[1]["name"], "B");
}

#[test]
fn get_as_errors_name_the_path_and_where_the_value_is() {
    let doc = doc();
    let cases: &[(&str, &str, ErrorKind)] = &[
        ("license", "`license`: not set", ErrorKind::NotFound),
        (
            "name",
            "`name`: expected an integer, found a string at line 2, column 11",
            ErrorKind::Type,
        ),
        (
            "ratio",
            "`ratio`: expected an integer, found 0.5 at line 14, column 12",
            ErrorKind::Type,
        ),
        (
            "port",
            "`port`: 300 is out of range for u8 (from 0 to 255) at line 15, column 11",
            ErrorKind::Type,
        ),
        (
            "keywords[1]",
            "`keywords[1]`: expected an integer, found a string at line 5, column 24",
            ErrorKind::Type,
        ),
        (
            "name.first",
            "`name`: expected an object (for the key `first`), found a string at line 2, column 11",
            ErrorKind::Type,
        ),
        (
            "keywords.first",
            "`keywords`: expected an object (for the key `first`), found an array at line 5, column 15",
            ErrorKind::Type,
        ),
        (
            "scripts.my.task",
            "`scripts.my.task`: not set (for the key `my.task`, quote it: `scripts.\"my.task\"`)",
            ErrorKind::NotFound,
        ),
        (
            "a..b",
            "`a..b` isn't a path: expected a key at column 3",
            ErrorKind::Path,
        ),
    ];
    for &(path, message, kind) in cases {
        let err = doc.get_as::<u8>(path).unwrap_err();
        assert_eq!(err.to_string(), message, "{path}");
        assert_eq!(err.kind(), kind, "{path}");
    }
    // Inside a collection: the path of the item.
    let err = doc.get_as::<Vec<u8>>("keywords").unwrap_err();
    assert_eq!(
        err.to_string(),
        "`keywords[0]`: expected an integer, found a string at line 5, column 16"
    );
    let err = doc.get_as::<BTreeMap<String, bool>>("engines").unwrap_err();
    assert_eq!(
        err.to_string(),
        "`engines.node`: expected a boolean, found a string at line 7, column 23"
    );
    // A string with escapes keeps no position: the error has the path.
    let doc = Document::parse(r#"{"a": "tab\there"}"#).unwrap();
    let err = doc.get_as::<bool>("a").unwrap_err();
    assert_eq!(err.to_string(), "`a`: expected a boolean, found a string");
}

#[test]
fn reads_below_a_value_are_relative_to_it() {
    let doc = doc();
    let second = doc.get("contributors[1]").unwrap();
    assert_eq!(second.get_as::<&str>("name").unwrap(), "B");
    let err = second.get_as::<&str>("email").unwrap_err();
    assert_eq!(err.to_string(), "`email`: not set");
    let err = second.get_as::<u8>("name").unwrap_err();
    assert_eq!(
        err.to_string(),
        "`name`: expected an integer, found a string at line 11, column 14"
    );
    // A scalar has no document to say where it is.
    let name = doc.get("name").unwrap();
    assert_eq!(name.get_as::<&str>("").unwrap(), "demo");
    assert_eq!(
        name.get_as::<u8>("").unwrap_err().to_string(),
        "the root: expected an integer, found a string"
    );
}

#[test]
fn select_finds_every_match_in_order() {
    let doc = doc();
    let found: Vec<(String, String)> = doc
        .select("contributors[*].name")
        .map(|(p, v)| (p.to_string(), v.to_string()))
        .collect();
    assert_eq!(
        found,
        [
            ("contributors[0].name".into(), "\"A\"".into()),
            ("contributors[1].name".into(), "\"B\"".into())
        ]
    );
    let keys: Vec<String> = doc
        .select("scripts.*")
        .map(|(p, _)| p.last_key().unwrap().to_string())
        .collect();
    assert_eq!(keys, ["build", "test", "my.task"]);
    assert_eq!(doc.select("contributors[*].email").count(), 1);
    assert_eq!(doc.select("name").count(), 1);
    assert_eq!(doc.select("nothing.*").count(), 0);
    assert_eq!(doc.select("a..b").count(), 0);
    assert_eq!(doc.select("*").len(), 11);
    let last = doc.select("keywords[*]").next_back().unwrap();
    assert_eq!(last.0.to_string(), "keywords[1]");
}

#[test]
fn views_iterate_and_compare() {
    let doc = doc();
    let root = doc.root().as_object().unwrap();
    assert_eq!(root.len(), 11);
    assert_eq!(root.keys().next(), Some("name"));
    assert_eq!(root.keys().next_back(), Some("port"));
    assert_eq!(root.values().filter(|v| v.is_null()).count(), 1);
    let mut n = 0;
    for (key, value) in root {
        assert_eq!(root.get(key), Some(value));
        n += 1;
    }
    assert_eq!(n, 11);
    let keywords = doc.get("keywords").unwrap().as_array().unwrap();
    let words: Vec<&str> = keywords.iter().rev().filter_map(|v| v.as_str()).collect();
    assert_eq!(words, ["parser", "json"]);
    assert_eq!(keywords.iter().len(), 2);
    for item in keywords {
        assert_eq!(item.type_name(), "string");
    }
    assert!(!keywords.is_empty());
    assert!(root.contains_key("engines") && !root.contains_key("Engines"));
    assert_eq!(
        doc.get("size").unwrap().as_u64(),
        Some(12345678901234567890)
    );
    assert_eq!(doc.get("size").unwrap().as_i64(), None);
    assert_eq!(doc.get("port").unwrap().as_f64(), Some(300.0));
    assert_eq!(doc.get("private").unwrap().as_bool(), Some(true));
}

// ---------------------------------------------------------------------
// Files
// ---------------------------------------------------------------------

fn scratch(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("forgo_lib_json-paths-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir.join(name)
}

#[test]
fn read_remembers_the_file_for_errors() {
    let path = scratch("package.json");
    std::fs::write(&path, PACKAGE).unwrap();
    let doc = Document::read(&path).unwrap();
    assert_eq!(doc.file(), Some(path.as_path()));
    let err = doc.get_as::<u8>("name").unwrap_err();
    assert_eq!(err.file(), Some(path.as_path()));
    assert_eq!(
        err.to_string(),
        format!(
            "{}:2:11: `name`: expected an integer, found a string",
            path.display()
        )
    );

    std::fs::write(&path, "{\"a\": [1, 2}").unwrap();
    let err = Document::read(&path).unwrap_err();
    assert_eq!(err.kind(), ErrorKind::Syntax);
    assert_eq!(
        err.to_string(),
        format!("{}:1:12: expected `,` or `]`, found `}}`", path.display())
    );

    let missing = scratch("missing.json");
    let err = Document::read(&missing).unwrap_err();
    assert_eq!(err.kind(), ErrorKind::Io);
    assert_eq!(err.file(), Some(missing.as_path()));
    assert!(std::error::Error::source(&err).is_some());
    std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
}

#[test]
fn documents_parse_with_from_str() {
    let doc: Document = PACKAGE.parse().unwrap();
    assert_eq!(doc, Document::parse(PACKAGE).unwrap());
    assert!("{".parse::<Document>().is_err());
}

#[test]
fn errors_are_send_sync_and_clone() {
    fn check<T: Send + Sync + Clone + std::error::Error + 'static>() {}
    check::<forgo_lib_json::Error>();
    let err = doc().get_as::<bool>("name").unwrap_err();
    assert_eq!(err.clone(), err);
}
