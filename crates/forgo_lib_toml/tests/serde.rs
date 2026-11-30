//! serde: TOML into Rust types and back (`--features serde`).

#![cfg(feature = "serde")]

use forgo_lib_toml::{
    Datetime, Document, ErrorKind, Item, from_document, from_str, to_item, to_string,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Deserialize, Serialize, PartialEq)]
struct Manifest {
    package: Package,
    #[serde(default)]
    dependencies: BTreeMap<String, Dependency>,
}

#[derive(Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "kebab-case")]
struct Package {
    name: String,
    version: String,
    edition: Option<String>,
    #[serde(default)]
    authors: Vec<String>,
    rust_version: Option<f64>,
}

#[derive(Debug, Deserialize, Serialize, PartialEq)]
#[serde(untagged)]
enum Dependency {
    Version(String),
    Detailed {
        version: Option<String>,
        #[serde(default)]
        features: Vec<String>,
        #[serde(default)]
        optional: bool,
    },
}

const MANIFEST: &str = "\
[package]
name = \"demo\"
version = \"0.1.0\"
authors = [\"A\"]
rust-version = 1.88

[dependencies]
anyhow = \"1\"
serde = { version = \"1\", features = [\"derive\"], optional = true }
";

#[test]
fn structs_read_and_write() {
    let m: Manifest = from_str(MANIFEST).unwrap();
    assert_eq!(m.package.name, "demo");
    assert_eq!(m.package.edition, None);
    assert_eq!(m.package.rust_version, Some(1.88));
    assert_eq!(m.dependencies["anyhow"], Dependency::Version("1".into()));
    assert_eq!(
        m.dependencies["serde"],
        Dependency::Detailed {
            version: Some("1".into()),
            features: vec!["derive".into()],
            optional: true
        }
    );
    // And back: `None` fields are left out; tables become sections.
    let text = to_string(&m).unwrap();
    assert_eq!(
        text,
        "\
[package]
name = \"demo\"
version = \"0.1.0\"
authors = [\"A\"]
rust-version = 1.88

[dependencies]
anyhow = \"1\"

[dependencies.serde]
version = \"1\"
features = [\"derive\"]
optional = true
"
    );
    let again: Manifest = from_str(&text).unwrap();
    assert_eq!(again, m);
}

#[test]
fn strings_borrow_from_the_document() {
    #[derive(Deserialize)]
    struct Borrowed<'a> {
        name: &'a str,
        tags: Vec<&'a str>,
    }
    let doc = Document::parse("name = \"demo\"\ntags = [\"a\", \"b\"]\n").unwrap();
    let b: Borrowed = from_document(&doc).unwrap();
    assert_eq!((b.name, b.tags.as_slice()), ("demo", ["a", "b"].as_slice()));
    let source = doc.source();
    let range = source.as_ptr() as usize..source.as_ptr() as usize + source.len();
    assert!(
        range.contains(&(b.name.as_ptr() as usize)),
        "the name points into the document"
    );
}

#[test]
fn enums_read_from_strings_and_one_key_tables() {
    #[derive(Debug, Deserialize, Serialize, PartialEq)]
    #[serde(rename_all = "lowercase")]
    enum Level {
        Low,
        High,
    }
    #[derive(Debug, Deserialize, Serialize, PartialEq)]
    #[serde(rename_all = "lowercase")]
    enum Source {
        Path(String),
        Git { url: String, rev: Option<String> },
        Pair(u8, u8),
    }
    #[derive(Debug, Deserialize, Serialize, PartialEq)]
    struct Config {
        level: Level,
        sources: Vec<Source>,
    }
    let c: Config = from_str(
        "level = \"high\"\nsources = [{ path = \"../a\" }, { git = { url = \"u\" } }, { pair = [1, 2] }]\n",
    )
    .unwrap();
    assert_eq!(c.level, Level::High);
    assert_eq!(
        c.sources,
        [
            Source::Path("../a".into()),
            Source::Git {
                url: "u".into(),
                rev: None
            },
            Source::Pair(1, 2)
        ]
    );
    let back: Config = from_str(&to_string(&c).unwrap()).unwrap();
    assert_eq!(back, c);
    assert!(from_str::<Config>("level = \"medium\"\nsources = []\n").is_err());
    let _ = Level::Low;
}

#[test]
fn errors_say_where() {
    let e = from_str::<Manifest>("[package]\nname = \"demo\"\nversion = 1\n").unwrap_err();
    assert_eq!(e.kind(), ErrorKind::Type);
    assert_eq!(e.path().unwrap().to_string(), "package.version");
    assert_eq!(
        e.to_string(),
        "`package.version`: invalid type: integer `1`, expected a string at line 3, column 11"
    );

    let e = from_str::<Manifest>("[package]\nname = \"demo\"\n").unwrap_err();
    assert_eq!(e.kind(), ErrorKind::NotFound);
    assert_eq!(
        e.to_string(),
        "`package`: missing field `version` at line 1, column 2"
    );

    #[derive(Debug, Deserialize)]
    struct Small {
        #[allow(dead_code)]
        n: Vec<u8>,
    }
    let e = from_str::<Small>("n = [1, 300]\n").unwrap_err();
    assert_eq!(e.path().unwrap().to_string(), "n[1]");

    // A key the type doesn't know is an error about it, where it is.
    #[derive(Debug, Deserialize)]
    #[serde(deny_unknown_fields)]
    #[allow(dead_code)]
    struct Strict {
        name: String,
    }
    let e = from_str::<Strict>("name = \"a\"\n\"nmae\" = \"b\"\n").unwrap_err();
    assert_eq!(
        e.to_string(),
        "`nmae`: unknown field `nmae`, expected `name` at line 2, column 1"
    );

    // A parse error keeps its position.
    let e = from_str::<Small>("n = [1,\n").unwrap_err();
    assert_eq!(e.kind(), ErrorKind::Syntax);
    assert!(e.line().is_some());
}

#[test]
fn datetimes_are_typed_or_text() {
    #[derive(Debug, Deserialize, Serialize)]
    struct Release {
        when: Datetime,
        text: String,
    }
    let r: Release = from_str("when = 1979-05-27T07:32:00Z\ntext = 1979-05-27\n").unwrap();
    assert_eq!(r.when.to_string(), "1979-05-27T07:32:00Z");
    assert_eq!(r.text, "1979-05-27");
    // A `Datetime` is written as a TOML date-time, not a string.
    assert_eq!(
        to_string(&r).unwrap(),
        "when = 1979-05-27T07:32:00Z\ntext = \"1979-05-27\"\n"
    );
    // Items keep date-times typed.
    let item: Item = from_str("when = 1979-05-27\n").unwrap();
    assert!(item.get("when").and_then(Item::as_datetime).is_some());
}

#[test]
fn what_toml_cant_hold_is_an_error() {
    #[derive(Serialize)]
    struct Big {
        n: u64,
    }
    let e = to_string(&Big { n: u64::MAX }).unwrap_err();
    assert_eq!(e.kind(), ErrorKind::Number);
    assert_eq!(e.path().unwrap().to_string(), "n");
    let e = to_string(&vec![Some(1), None]).unwrap_err();
    assert_eq!(e.kind(), ErrorKind::Type);
    let e = to_string(&1).unwrap_err();
    assert_eq!(e.kind(), ErrorKind::Type, "{e}");
    let mut keys = BTreeMap::new();
    keys.insert(1, "one");
    assert_eq!(to_string(&keys).unwrap(), "1 = \"one\"\n");
    assert_eq!(to_item(&Some(2)).unwrap(), Item::Integer(2));
}

#[test]
fn documents_values_and_items_serialize() {
    let doc = Document::parse(MANIFEST).unwrap();
    let item = to_item(&doc).unwrap();
    assert_eq!(item, doc.to_item());
    let value = doc.get("dependencies.serde").unwrap();
    assert_eq!(to_item(&value).unwrap(), value.to_item());
    assert_eq!(to_item(&item).unwrap(), item);
}

/// Every valid toml-test case reads through serde as it reads directly,
/// and writes back to the same values.
#[test]
fn every_toml_test_case_reads_the_same_through_serde() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/toml-test-data/tests");
    let Ok(list) = std::fs::read_to_string(dir.join("files-toml-1.1.0")) else {
        assert!(
            std::env::var_os("TOML_TEST_SUITE_REQUIRED").is_none(),
            "no toml-test data: run scripts/fetch-toml-test.sh"
        );
        eprintln!("skipped: no toml-test data (scripts/fetch-toml-test.sh)");
        return;
    };
    let mut checked = 0;
    for name in list
        .lines()
        .filter(|l| l.starts_with("valid/") && l.ends_with(".toml"))
    {
        let bytes = std::fs::read(dir.join(name)).unwrap();
        let Ok(text) = std::str::from_utf8(&bytes) else {
            continue;
        };
        let direct = Document::parse(text)
            .unwrap_or_else(|e| panic!("{name}: {e}"))
            .to_item();
        let via: Item = from_str(text).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert!(
            same(&via, &direct),
            "{name}: serde read\n{via:?}\nnot\n{direct:?}"
        );
        let written = to_string(&via).unwrap_or_else(|e| panic!("{name}: {e}"));
        let back = Document::parse(&written)
            .unwrap_or_else(|e| panic!("{name}: {e}\n{written}"))
            .to_item();
        assert!(same(&back, &direct), "{name}: wrote\n{written}");
        checked += 1;
    }
    assert!(checked > 200, "only {checked} cases");
}

/// Equal as TOML data: NaN equals NaN (toml-test has `nan`), and a
/// table's keys may come in any order (the encoder writes a table's
/// values before its sub-tables, as TOML requires).
fn same(a: &Item, b: &Item) -> bool {
    match (a, b) {
        (Item::Float(x), Item::Float(y)) => x == y || (x.is_nan() && y.is_nan()),
        (Item::Array(x), Item::Array(y)) => {
            x.len() == y.len() && x.iter().zip(y).all(|(p, q)| same(p, q))
        }
        (Item::Table(x), Item::Table(y)) => {
            x.len() == y.len()
                && x.iter().all(|(k, v)| {
                    y.iter()
                        .find(|(k2, _)| k2 == k)
                        .is_some_and(|(_, w)| same(v, w))
                })
        }
        _ => a == b,
    }
}
