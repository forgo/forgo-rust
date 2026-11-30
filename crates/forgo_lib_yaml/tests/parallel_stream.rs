//! A stream parsed on several threads is the stream parsed on one: the
//! same documents, spans, ranges, footers and flags, the same text written
//! back (before and after an edit), and the same errors.

use forgo_lib_yaml::{ParseOptions, Stream};
use std::fmt::Write as _;
use std::path::Path;

/// Parse `text` both ways and compare everything.
fn same(name: &str, text: &str) {
    let seq = Stream::parse(text);
    let options = ParseOptions::default().with_threads(4).parallel_from(0);
    let par = Stream::parse_with(text, &options);
    match (seq, par) {
        (Ok(seq), Ok(par)) => {
            // `Debug` shows every span and each document's range.
            assert_eq!(
                format!("{seq:?}"),
                format!("{par:?}"),
                "{name}: the documents differ"
            );
            assert_eq!(
                seq.to_string(),
                par.to_string(),
                "{name}: written back differently"
            );
            assert_eq!(par.to_string(), text, "{name}: not written back as it was");
            // An edit to the last document keeps the others' text.
            if let (Some(a), Some(b)) = (edited(seq), edited(par)) {
                assert_eq!(a, b, "{name}: written differently after an edit");
            }
        }
        (Err(a), Err(b)) => assert_eq!(a, b, "{name}: different errors"),
        (a, b) => panic!("{name}: one way fails: {:?} vs {:?}", a.err(), b.err()),
    }
}

fn edited(mut s: Stream) -> Option<String> {
    let last = s.last_mut()?;
    last.root().as_map()?;
    last.set("x-edited", true).ok()?;
    Some(s.to_string())
}

fn deployments(n: usize, crlf: bool) -> String {
    let mut s = String::new();
    for i in 0..n {
        let _ = write!(
            s,
            "---\n# Deployment {i}\napiVersion: apps/v1\nkind: Deployment\nmetadata:\n  name: svc-{i}\n  labels: {{app: svc-{i}}}\nspec:\n  replicas: {}\n  template:\n    spec:\n      containers:\n        - name: app\n          image: registry/svc-{i}:1.{i}\n          args: [\"--port\", \"8080\"]\n          script: |\n            echo {i}\n\n",
            i % 5
        );
    }
    if crlf { s.replace('\n', "\r\n") } else { s }
}

fn workflows(n: usize) -> String {
    let mut s = String::new();
    for i in 0..n {
        let _ = write!(
            s,
            "name: CI {i}\ndefaults: &defaults\n  runs-on: ubuntu-latest\njobs:\n  build:\n    <<: *defaults\n    steps:\n      - run: >\n          make {i}\n...\n%YAML 1.2\n---\nmore: {i}\n---\n"
        );
    }
    s
}

#[test]
fn generated_streams() {
    same("deployments", &deployments(400, false));
    same("deployments, CRLF", &deployments(200, true));
    same("workflows", &workflows(300));
    // A stream that only one cut can't start.
    same("one document", "a: 1\nb: [1, 2]\n");
    same("empty", "");
}

#[test]
fn edge_cases_at_the_markers() {
    for (name, text) in [
        (
            "keep chomping before a marker",
            "a: |+\n  x\n\n---\nb: |+\n  y\n\n\n---\nc\n",
        ),
        ("strip chomping", "a: |-\n  x\n---\nb: >-\n  y\n---\nc\n"),
        ("marker glued to a comment", "a\n---# no\nb\n---\nc\n"),
        ("four dashes", "a\n----\nb\n---\nc\n"),
        ("tab after the marker", "a\n---\tb\n---\nc\n"),
        ("BOM before a marker", "a\n\u{FEFF}---\nb\n---\nc\n"),
        (
            "comment above a marker",
            "a: 1\n# about b\n---\nb: 2\n---\nc\n",
        ),
        (
            "directive above a marker",
            "a\n...\n%YAML 1.2\n---\nb\n---\nc\n",
        ),
        ("blank lines above a marker", "a\n\n\n---\nb\n\n---\nc\n"),
        ("a scalar across a marker", "a: \"x\n---\ny\"\n---\nb\n"),
        ("a plain scalar across a marker", "a: x\n  y\n---\nb\n"),
        ("a lone CR", "a\r---\nb\n---\nc\n"),
        ("anchors per document", "a: &x 1\n---\nb: *x\n---\nc\n"),
        ("explicit ends", "a\n...\n---\nb\n...\n---\nc\n...\n"),
        ("no final line break", "a\n---\nb\n---\nc"),
    ] {
        same(name, text);
    }
}

#[test]
fn the_suite_joined() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/yaml-test-suite-data");
    let Ok(entries) = std::fs::read_dir(&root) else {
        assert!(
            std::env::var_os("YAML_TEST_SUITE_REQUIRED").is_none(),
            "the yaml-test-suite data is missing: run scripts/fetch-yaml-test-suite.sh"
        );
        return;
    };
    let mut cases: Vec<(String, String)> = Vec::new();
    for e in entries.filter_map(Result::ok) {
        let mut dirs = vec![e.path()];
        if !e.path().join("in.yaml").exists() {
            dirs = std::fs::read_dir(e.path())
                .map(|d| d.filter_map(Result::ok).map(|s| s.path()).collect())
                .unwrap_or_default();
        }
        for d in dirs {
            if d.join("error").exists() {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(d.join("in.yaml")) else {
                continue;
            };
            cases.push((d.display().to_string(), text));
        }
    }
    cases.sort();
    // Each case alone, and every case joined by each separator: when the
    // joined stream is invalid, both ways must fail alike.
    for (name, text) in &cases {
        same(name, text);
    }
    for sep in ["---\n", "\n---\n", "...\n---\n", "\n...\n"] {
        let mut joined = String::new();
        for (_, text) in &cases {
            joined.push_str(text);
            if !text.ends_with('\n') {
                joined.push('\n');
            }
            joined.push_str(sep);
        }
        same(&format!("the suite joined by {sep:?}"), &joined);
    }
}
