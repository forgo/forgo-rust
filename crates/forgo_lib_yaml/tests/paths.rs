//! Paths, typed reads, selection, edits by path, streams, numbers and
//! errors: the API forgo_lib_yaml shares with forgo_lib_toml.

use forgo_lib_rand::{Rng, XorShift64};
use forgo_lib_yaml::{
    Document, Elem, ErrorKind, MapKey, Mapping, Node, Path, Scalar, Seg, Stream, Style, Value,
};
use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap};

const WORKFLOW: &str = "\
# CI
name: CI
on:
  push:
    branches: [main]
env:
  RUST_LOG: info
  '1.0': quoted
  200: ok
jobs:
  test:
    runs-on: ubuntu-24.04   # pinned
    timeout-minutes: 30
    steps:
      - uses: actions/checkout@v4
      - run: cargo test
  lint:
    runs-on: macos-15
    steps:
      - uses: actions/checkout@v4
";

fn doc() -> Document {
    Document::parse(WORKFLOW).unwrap()
}

fn texts<'a>(found: impl Iterator<Item = (Path<'static>, Value<'a>)>) -> Vec<String> {
    found.map(|(p, e)| format!("{p} = {e}")).collect()
}

// ---------------------------------------------------------------------
// The path syntax (the same as forgo_lib_toml's)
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
        Path::parse("[0].name").unwrap().segments(),
        [Seg::Index(0), Seg::key("name")]
    );
    assert_eq!(
        Path::parse("steps[*]").unwrap().segments(),
        [Seg::key("steps"), Seg::Wildcard]
    );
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
    ] {
        let err = forgo_lib_yaml::Error::from(Path::parse(text).unwrap_err());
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
        "jobs.test.runs-on",
        r#"env."1.0""#,
        "jobs.*.steps[0].uses",
        "[3]",
        "*",
        r#""""#,
    ] {
        let p = Path::parse(text).unwrap();
        assert_eq!(p.to_string(), text);
        assert_eq!(Path::parse(&p.to_string()).unwrap(), p);
    }
}

#[test]
fn keys_as_they_are_have_no_syntax() {
    let doc = Document::parse("a.b: 1\na:\n  b: 2\n'*': 3\n").unwrap();
    assert_eq!(doc.get(["a.b"]).and_then(|v| v.as_i64()), Some(1));
    assert_eq!(doc.get("a.b").and_then(|v| v.as_i64()), Some(2));
    assert_eq!(doc.get(r#""a.b""#).and_then(|v| v.as_i64()), Some(1));
    // In an array of keys, `*` is a key, not a wildcard.
    assert_eq!(doc.get(["*"]).and_then(|v| v.as_i64()), Some(3));
    let keys = vec!["a".to_string(), "b".to_string()];
    assert_eq!(doc.get(&keys).and_then(|v| v.as_i64()), Some(2));
    let path = Path::root().join("a").join("b");
    assert_eq!(doc.get(&path).and_then(|v| v.as_i64()), Some(2));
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
fn get_follows_mappings_and_sequences() {
    let d = doc();
    assert_eq!(d.get("name").and_then(|v| v.as_str()), Some("CI"));
    assert_eq!(
        d.get("jobs.test.steps[1].run").and_then(|v| v.as_str()),
        Some("cargo test")
    );
    assert_eq!(
        d.get("on.push.branches[0]").and_then(|v| v.as_str()),
        Some("main")
    );
    // Keys that aren't strings match by their text.
    assert_eq!(d.get("env.200").and_then(|v| v.as_str()), Some("ok"));
    assert_eq!(
        d.get(r#"env."1.0""#).and_then(|v| v.as_str()),
        Some("quoted")
    );
    // Missing, past the end, or through a scalar: nothing.
    assert!(d.get("jobs.deploy").is_none());
    assert!(d.get("jobs.test.steps[2]").is_none());
    assert!(d.get("name.first").is_none());
    assert!(d.get("not a path").is_none());
    // A wildcard gets the first match.
    assert_eq!(
        d.get("jobs.*.runs-on").and_then(|v| v.as_str()),
        Some("ubuntu-24.04")
    );
    assert!(d.contains("jobs.lint"));
    assert!(!d.contains("jobs.lint.timeout-minutes"));
    // The empty path is the root.
    assert!(d.get("").is_some_and(|root| root.as_map().is_some()));
}

#[test]
fn a_repeated_key_reads_as_its_last_entry() {
    let d = Document::parse("a: 1\nb: 2\na: 3\n").unwrap();
    assert_eq!(d.get_as::<i64>("a").unwrap(), 3);
    let err = d.check_unique_keys().unwrap_err();
    assert_eq!(err.kind(), ErrorKind::Duplicate);
    assert_eq!(
        err.to_string(),
        "`a`: this key is defined twice (first on line 1) at line 3, column 1"
    );
    let d = Document::parse("x:\n  - {k: 1, k: 2}\n").unwrap();
    let err = d.check_unique_keys().unwrap_err();
    assert_eq!(err.path().map(Path::to_string).as_deref(), Some("x[0].k"));
}

#[test]
fn get_as_reads_rust_types() {
    let d = Document::parse(
        "\
s: text
version: 1.10
flag: true
yes: True
n: -7
big: 18446744073709551615
hex: 0x1F
f: 2.5e3
inf: -.inf
none: ~
list: [1, 2, 3]
map: {b: x, a: y}
",
    )
    .unwrap();
    assert_eq!(d.get_as::<&str>("s").unwrap(), "text");
    assert_eq!(d.get_as::<String>("s").unwrap(), "text");
    assert_eq!(d.get_as::<Cow<str>>("s").unwrap(), "text");
    // A plain scalar reads as the text it was written as.
    assert_eq!(d.get_as::<&str>("version").unwrap(), "1.10");
    assert_eq!(d.get_as::<&str>("yes").unwrap(), "True");
    assert_eq!(d.get_as::<f64>("version").unwrap(), 1.1);
    assert!(d.get_as::<bool>("flag").unwrap());
    assert!(d.get_as::<bool>("yes").unwrap());
    assert_eq!(d.get_as::<i8>("n").unwrap(), -7);
    assert_eq!(d.get_as::<u64>("big").unwrap(), u64::MAX);
    assert_eq!(d.get_as::<u8>("hex").unwrap(), 31);
    assert_eq!(d.get_as::<f64>("f").unwrap(), 2500.0);
    assert_eq!(d.get_as::<f64>("n").unwrap(), -7.0);
    assert_eq!(d.get_as::<f64>("inf").unwrap(), f64::NEG_INFINITY);
    assert_eq!(d.get_as::<Option<i64>>("none").unwrap(), None);
    assert_eq!(d.get_as::<Option<i64>>("missing").unwrap(), None);
    assert_eq!(d.get_as::<Option<i64>>("n").unwrap(), Some(-7));
    assert_eq!(d.get_as::<Vec<u8>>("list").unwrap(), [1, 2, 3]);
    let map: BTreeMap<String, String> = d.get_as("map").unwrap();
    assert_eq!(
        map.into_iter().collect::<Vec<_>>(),
        [("a".into(), "y".into()), ("b".into(), "x".into())]
    );
    let map: HashMap<String, &str> = d.get_as("map").unwrap();
    assert_eq!(map["b"], "x");
    let e: &Elem = d.get_as("list").unwrap();
    assert_eq!(e.as_seq().map(<[Elem]>::len), Some(3));
    let node: Node = d.get_as("s").unwrap();
    assert_eq!(node, Node::string("text"));
}

#[test]
fn get_as_errors_name_the_path() {
    let d = doc();
    let err = d.get_as::<u32>("name").unwrap_err();
    assert_eq!(err.kind(), ErrorKind::Type);
    assert_eq!(
        err.to_string(),
        "`name`: expected an integer, found a string at line 2, column 7"
    );
    assert_eq!(d.get_as::<u8>("jobs.test.timeout-minutes").unwrap(), 30);
    let err = d.get_as::<i8>("env.200").unwrap_err();
    assert_eq!(
        err.to_string(),
        "`env.200`: expected an integer, found a string at line 9, column 8"
    );
    let err = d.get_as::<String>("jobs.deploy.runs-on").unwrap_err();
    assert_eq!(err.kind(), ErrorKind::NotFound);
    assert_eq!(err.to_string(), "`jobs.deploy.runs-on`: not set");
    let err = d.get_as::<String>("name.first").unwrap_err();
    assert_eq!(err.kind(), ErrorKind::Type);
    assert_eq!(
        err.to_string(),
        "`name`: expected a mapping (for the key `first`), found a string at line 2, column 7"
    );
    let err = d.get_as::<String>("jobs.test.steps.first").unwrap_err();
    assert_eq!(
        err.to_string(),
        "`jobs.test.steps`: expected a mapping (for the key `first`), found a sequence at line 15, column 7"
    );
    let err = d.get_as::<String>("jobs[0]").unwrap_err();
    assert_eq!(
        err.to_string(),
        "`jobs`: expected a sequence (for index 0), found a mapping at line 11, column 3"
    );
    let err = d.get_as::<String>("jobs..test").unwrap_err();
    assert_eq!(err.kind(), ErrorKind::Path);
    // Inside a collection, the error has the item's path.
    let err = Document::parse("ports: [80, x]\n")
        .unwrap()
        .get_as::<Vec<u16>>("ports")
        .unwrap_err();
    assert_eq!(
        err.to_string(),
        "`ports[1]`: expected an integer, found a string at line 1, column 13"
    );
    let err = Document::parse("n: 300\n")
        .unwrap()
        .get_as::<u8>("n")
        .unwrap_err();
    assert_eq!(
        err.to_string(),
        "`n`: 300 is out of range for u8 (from 0 to 255) at line 1, column 4"
    );
    let err = Document::parse("n: ~\n")
        .unwrap()
        .get_as::<String>("n")
        .unwrap_err();
    assert_eq!(
        err.to_string(),
        "`n`: expected a string, found a null at line 1, column 4"
    );
}

#[test]
fn views_iterate_and_paths_name_their_keys() {
    let d = doc();
    let mut jobs = Vec::new();
    for (name, job) in d.get("jobs").and_then(|v| v.as_map()).unwrap() {
        jobs.push(format!("{name} on {}", job.get("runs-on").unwrap()));
    }
    assert_eq!(jobs, ["test on ubuntu-24.04", "lint on macos-15"]);
    let steps = d.get("jobs.test.steps").and_then(|v| v.as_seq()).unwrap();
    let uses: Vec<&str> = steps
        .into_iter()
        .filter_map(|s| s.get("uses")?.as_str())
        .collect();
    assert_eq!(uses, ["actions/checkout@v4"]);
    // The key each match of a wildcard stands for.
    let names: Vec<String> = d
        .select("jobs.*")
        .filter_map(|(path, _)| path.last_key().map(str::to_string))
        .collect();
    assert_eq!(names, ["test", "lint"]);
    // A path can be an owned `String`.
    let job = String::from("lint");
    assert!(d.get(format!("jobs.{job}.runs-on")).is_some());
    // The root reads as a value; its element is the tree as written.
    assert_eq!(d.root().as_map().map(|m| m.len()), Some(4));
    assert_eq!(d.root().elem().span(), Some(5..WORKFLOW.len() - 1));
    assert_eq!(d.source(), Some(WORKFLOW));
}

#[test]
fn a_null_holds_nothing() {
    // `env:` with nothing after it is a null: reading below it finds
    // nothing, and setting below it makes the mapping.
    let mut d = Document::parse("name: web\nenv:\n").unwrap();
    assert!(d.get("env.LOG").is_none());
    assert_eq!(d.get_as::<Option<&str>>("env.LOG").unwrap(), None);
    assert_eq!(
        d.get_as::<&str>("env.LOG").unwrap_err().kind(),
        ErrorKind::NotFound
    );
    assert_eq!(d.get_as::<Option<u8>>("env[0]").unwrap(), None);
    assert!(!d.remove("env.LOG").unwrap());
    d.set("env.LOG", "info").unwrap();
    assert_eq!(d.to_string(), "name: web\nenv:\n  LOG: info\n");
    // So does an empty document of a stream.
    let s = Stream::parse("kind: Service\n---\n# nothing here\n---\n").unwrap();
    let kinds: Vec<Option<&str>> = s
        .iter()
        .map(|d| d.get("kind").and_then(|v| v.as_str()))
        .collect();
    assert_eq!(kinds, [Some("Service"), None, None]);
    // A scalar on the way is still an error.
    assert_eq!(
        d.get_as::<&str>("name.first").unwrap_err().kind(),
        ErrorKind::Type
    );
}

#[test]
fn errors_say_what_to_fix() {
    let msg = |text: &str| Document::parse(text).unwrap_err().to_string();
    // What isn't closed, and where it opens.
    assert_eq!(
        msg("image: \"nginx:1.27\nreplicas: 3\n"),
        "continuation line is not indented enough (inside the string quoted at line 1, column 8: is its closing `\"` missing?) at line 2, column 1"
    );
    assert_eq!(
        msg("image: 'nginx"),
        "this quoted string has no closing `'` at line 1, column 8"
    );
    assert_eq!(
        msg("labels: {app: web\nimage: x\n"),
        "a line inside the `{` at line 1, column 9 must be indented more than the block around it (is its closing `}` missing?) at line 2, column 1"
    );
    assert_eq!(
        msg("args: [a, b\n"),
        "this `[` is never closed (no `]` after it) at line 1, column 7"
    );
    // Tabs as indentation.
    assert_eq!(
        msg("spec:\n\treplicas: 3\n"),
        "tabs can't indent YAML: use spaces at line 2, column 1"
    );
    // The slip behind an error, when it's a common one.
    for (text, hint) in [
        (
            "spec:\n  replicas:3\n  image: nginx\n",
            "(is a space missing after the `:` in `replicas:3`?)",
        ),
        (
            "steps:\n  -run: a\n  - run: b\n",
            "(is a space missing after the `-` in `-run: a`?)",
        ),
        (
            "spec:\n  replicas: 3\n   image: nginx\n",
            "(is this line indented more than the one above it?)",
        ),
        (
            "a:\n  - x\n - y\n",
            "(is this line indented like the ones above it?)",
        ),
        (
            "key: value: other\n",
            "(a value with `: ` in it must be quoted)",
        ),
        (
            "a: 'it's'\n",
            "(a `'` inside a single-quoted string is written `''`)",
        ),
    ] {
        assert!(msg(text).contains(hint), "{text:?}: {}", msg(text));
    }
    // Keys that need quotes in a path.
    let d = Document::parse("labels:\n  app.kubernetes.io/name: web\n  team.name: core\n").unwrap();
    assert_eq!(
        d.get_as::<&str>("labels.app.kubernetes.io/name")
            .unwrap_err()
            .to_string(),
        "`labels.app.kubernetes.io/name` isn't a path: `/` can only be in a quoted key, as in `\"a/b\"` at column 25"
    );
    assert_eq!(
        d.get_as::<&str>("labels.team.name")
            .unwrap_err()
            .to_string(),
        "`labels.team.name`: not set (for the key `team.name`, quote it: `labels.\"team.name\"`)"
    );
    assert_eq!(
        d.get_as::<&str>(r#"labels."app.kubernetes.io/name""#)
            .unwrap(),
        "web"
    );
}

#[test]
fn select_finds_every_match_in_order() {
    let d = doc();
    assert_eq!(
        texts(d.select("jobs.*.runs-on")),
        [
            "jobs.test.runs-on = ubuntu-24.04",
            "jobs.lint.runs-on = macos-15"
        ]
    );
    assert_eq!(
        texts(d.select("jobs.*.steps[*].uses")),
        [
            "jobs.test.steps[0].uses = actions/checkout@v4",
            "jobs.lint.steps[0].uses = actions/checkout@v4"
        ]
    );
    assert_eq!(
        texts(d.select("on.push.branches[*]")),
        ["on.push.branches[0] = main"]
    );
    // Scalar keys are named by their text, quoted where the syntax needs it.
    assert_eq!(
        texts(d.select("env.*")),
        [
            "env.RUST_LOG = info",
            r#"env."1.0" = quoted"#,
            "env.200 = ok"
        ]
    );
    // Without a wildcard, at most one; a malformed path matches nothing.
    assert_eq!(d.select("name").count(), 1);
    assert_eq!(d.select("jobs.*.timeout-minutes").count(), 1);
    assert_eq!(d.select("a..b").count(), 0);
    assert_eq!(
        d.select("jobs.*")
            .next_back()
            .map(|(p, _)| p.to_string())
            .as_deref(),
        Some("jobs.lint")
    );
}

#[test]
fn get_mut_and_select_mut_change_values_in_place() {
    let mut d = doc();
    d.get_mut("jobs.test.runs-on").unwrap().set("ubuntu-26.04");
    for (_, uses) in d.select_mut("jobs.*.steps[*].uses") {
        uses.set("actions/checkout@v5");
    }
    let written = d.to_string();
    assert_eq!(
        written,
        WORKFLOW
            .replace("ubuntu-24.04   # pinned", "ubuntu-26.04   # pinned")
            .replace("checkout@v4", "checkout@v5")
    );
    assert!(d.get_mut("jobs.deploy").is_none());
    assert!(d.select_mut("a..b").is_empty());
}

#[test]
fn set_keeps_the_entry_comments_anchor_and_quoting() {
    let mut d = Document::parse(
        "\
# about a
a: 'one'   # trailing
b: &anchor 1
c: [x, y]
d: |
  text
",
    )
    .unwrap();
    d.set("a", "two").unwrap();
    d.set("b", 2).unwrap();
    d.set("c", Elem::from_iter(["z"])).unwrap();
    d.set("d", "line").unwrap();
    assert_eq!(
        d.to_string(),
        "\
# about a
a: 'two'   # trailing
b: &anchor 2
c: [z]
d: line
"
    );
    // A value's own presentation wins.
    d.set(
        "a",
        Elem::from("three")
            .with_trailing_comment("new")
            .prefer_quoted(),
    )
    .unwrap();
    assert!(
        d.to_string().starts_with("# about a\na: \"three\" # new\n"),
        "{d}"
    );
}

// ---------------------------------------------------------------------
// Writing
// ---------------------------------------------------------------------

#[test]
fn set_insert_and_remove_take_string_paths() {
    let mut d = doc();
    d.set("jobs.test.timeout-minutes", 45).unwrap();
    d.set("jobs.test.env.CI", true).unwrap();
    d.set("jobs.test.steps[1].run", "cargo test --locked")
        .unwrap();
    assert!(d.insert("jobs.lint.timeout-minutes", 10).unwrap());
    assert!(!d.insert("jobs.lint.runs-on", "other").unwrap());
    assert!(d.remove("env.200").unwrap());
    assert!(!d.remove("env.200").unwrap());
    assert!(d.remove("jobs.test.steps[0]").unwrap());
    assert!(!d.remove("jobs.test.steps[5]").unwrap());
    assert!(!d.remove("jobs.deploy.steps").unwrap());
    assert_eq!(d.get_as::<u32>("jobs.test.timeout-minutes").unwrap(), 45);
    assert!(d.get_as::<bool>("jobs.test.env.CI").unwrap());
    assert_eq!(
        d.get_as::<&str>("jobs.test.steps[0].run").unwrap(),
        "cargo test --locked"
    );
    assert_eq!(d.get_as::<u32>("jobs.lint.timeout-minutes").unwrap(), 10);
    assert_eq!(d.get_as::<&str>("jobs.lint.runs-on").unwrap(), "macos-15");
    assert_eq!(
        d.to_string(),
        "\
# CI
name: CI
on:
  push:
    branches: [main]
env:
  RUST_LOG: info
  '1.0': quoted
jobs:
  test:
    runs-on: ubuntu-24.04   # pinned
    timeout-minutes: 45
    steps:
      - run: cargo test --locked
    env:
      CI: true
  lint:
    runs-on: macos-15
    steps:
      - uses: actions/checkout@v4
    timeout-minutes: 10
"
    );
}

#[test]
fn set_makes_missing_mappings_and_fills_nulls() {
    let mut d = Document::parse("a:\nb: 1\n").unwrap();
    d.set("a.x.y", 1).unwrap();
    d.set("c.d", "new").unwrap();
    assert_eq!(d.to_string(), "a:\n  x:\n    y: 1\nb: 1\nc:\n  d: new\n");
    // The root of an empty document becomes a mapping too.
    let mut d = Document::parse("").unwrap();
    d.set("name", "demo").unwrap();
    assert_eq!(d.to_string(), "name: demo\n");
    // The empty path replaces the root.
    d.set("", Elem::from_iter([1, 2])).unwrap();
    assert_eq!(d.to_string(), "- 1\n- 2\n");
}

#[test]
fn failed_edits_change_nothing() {
    let mut d = doc();
    for (path, kind) in [
        ("name.first", ErrorKind::Type),
        ("jobs.test.steps[9].run", ErrorKind::NotFound),
        ("jobs.test.steps[9]", ErrorKind::NotFound),
        ("jobs.deploy.steps[0]", ErrorKind::NotFound),
        ("jobs[0]", ErrorKind::Type),
        ("a..b", ErrorKind::Path),
    ] {
        let err = d.set(path, 1).unwrap_err();
        assert_eq!(err.kind(), kind, "{path}: {err}");
        assert_eq!(d.to_string(), WORKFLOW, "{path}");
    }
    let err = d.remove("").unwrap_err();
    assert_eq!(err.kind(), ErrorKind::Path);
    let err = d.set("jobs.test.steps[9].run", 1).unwrap_err();
    assert_eq!(
        err.to_string(),
        "`jobs.test.steps`: no item 9 (it has 2) at line 15, column 7"
    );
    let err = d.set("jobs.deploy.steps[0]", 1).unwrap_err();
    assert_eq!(
        err.to_string(),
        "`jobs.deploy.steps`: not set, so there is no item 0"
    );
}

#[test]
fn wildcard_writes_change_every_match() {
    let mut d = doc();
    d.set("jobs.*.runs-on", "ubuntu-26.04").unwrap();
    // After the last `*`, a path may lead to new values.
    d.set("jobs.*.permissions.contents", "read").unwrap();
    assert_eq!(texts(d.select("jobs.*.runs-on")).len(), 2);
    assert_eq!(
        texts(d.select("jobs.*.permissions.contents")),
        [
            "jobs.test.permissions.contents = read",
            "jobs.lint.permissions.contents = read"
        ]
    );
    assert!(d.remove("jobs.*.steps[0]").unwrap());
    assert_eq!(d.select("jobs.*.steps[*]").count(), 1);
    // Removing every item of a sequence: later items first.
    let mut d = Document::parse("l: [a, b, c]\n").unwrap();
    assert!(d.remove("l[*]").unwrap());
    assert_eq!(d.to_string(), "l: []\n");
    assert!(!d.remove("l[*]").unwrap());
}

#[test]
fn wildcard_writes_are_all_or_nothing() {
    let text = "a:\n  x: {k: 1}\n  y: 2\n  z: {k: 3}\n";
    let mut d = Document::parse(text).unwrap();
    let err = d.set("a.*.k", 0).unwrap_err();
    assert_eq!(err.kind(), ErrorKind::Type);
    assert_eq!(
        err.to_string(),
        "`a.y`: expected a mapping (for the key `k`), found an integer at line 3, column 6"
    );
    assert_eq!(d.to_string(), text);
    let err = d.edit_array("a.*", |items| items.clear()).unwrap_err();
    assert_eq!(err.kind(), ErrorKind::Type);
    assert_eq!(d.to_string(), text);
}

#[test]
fn edit_array_changes_a_sequence_as_a_list() {
    let mut d = Document::parse("args:\n  - --port   # the port\n  - \"8080\"\nnone:\n").unwrap();
    assert!(
        d.edit_array("args", |a| a.push(Elem::from("--verbose")))
            .unwrap()
    );
    assert!(!d.edit_array("args", |_| {}).unwrap());
    // A missing or null value becomes a sequence when items are added.
    assert!(d.edit_array("none", |a| a.push(Elem::from(1))).unwrap());
    assert!(d.edit_array("more", |a| a.push(Elem::from(2))).unwrap());
    assert!(!d.edit_array("empty", |_| {}).unwrap());
    assert_eq!(
        d.to_string(),
        "args:\n  - --port   # the port\n  - \"8080\"\n  - --verbose\nnone:\n  - 1\nmore:\n  - 2\n"
    );
    let err = d.edit_array("args[0]", |a| a.clear()).unwrap_err();
    assert_eq!(
        err.to_string(),
        "`args[0]`: expected a sequence, found a string at line 2, column 5"
    );
}

#[test]
fn edit_string_set_sorts_dedups_and_keeps_comments() {
    let mut d =
        Document::parse("tags:\n  - web   # public\n  - api\n  - web\nn: [x, 1]\n").unwrap();
    assert!(d.edit_string_set("tags", |t| t.push("db".into())).unwrap());
    assert_eq!(
        d.to_string(),
        "tags:\n  - api\n  - db\n  - web   # public\nn: [x, 1]\n"
    );
    assert!(!d.edit_string_set("tags", |t| t.push("api".into())).unwrap());
    // Items that aren't strings are an error, before anything changes.
    let err = d.edit_string_set("n", |t| t.push("y".into())).unwrap_err();
    assert_eq!(err.kind(), ErrorKind::Type);
    assert_eq!(
        err.to_string(),
        "`n[1]`: expected a string, found an integer at line 5, column 8"
    );
    assert!(d.to_string().ends_with("n: [x, 1]\n"));
}

#[test]
fn mappings_look_keys_up_and_keep_order() {
    let mut m = Mapping::new();
    m.set("b", 1);
    m.set("a", 2);
    m.set("b", Elem::from(3).with_trailing_comment("new"));
    assert_eq!(m.len(), 2);
    assert_eq!(m.get("b").unwrap().meta().trailing_comment(), Some("new"));
    m.get_mut("b")
        .unwrap()
        .meta_mut()
        .set_trailing_comment(None);
    assert_eq!(m.get("b").and_then(|v| v.as_i64()), Some(3));
    assert!(!m.insert("a", 9));
    assert!(m.insert("c", 4));
    m.push("a", 5);
    assert_eq!(
        m.get("a").and_then(|v| v.as_i64()),
        Some(5),
        "the last entry counts"
    );
    assert_eq!(m.remove("a").and_then(|e| e.as_i64()), Some(5));
    assert_eq!(m.get("a").and_then(|v| v.as_i64()), Some(2));
    m.insert_at(0, "first", true);
    assert_eq!(
        m.keys().map(ToString::to_string).collect::<Vec<_>>(),
        ["first", "b", "a", "c"]
    );
    m.retain(|k, _| k != "c");
    let (k, v) = m.remove_at(0);
    assert_eq!((k, v.as_bool()), (MapKey::new("first"), Some(true)));
    assert_eq!(Elem::from(m.clone()).to_string(), "{b: 3, a: 2}");
    let from_iter: Mapping = [("b", 3), ("a", 2)].into_iter().collect();
    assert_eq!(from_iter.values().filter_map(Elem::as_i64).sum::<i64>(), 5);
    // Scalar keys match by text; null keys by any null spelling.
    let d = Document::parse("200: ok\n~: nothing\ntrue: yes\n").unwrap();
    let m = d.root().as_map().unwrap();
    assert_eq!(m.get("200").and_then(|v| v.as_str()), Some("ok"));
    assert_eq!(m.get("null").and_then(|v| v.as_str()), Some("nothing"));
    assert_eq!(m.get("true").and_then(|v| v.as_str()), Some("yes"));
}

// ---------------------------------------------------------------------
// Streams
// ---------------------------------------------------------------------

#[test]
fn a_document_is_one_document() {
    let err = Document::parse("a: 1\n---\nb: 2\n").unwrap_err();
    assert_eq!(err.kind(), ErrorKind::MultipleDocuments);
    assert_eq!((err.line(), err.column()), (Some(2), Some(1)));
    assert_eq!(
        err.to_string(),
        "the text holds 2 documents, not one: read it as a Stream at line 2, column 1"
    );
    // One document, with markers, is fine.
    let d = Document::parse("--- a\n...\n").unwrap();
    assert!(d.explicit_start() && d.explicit_end());
    let d: Document = "a: 1".parse().unwrap();
    assert_eq!(d.get_as::<i32>("a").unwrap(), 1);
}

#[test]
fn a_stream_keeps_the_documents_it_does_not_change() {
    let text = "# one\na: 1   # a\n---\n# two\nb: [x,   y]\n...\n---\nc: 3\n";
    let mut s = Stream::parse(text).unwrap();
    assert_eq!(s.len(), 3);
    s[1].set("b", Elem::from_iter(["z"])).unwrap();
    assert_eq!(s.to_string(), text.replace("[x,   y]", "[z]"));
    assert_eq!(s.to_string_preserving().unwrap(), s.to_string());
    let removed = s.remove(0);
    assert_eq!(removed.get_as::<u8>("a").unwrap(), 1);
    s.retain(|d| d.contains("c"));
    assert_eq!(s.len(), 1);
    s.push(Document::new(Elem::from(true)));
    // `c: 3` keeps the `---` it was written with.
    assert_eq!(s.to_string(), "---\nc: 3\n--- true\n");
    let s: Stream = vec![Document::new(Elem::from(1)), Document::new(Elem::from(2))].into();
    assert_eq!(s.to_string(), "1\n--- 2\n");
    assert_eq!(
        s.iter().map(|d| d.root().as_i64()).collect::<Vec<_>>(),
        [Some(1), Some(2)]
    );
    assert_eq!(Stream::parse("").unwrap().len(), 0);
}

#[test]
fn read_remembers_the_file_for_errors() {
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"));
    let path = dir.join("paths_read.yaml");
    std::fs::write(&path, "name: demo\nport: x\n").unwrap();
    let d = Document::read(&path).unwrap();
    assert_eq!(d.file(), Some(path.as_path()));
    let err = d.get_as::<u16>("port").unwrap_err();
    assert_eq!(err.file(), Some(path.as_path()));
    assert_eq!(
        err.to_string(),
        format!(
            "{}:2:7: `port`: expected an integer, found a string",
            path.display()
        )
    );
    std::fs::write(&path, "a: [1\n").unwrap();
    let err = Document::read(&path).unwrap_err();
    assert_eq!(err.kind(), ErrorKind::Syntax);
    assert_eq!(
        err.to_string(),
        format!(
            "{}:1:4: this `[` is never closed (no `]` after it)",
            path.display()
        )
    );
    let missing = dir.join("paths_missing.yaml");
    let err = Stream::read(&missing).unwrap_err();
    assert_eq!(err.kind(), ErrorKind::Io);
    assert!(std::error::Error::source(&err).is_some());
    assert_eq!(err.file(), Some(missing.as_path()));
}

// ---------------------------------------------------------------------
// Numbers
// ---------------------------------------------------------------------

/// The value `f` reads back as after writing it into a document.
fn float_back(f: f64) -> (f64, &'static str) {
    let text = Document::new(Elem::from(f)).to_string();
    let d = Document::parse(&text).unwrap();
    (d.root().as_f64().unwrap(), d.root().type_name())
}

#[test]
fn floats_write_as_text_that_reads_back_as_the_same_float() {
    for f in [
        1.0,
        -0.0,
        0.1,
        1e16,
        1e-7,
        123456789.125,
        f64::MAX,
        f64::MIN_POSITIVE,
        5e-324,
        f64::EPSILON,
        f64::INFINITY,
        f64::NEG_INFINITY,
    ] {
        let (back, kind) = float_back(f);
        assert_eq!(back.to_bits(), f.to_bits(), "{f:?} reads back as {back:?}");
        assert_eq!(kind, "float", "{f:?}");
    }
    let (back, kind) = float_back(f64::NAN);
    assert!(back.is_nan() && kind == "float");
    assert_eq!(Node::float(1.0).to_string(), "1.0");
    assert_eq!(Node::float(-0.0).to_string(), "-0.0");
    assert_eq!(Node::float(f64::INFINITY).to_string(), ".inf");
    assert_eq!(Node::float(f64::NAN).to_string(), ".nan");
    // Random bit patterns (xorshift, so the test is the same every run).
    let mut rng = XorShift64(0x9E37_79B9_7F4A_7C15);
    for _ in 0..10_000 {
        let x = rng.next_u64();
        let f = f64::from_bits(x);
        let (back, kind) = float_back(f);
        assert_eq!(kind, "float", "{f:?}");
        assert!(
            back.to_bits() == f.to_bits() || (f.is_nan() && back.is_nan()),
            "{f:?} reads back as {back:?}"
        );
    }
    // f32 too.
    let back = Document::parse(&Document::new(Elem::from(0.1f32)).to_string()).unwrap();
    assert_eq!(back.get_as::<f32>("").unwrap(), 0.1f32);
}

#[test]
fn integers_write_exactly() {
    for (e, text) in [
        (Elem::from(i64::MIN), "-9223372036854775808"),
        (Elem::from(u64::MAX), "18446744073709551615"),
        (
            Elem::from(i128::MIN),
            "-170141183460469231731687303715884105728",
        ),
        (
            Elem::from(u128::MAX),
            "340282366920938463463374607431768211455",
        ),
        (Elem::from(0u8), "0"),
        (Elem::int(-42), "-42"),
    ] {
        assert_eq!(e.to_string(), text);
        assert_eq!(e.type_name(), "integer", "{text}");
        let d = Document::parse(&Document::new(e.clone()).to_string()).unwrap();
        assert_eq!(d.root().node(), e.node());
    }
    assert_eq!(
        Document::parse("n: 18446744073709551615\n")
            .unwrap()
            .get_as::<u64>("n")
            .unwrap(),
        u64::MAX
    );
    assert_eq!(Elem::from(u128::MAX).as_u64(), None);
}

// ---------------------------------------------------------------------
// The tree's types
// ---------------------------------------------------------------------

#[test]
fn equality_ignores_where_a_node_was() {
    let a = Document::parse("k: v\n").unwrap();
    let b = Document::parse("\n\nk: v\n").unwrap();
    assert_ne!(a.get("k").unwrap().span(), b.get("k").unwrap().span());
    assert_eq!(a.root().elem(), b.root().elem());
    assert_eq!(a.get("k").unwrap().span(), Some(3..4));
    assert_eq!(Elem::from("v").span(), None);
    // Presentation counts: a quoted string isn't a plain one.
    let c = Document::parse("k: 'v'\n").unwrap();
    assert_ne!(a.root().elem(), c.root().elem());
    assert_eq!(a.get("k").unwrap().node(), c.get("k").unwrap().node());
}

#[test]
fn values_display_as_flow_yaml() {
    let d = Document::parse(
        "\
m:
  name: web
  ports: [80, 443]
  'on': true
  quoted: 'true'
  empty: ~
  anchored: &a {x: 1}
  alias: *a
",
    )
    .unwrap();
    assert_eq!(
        d.get("m").unwrap().to_string(),
        "{name: web, ports: [80, 443], 'on': true, quoted: 'true', empty: ~, anchored: &a {x: 1}, alias: *a}"
    );
    assert_eq!(Node::string("true").to_string(), "\"true\"");
    assert_eq!(Node::string("a: b").to_string(), "\"a: b\"");
    assert_eq!(Node::string("web").to_string(), "web");
    assert_eq!(Node::null().to_string(), "null");
    assert_eq!(Scalar::Bool(false).to_string(), "false");
    assert_eq!(Elem::from(Mapping::new()).to_string(), "{}");
    assert_eq!(Elem::from(Vec::<Elem>::new()).to_string(), "[]");
    assert_eq!(
        Elem::from(vec!["--port", "80"]).to_string(),
        "[--port, \"80\"]"
    );
}

#[test]
fn elements_build_with_presentation() {
    let e = Elem::from("x")
        .with_anchor("a")
        .with_tag("!!str")
        .with_trailing_comment("t")
        .with_leading_comment("one")
        .with_leading_comment("two")
        .prefer_quoted();
    assert_eq!(e.meta().anchor(), Some("a"));
    assert_eq!(e.meta().tag(), Some("!!str"));
    assert_eq!(e.meta().trailing_comment(), Some("t"));
    assert_eq!(e.meta().leading_comments(), ["one", "two"]);
    assert_eq!(e.meta().style(), Some(Style::DoubleQuoted));
    let mut root = Mapping::new();
    root.set("k", e);
    assert_eq!(
        Document::new(root).to_string(),
        "# one\n# two\nk: !!str &a \"x\" # t\n"
    );
    let mut e = Elem::from(1);
    e.meta_mut().set_trailing_comment(Some("n".into()));
    e.meta_mut().set_anchor(Some("n".into()));
    *e.node_mut() = Node::int(2);
    assert_eq!(Document::new(e).to_string(), "&n 2 # n\n");
    assert_eq!(Elem::from(None::<i32>).node(), &Node::null());
    assert_eq!(Elem::from(Some("s")).as_str(), Some("s"));
}

#[test]
fn trees_too_deep_for_the_emitter_are_written_without_recursion() {
    // Deeper than the emitter goes (512), but not so deep that the test's
    // own clones and drops (which recurse) run out of stack.
    let mut deep = Elem::from(1);
    for _ in 0..600 {
        deep = Elem::from(vec![deep]);
    }
    let mut doc = Document::parse("a: 1\n").unwrap();
    doc.set("a", deep.clone()).unwrap();
    let text = doc.to_string();
    assert!(
        text.starts_with("{\"a\": [[[[") && text.ends_with("]]]]}\n"),
        "{text:.40}"
    );
    assert_eq!(
        doc.to_string_preserving().unwrap_err().kind(),
        ErrorKind::Depth
    );
    let mut stream = Stream::parse("a: 1\n---\nb: 2\n").unwrap();
    stream[1].set("b", deep).unwrap();
    let text = stream.to_string();
    assert!(text.starts_with("a: 1\n---\n{\"b\": [[[["), "{text:.40}");
    assert_eq!(
        stream.to_string_preserving().unwrap_err().kind(),
        ErrorKind::Depth
    );
}

#[test]
fn every_type_is_send_sync_and_errors_clone() {
    fn send_sync<T: Send + Sync>() {}
    send_sync::<Document>();
    send_sync::<Stream>();
    send_sync::<Elem>();
    send_sync::<forgo_lib_yaml::Error>();
    let err = Document::parse("a: [").unwrap_err();
    assert_eq!(err.clone(), err);
    // A document is read from several threads at once.
    let d = doc();
    std::thread::scope(|s| {
        for _ in 0..4 {
            s.spawn(|| assert_eq!(d.select("jobs.*.runs-on").count(), 2));
        }
    });
}
