//! serde: YAML into Rust types and back. `from_str` reads parse events;
//! `from_document` reads a parsed document through its views; both must
//! agree, on these cases and on every valid case of the official suite.

#[path = "yaml_test_suite/json.rs"]
#[allow(dead_code)]
mod json;

use forgo_lib_yaml::{Document, Elem, ErrorKind, Stream, from_document, from_str, to_string};
use json::Json;
use serde::de::{self, Deserializer, MapAccess, SeqAccess, Visitor};
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::collections::BTreeMap;
use std::fmt;

/// Both readers, which must agree.
fn both<T: for<'de> Deserialize<'de> + PartialEq + fmt::Debug>(text: &str) -> T {
    let a: T = from_str(text).unwrap_or_else(|e| panic!("from_str: {e}\n{text}"));
    let doc = Document::parse(text).unwrap();
    let b: T = from_document(&doc).unwrap_or_else(|e| panic!("from_document: {e}\n{text}"));
    assert_eq!(a, b, "the readers disagree on\n{text}");
    a
}

/// Both readers' errors, which must agree (`from_document` may also name
/// a file).
fn both_err<T: for<'de> Deserialize<'de> + fmt::Debug>(text: &str) -> forgo_lib_yaml::Error {
    let a = from_str::<T>(text).unwrap_err();
    let doc = Document::parse(text).unwrap();
    let b = from_document::<T>(&doc).unwrap_err();
    assert_eq!(
        a.to_string(),
        b.to_string(),
        "the readers' errors disagree on\n{text}"
    );
    assert_eq!(a.kind(), b.kind());
    a
}

#[derive(Debug, PartialEq, Deserialize, Serialize)]
struct Deployment {
    #[serde(rename = "apiVersion")]
    api_version: String,
    kind: String,
    metadata: Metadata,
    spec: Spec,
}

#[derive(Debug, PartialEq, Deserialize, Serialize)]
struct Metadata {
    name: String,
    #[serde(default)]
    labels: BTreeMap<String, String>,
}

#[derive(Debug, PartialEq, Deserialize, Serialize)]
struct Spec {
    replicas: u32,
    #[serde(default)]
    paused: bool,
    containers: Vec<Container>,
}

#[derive(Debug, PartialEq, Deserialize, Serialize)]
struct Container {
    name: String,
    image: String,
    #[serde(default)]
    args: Vec<String>,
    ports: Option<Vec<u16>>,
}

const DEPLOYMENT: &str = "\
apiVersion: apps/v1
kind: Deployment
metadata:
  name: web   # the front end
  labels: {app: web, tier: \"front\"}
spec:
  replicas: 0x3
  containers:
    - name: web
      image: nginx:1.27
      args: [--port, \"8080\"]
      ports: [80, 443]
    - name: sidecar
      image: envoy:1.31
      ports: ~
";

#[test]
fn structs_read_from_both_readers() {
    let d: Deployment = both(DEPLOYMENT);
    assert_eq!(d.metadata.labels["tier"], "front");
    assert_eq!(d.spec.replicas, 3);
    assert_eq!(d.spec.containers[0].args, ["--port", "8080"]);
    assert_eq!(d.spec.containers[0].ports, Some(vec![80, 443]));
    assert_eq!(d.spec.containers[1].ports, None);
}

#[test]
fn scalars_follow_the_core_schema_and_strings_take_any_scalar() {
    #[derive(Debug, PartialEq, Deserialize)]
    struct S {
        version: String,
        on: String,
        octal: u32,
        big: u64,
        huge: i128,
        neg: i8,
        exp: f64,
        inf: f64,
        yes: bool,
        nothing: Option<u8>,
        empty: Option<String>,
        quoted: String,
    }
    let s: S = both(
        "version: 1.10\non: true\noctal: 0o17\nbig: 18446744073709551615\nhuge: -170141183460469231731687303715884105728\n\
         neg: -128\nexp: 2.5e3\ninf: -.inf\nyes: True\nnothing: ~\nempty:\nquoted: '42'\n",
    );
    assert_eq!(s.version, "1.10", "a plain scalar reads as it was written");
    assert_eq!(s.on, "true");
    assert_eq!(
        (s.octal, s.big, s.huge, s.neg),
        (15, u64::MAX, i128::MIN, -128)
    );
    assert_eq!((s.exp, s.inf, s.yes), (2500.0, f64::NEG_INFINITY, true));
    assert_eq!((s.nothing, s.empty, s.quoted.as_str()), (None, None, "42"));
    let nan: f64 = from_str(".nan").unwrap();
    assert!(nan.is_nan());
}

#[test]
fn strings_without_escapes_are_lent() {
    #[derive(Debug, Deserialize)]
    struct R<'a> {
        plain: &'a str,
        #[serde(borrow)]
        quoted: Cow<'a, str>,
        #[serde(borrow)]
        escaped: Cow<'a, str>,
    }
    let text = "plain: hello\nquoted: 'world'\nescaped: \"a\\tb\"\n";
    let r: R = from_str(text).unwrap();
    assert_eq!(r.plain, "hello");
    assert!(matches!(r.quoted, Cow::Borrowed("world")));
    assert!(matches!(&r.escaped, Cow::Owned(s) if s == "a\tb"));
    // An escaped string can't be lent to a `&str`.
    #[derive(Debug, Deserialize)]
    #[allow(dead_code)]
    struct Strict<'a> {
        escaped: &'a str,
    }
    let err = from_str::<Strict>("escaped: \"a\\tb\"\n").unwrap_err();
    assert_eq!(err.kind(), ErrorKind::Type);
    // From a document, every string is lent.
    let doc = Document::parse("escaped: \"a\\tb\"\n").unwrap();
    let s: Strict = from_document(&doc).unwrap();
    assert_eq!(s.escaped, "a\tb");
}

#[derive(Debug, PartialEq, Deserialize, Serialize)]
enum Shape {
    Empty,
    Circle(f64),
    Point(i32, i32),
    Rect { w: u32, h: u32 },
}

#[test]
fn enums_are_strings_one_key_mappings_or_tags() {
    let shapes: Vec<Shape> = both(
        "\
- Empty
- Circle: 2.5
- Point: [1, -2]
- Rect: {w: 3, h: 4}
- !Circle 1.5
- !Point [5, 6]
- !Rect {w: 7, h: 8}
- !Empty
",
    );
    assert_eq!(
        shapes,
        [
            Shape::Empty,
            Shape::Circle(2.5),
            Shape::Point(1, -2),
            Shape::Rect { w: 3, h: 4 },
            Shape::Circle(1.5),
            Shape::Point(5, 6),
            Shape::Rect { w: 7, h: 8 },
            Shape::Empty,
        ]
    );
    let err = both_err::<Shape>("Triangle\n");
    // A value of the wrong type, as forgo_lib_json and forgo_lib_toml say.
    assert_eq!(err.kind(), ErrorKind::Type);
    assert!(
        err.to_string().contains("unknown variant `Triangle`"),
        "{err}"
    );
    let err = both_err::<Shape>("{Circle: 1, Empty: ~}\n");
    assert_eq!(err.kind(), ErrorKind::Type);
}

#[test]
fn aliases_and_merge_keys_read_as_yaml_means_them() {
    #[derive(Debug, PartialEq, Deserialize)]
    struct Compose {
        services: BTreeMap<String, Service>,
    }
    #[derive(Debug, PartialEq, Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Service {
        image: String,
        restart: String,
        #[serde(default)]
        memory: Option<String>,
        logging: Logging,
    }
    #[derive(Debug, PartialEq, Deserialize)]
    struct Logging {
        driver: String,
    }
    let c: Compose = both(
        "\
x-defaults: &defaults
  restart: always
  image: app:1.0
  logging: &logging
    driver: json-file
x-limits: &limits
  memory: 512M
  restart: on-failure
services:
  web:
    image: app:1.1
    <<: [*defaults, *limits]
  worker:
    <<: *defaults
    logging: *logging
  nested:
    <<: {<<: *defaults, image: app:2.0}
",
    );
    let web = &c.services["web"];
    assert_eq!(
        (web.image.as_str(), web.restart.as_str()),
        ("app:1.1", "always")
    );
    assert_eq!(web.memory.as_deref(), Some("512M"));
    assert_eq!(c.services["worker"].logging.driver, "json-file");
    assert_eq!(c.services["nested"].image, "app:2.0");
    assert_eq!(c.services["nested"].restart, "always");
    // A `<<` that isn't a merge is an ordinary key.
    let m: BTreeMap<String, u8> = both("<<: 5\n'<<': 6\n");
    assert_eq!(m["<<"], 6);
}

#[test]
fn aliases_are_bounded_and_must_name_an_anchor_before_them() {
    let mut text = String::from("a: &a [x, x, x, x, x, x, x, x, x, x]\n");
    for (prev, name) in ["a", "b", "c", "d", "e", "f"]
        .iter()
        .zip(["b", "c", "d", "e", "f", "g"])
    {
        let items = vec![format!("*{prev}"); 10].join(", ");
        text.push_str(&format!("{name}: &{name} [{items}]\n"));
    }
    // Straight from the text, the error says where the copy got too big.
    let err = from_str::<BTreeMap<String, Json>>(&text).unwrap_err();
    assert_eq!(err.kind(), ErrorKind::Alias);
    assert!(
        err.to_string()
            .contains("expand to more than 1000000 nodes"),
        "{err}"
    );
    assert!(err.path().is_some() && err.line().is_some(), "{err}");
    let doc = Document::parse(&text).unwrap();
    let err = from_document::<BTreeMap<String, Json>>(&doc).unwrap_err();
    assert_eq!(err.kind(), ErrorKind::Alias);
    // A few levels are fine.
    let small = text.lines().take(3).collect::<Vec<_>>().join("\n");
    let m: BTreeMap<String, Json> = both(&small);
    assert_eq!(m.len(), 3);
    // Ignoring a field doesn't copy it.
    #[derive(Debug, PartialEq, Deserialize)]
    struct OnlyA {
        a: Vec<String>,
    }
    assert_eq!(both::<OnlyA>(&small).a.len(), 10);
    // An alias inside the node it names.
    let err = from_str::<Json>("a: &a [x, *a]\n").unwrap_err();
    assert_eq!(err.kind(), ErrorKind::Alias);
    assert!(
        err.to_string().contains("inside the node it names"),
        "{err}"
    );
    let doc = Document::parse("a: &a [x, *a]\n").unwrap();
    assert_eq!(
        from_document::<Json>(&doc).unwrap_err().kind(),
        ErrorKind::Alias
    );
    // An alias before its anchor.
    let err = from_str::<Json>("a: *x\nb: &x 1\n").unwrap_err();
    assert_eq!(err.kind(), ErrorKind::Alias);
    assert_eq!((err.line(), err.column()), (Some(1), Some(4)));
}

#[test]
fn errors_say_where() {
    #[derive(Debug, Deserialize)]
    #[allow(dead_code)]
    struct Top {
        spec: Spec,
    }
    let err = both_err::<Top>("spec:\n  replicas: two\n  containers: []\n");
    assert_eq!(err.kind(), ErrorKind::Type);
    assert_eq!(
        err.path().map(ToString::to_string).as_deref(),
        Some("spec.replicas")
    );
    assert_eq!(
        err.to_string(),
        "`spec.replicas`: invalid type: string \"two\", expected u32 at line 2, column 13"
    );
    let err =
        both_err::<Top>("spec:\n  replicas: 1\n  containers:\n    - name: a\n      image: [x]\n");
    assert_eq!(
        err.path().map(ToString::to_string).as_deref(),
        Some("spec.containers[0].image")
    );
    assert_eq!((err.line(), err.column()), (Some(5), Some(14)));
    let err = both_err::<Top>("spec:\n  replicas: 1\n");
    assert_eq!(err.kind(), ErrorKind::NotFound);
    assert_eq!(
        err.to_string(),
        "`spec`: missing field `containers` at line 2, column 3"
    );
    let err = both_err::<u8>("300");
    assert_eq!(
        err.to_string(),
        "invalid value: integer `300`, expected u8 at line 1, column 1"
    );
    // A key the type doesn't know is an error about it, where it is.
    #[derive(Debug, Deserialize)]
    #[serde(deny_unknown_fields)]
    #[allow(dead_code)]
    struct Strict {
        name: String,
    }
    let err = both_err::<Strict>(
        "name: a
nmae: b
",
    );
    assert_eq!(
        err.to_string(),
        "`nmae`: unknown field `nmae`, expected `name` at line 2, column 1"
    );
    // Text that isn't one document.
    let err = from_str::<Json>("a: 1\n---\nb: 2\n").unwrap_err();
    assert_eq!(err.kind(), ErrorKind::MultipleDocuments);
    assert_eq!((err.line(), err.column()), (Some(2), Some(1)));
    let err = from_str::<Json>("a: [1\n").unwrap_err();
    assert_eq!(err.kind(), ErrorKind::Syntax);
    // Nesting past the limit is an error, not a stack overflow.
    let deep = format!("{}{}", "[".repeat(600), "]".repeat(600));
    assert_eq!(
        from_str::<Json>(&deep).unwrap_err().kind(),
        ErrorKind::Depth
    );
    // Read from a file, an error names it.
    let path = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("serde_errors.yaml");
    std::fs::write(&path, "replicas: x\n").unwrap();
    let doc = Document::read(&path).unwrap();
    let err = from_document::<BTreeMap<String, u8>>(&doc).unwrap_err();
    assert_eq!(err.file(), Some(path.as_path()));
}

#[test]
fn every_document_of_a_stream() {
    let all: Vec<BTreeMap<String, u8>> =
        forgo_lib_yaml::from_str_all("a: 1\n---\nb: 2\n...\n---\nc: &x 3\nd: *x\n").unwrap();
    assert_eq!(all.len(), 3);
    assert_eq!(all[2]["d"], 3);
    // Anchors belong to their document.
    let err = forgo_lib_yaml::from_str_all::<Json>("a: &x 1\n---\nb: *x\n").unwrap_err();
    assert_eq!(err.kind(), ErrorKind::Alias);
    assert_eq!(err.line(), Some(3));
    assert!(
        forgo_lib_yaml::from_str_all::<Json>("# nothing\n")
            .unwrap()
            .is_empty()
    );
    // Documents with no content are skipped (as kubectl skips them); an
    // explicit null is a value.
    assert_eq!(
        forgo_lib_yaml::from_str_all::<Option<u8>>(
            "---\n---\n5\n--- ~\n---\n# Source: x.yaml\n---\n"
        )
        .unwrap(),
        [Some(5), None]
    );
    #[derive(Debug, Deserialize)]
    #[allow(dead_code)]
    struct Kind {
        kind: String,
    }
    let all: Vec<Kind> = forgo_lib_yaml::from_str_all(
        "---\n# Source: a.yaml\nkind: Service\n---\n# Source: b.yaml\n---\nkind: Deployment\n---\n",
    )
    .unwrap();
    assert_eq!(all.len(), 2);
}

#[test]
fn empty_text_is_a_null() {
    assert_eq!(from_str::<Option<u8>>("").unwrap(), None);
    assert_eq!(from_str::<Option<u8>>("# just a comment\n").unwrap(), None);
    assert_eq!(from_str::<()>("~").unwrap(), ());
    assert_eq!(from_str::<Option<Vec<u8>>>("---\n").unwrap(), None);
}

#[test]
fn values_write_and_read_back() {
    let d: Deployment = both(DEPLOYMENT);
    let text = to_string(&d).unwrap();
    assert_eq!(from_str::<Deployment>(&text).unwrap(), d);
    assert!(
        text.starts_with("apiVersion: apps/v1\nkind: Deployment\nmetadata:\n  name: web\n"),
        "{text}"
    );
    // Strings that would read as something else are quoted; floats read
    // back as the same float.
    #[derive(Debug, PartialEq, Deserialize, Serialize)]
    struct S {
        version: String,
        flag: String,
        empty: String,
        multi: String,
        floats: Vec<f64>,
        nothing: Option<u8>,
        shapes: Vec<Shape>,
        keys: BTreeMap<u32, String>,
    }
    let s = S {
        version: "1.10".into(),
        flag: "true".into(),
        empty: String::new(),
        multi: "line one\nline two\n".into(),
        floats: vec![1.0, -0.0, 0.1, 1e300, 5e-324, f64::INFINITY],
        nothing: None,
        shapes: vec![
            Shape::Empty,
            Shape::Circle(1.0),
            Shape::Point(1, 2),
            Shape::Rect { w: 1, h: 2 },
        ],
        keys: BTreeMap::from([(1, "one".to_string()), (20, "twenty".to_string())]),
    };
    let text = to_string(&s).unwrap();
    assert!(text.contains("version: \"1.10\"\n"), "{text}");
    assert!(text.contains("flag: \"true\"\n"), "{text}");
    assert!(
        text.contains("multi: |\n  line one\n  line two\n"),
        "{text}"
    );
    assert!(text.contains("nothing: null\n"), "{text}");
    assert!(text.contains("  1: one\n"), "{text}");
    let back: S = from_str(&text).unwrap();
    assert_eq!(back, s);
    for (a, b) in back.floats.iter().zip(&s.floats) {
        assert_eq!(a.to_bits(), b.to_bits());
    }
}

#[test]
fn documents_values_and_trees_serialize_as_their_data() {
    let doc = Document::parse("base: &b {x: 1}\nuse: {<<: *b, y: 2}\nlist: [*b]\n").unwrap();
    let text = to_string(&doc).unwrap();
    assert_eq!(
        text,
        "base:\n  x: 1\nuse:\n  x: 1\n  y: 2\nlist:\n  - x: 1\n"
    );
    assert_eq!(to_string(&doc.get("use").unwrap()).unwrap(), "x: 1\ny: 2\n");
    let stream = Stream::parse("a: 1\n---\n- 2\n").unwrap();
    assert_eq!(to_string(&stream).unwrap(), "- a: 1\n- - 2\n");
    // An element reads any data, and writes it as it reads.
    let elem: Elem = from_str("{name: web, ports: [80, 443], tags: ~}").unwrap();
    assert_eq!(
        elem.to_string(),
        "{name: web, ports: [80, 443], tags: null}"
    );
    assert_eq!(
        to_string(&elem).unwrap(),
        "name: web\nports:\n  - 80\n  - 443\ntags: null\n"
    );
    // An alias is only data within its document.
    let tree = doc.get("list").unwrap().elem().clone();
    assert!(
        to_string(&tree)
            .unwrap_err()
            .to_string()
            .contains("alias `*b`")
    );
}

// ---------------------------------------------------------------------
// The official suite
// ---------------------------------------------------------------------

struct JsonVisitor;

/// A key's text, as the suite's JSON writes it.
fn key_text(k: Json) -> Result<String, String> {
    Ok(match k {
        Json::Str(s) => s,
        Json::Null => String::new(),
        Json::Bool(b) => b.to_string(),
        Json::Int(i) => i.to_string(),
        Json::Float(x) => x.to_string(),
        Json::Arr(_) | Json::Obj(_) => return Err("collection used as a mapping key".into()),
    })
}

impl<'de> Visitor<'de> for JsonVisitor {
    type Value = Json;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("any value")
    }

    fn visit_bool<E: de::Error>(self, v: bool) -> Result<Json, E> {
        Ok(Json::Bool(v))
    }

    fn visit_i64<E: de::Error>(self, v: i64) -> Result<Json, E> {
        Ok(Json::Int(v.into()))
    }

    fn visit_u64<E: de::Error>(self, v: u64) -> Result<Json, E> {
        Ok(Json::Int(v.into()))
    }

    fn visit_i128<E: de::Error>(self, v: i128) -> Result<Json, E> {
        Ok(Json::Int(v))
    }

    fn visit_u128<E: de::Error>(self, v: u128) -> Result<Json, E> {
        Ok(i128::try_from(v).map_or(Json::Float(v as f64), Json::Int))
    }

    fn visit_f64<E: de::Error>(self, v: f64) -> Result<Json, E> {
        Ok(Json::Float(v))
    }

    fn visit_str<E: de::Error>(self, v: &str) -> Result<Json, E> {
        Ok(Json::Str(v.to_string()))
    }

    fn visit_unit<E: de::Error>(self) -> Result<Json, E> {
        Ok(Json::Null)
    }

    fn visit_none<E: de::Error>(self) -> Result<Json, E> {
        Ok(Json::Null)
    }

    fn visit_some<D: Deserializer<'de>>(self, d: D) -> Result<Json, D::Error> {
        Json::deserialize(d)
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Json, A::Error> {
        let mut items = Vec::new();
        while let Some(item) = seq.next_element()? {
            items.push(item);
        }
        Ok(Json::Arr(items))
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Json, A::Error> {
        let mut out: Vec<(String, Json)> = Vec::new();
        while let Some((k, v)) = map.next_entry::<Json, Json>()? {
            let key = key_text(k).map_err(de::Error::custom)?;
            // A JSON object can't hold duplicates; the last value wins.
            match out.iter_mut().find(|(kk, _)| *kk == key) {
                Some(slot) => slot.1 = v,
                None => out.push((key, v)),
            }
        }
        Ok(Json::Obj(out))
    }
}

impl<'de> Deserialize<'de> for Json {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Json, D::Error> {
        d.deserialize_any(JsonVisitor)
    }
}

/// Every valid case with an `in.json`: (id, in.yaml, in.json).
fn suite_cases() -> Vec<(String, Vec<u8>, String)> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/yaml-test-suite-data");
    let Ok(entries) = std::fs::read_dir(&root) else {
        assert!(
            std::env::var_os("YAML_TEST_SUITE_REQUIRED").is_none(),
            "the yaml-test-suite data is missing: run scripts/fetch-yaml-test-suite.sh"
        );
        return Vec::new();
    };
    let mut dirs: Vec<std::path::PathBuf> = Vec::new();
    for e in entries.filter_map(Result::ok) {
        let name = e.file_name().to_string_lossy().into_owned();
        if name == "name" || name == "tags" || name.starts_with('.') || !e.path().is_dir() {
            continue;
        }
        if e.path().join("in.yaml").exists() {
            dirs.push(e.path());
        } else if let Ok(subs) = std::fs::read_dir(e.path()) {
            dirs.extend(
                subs.filter_map(Result::ok)
                    .map(|s| s.path())
                    .filter(|p| p.join("in.yaml").exists()),
            );
        }
    }
    dirs.sort();
    dirs.into_iter()
        .filter(|d| !d.join("error").exists())
        .filter_map(|d| {
            let json = std::fs::read_to_string(d.join("in.json")).ok()?;
            let id = d.strip_prefix(&root).unwrap().display().to_string();
            Some((id, std::fs::read(d.join("in.yaml")).unwrap(), json))
        })
        .collect()
}

#[test]
fn the_suite_reads_through_serde_as_its_json_says() {
    let cases = suite_cases();
    let mut failures = Vec::new();
    for (id, yaml, json) in &cases {
        let expected = json::parse_many(json).unwrap_or_else(|e| panic!("{id}: in.json: {e}"));
        let text = forgo_lib_yaml::syntax::input::decode(yaml).unwrap();
        let stream = Stream::parse(&text).unwrap_or_else(|e| panic!("{id}: {e}"));
        // Through the documents.
        let docs: Vec<&Document> = stream.iter().filter(|d| !d.is_placeholder()).collect();
        let got: Result<Vec<Json>, _> = docs.iter().map(|d| from_document::<Json>(d)).collect();
        match got {
            Ok(got) if got == expected => {}
            Ok(got) => failures.push(format!(
                "{id}: from_document gave {got:?}, expected {expected:?}"
            )),
            Err(e) => failures.push(format!("{id}: from_document failed: {e}")),
        }
        // Straight from the text, when it holds one document.
        match (from_str::<Json>(&text), expected.len()) {
            (Ok(v), 1) if v == expected[0] => {}
            (Ok(Json::Null), 0) => {}
            (Err(e), n) if n > 1 && e.kind() == ErrorKind::MultipleDocuments => {}
            (Ok(v), _) => {
                failures.push(format!("{id}: from_str gave {v:?}, expected {expected:?}"))
            }
            (Err(e), _) => failures.push(format!("{id}: from_str failed: {e}")),
        }
    }
    println!(
        "serde: {} suite cases with JSON, {} failures",
        cases.len(),
        failures.len()
    );
    assert!(
        failures.is_empty(),
        "{} failures:\n{}",
        failures.len(),
        failures.join("\n")
    );
}
