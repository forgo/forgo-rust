//! Robustness: inputs derived from every JSONTestSuite case, and from a
//! few documents of our own, by truncation and one-character edits, each
//! parsed as JSON and as JSONC. None may panic or hang; every input that
//! parses must write compact JSON that parses back to an equal document;
//! every error must point into the text.

use forgo_lib_json::{Document, ErrorKind, ParseOptions, Value};
use std::path::Path;

/// Documents of our own, so the corpus is never empty.
const OWN: &[&str] = &[
    r#"{"name": "demo", "version": "1.0.0", "scripts": {"build": "tsc -p .", "test": "vitest"}, "files": ["dist", "src"], "private": true, "workspaces": null}"#,
    "{\n  \"compilerOptions\": {\n    \"target\": \"ES2022\",\n    \"paths\": {\"@/*\": [\"./src/*\"]},\n    \"strict\": true\n  }\n}\n",
    r#"[{"id": 1, "tags": ["a", "b"], "score": -12.5e-3}, {"id": 18446744073709551616, "note": "tab\there \"quoted\" é😀"}]"#,
    "{\n  // c\n  \"a\": [1, /* two */ 2,], /* x */\n  \"b\": \"//not a comment\",\n}\n",
];

fn corpus() -> Vec<Vec<u8>> {
    let mut out: Vec<Vec<u8>> = OWN.iter().map(|s| s.as_bytes().to_vec()).collect();
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/json-test-suite-data/test_parsing");
    let Ok(entries) = std::fs::read_dir(&dir) else {
        assert!(
            std::env::var("JSON_TEST_SUITE_REQUIRED").as_deref() != Ok("1"),
            "JSONTestSuite is missing; run scripts/fetch-json-test-suite.sh"
        );
        eprintln!(
            "JSONTestSuite missing (scripts/fetch-json-test-suite.sh): our own documents only"
        );
        return out;
    };
    let mut names: Vec<_> = entries.map(|e| e.unwrap().path()).collect();
    names.sort();
    for name in names {
        let bytes = std::fs::read(&name).unwrap();
        // The deep-nesting cases are 100 KB of brackets: the deep-nesting
        // test covers them.
        if bytes.len() <= 4096 {
            out.push(bytes);
        }
    }
    out
}

const EDITS: &[&[u8]] = &[
    b"\"",
    b"\\",
    b"\\u",
    b"\\uD800",
    b"\\uDC00",
    b"{",
    b"}",
    b"[",
    b"]",
    b",",
    b":",
    b" ",
    b"\n",
    b"\r",
    b"\t",
    b"0",
    b"1",
    b"-",
    b"+",
    b".",
    b"e",
    b"E",
    b"t",
    b"n",
    b"/",
    b"//",
    b"/*",
    b"*/",
    b"\x00",
    b"\x1f",
    b"\x7f",
    b"\xc3\xa9",
    b"\xff",
    b"\xed\xa0\x80",
    b"\xef\xbb\xbf",
];

struct Stats {
    inputs: usize,
    parsed: usize,
    slowest: std::time::Duration,
}

fn check(bytes: &[u8], stats: &mut Stats) {
    check_with(bytes, &ParseOptions::default(), stats);
    check_with(bytes, &ParseOptions::jsonc(), stats);
}

fn check_with(bytes: &[u8], options: &ParseOptions, stats: &mut Stats) {
    stats.inputs += 1;
    let start = std::time::Instant::now();
    let parsed = Document::from_slice_with(bytes, options);
    stats.slowest = stats.slowest.max(start.elapsed());
    let doc = match parsed {
        Ok(doc) => doc,
        Err(e) => {
            let offset = e.offset().expect("parse errors have a position");
            assert!(offset <= bytes.len(), "{e}");
            assert!(e.line().unwrap() >= 1 && e.column().unwrap() >= 1);
            assert!(e.path().is_none(), "{e}");
            return;
        }
    };
    stats.parsed += 1;
    let out = doc.root().to_string();
    let back = Document::parse(&out).unwrap_or_else(|e| {
        panic!(
            "{}\nwrites unparsable {out:?}: {e}",
            String::from_utf8_lossy(bytes)
        )
    });
    assert!(
        back == doc && back.root().to_string() == out,
        "{}\nwrites {out:?}, which reads back differently",
        String::from_utf8_lossy(bytes)
    );
    // Every path `select` gives leads to a value (a repeated key's
    // leads to its last), and selects just that one.
    for (path, _) in doc.select("*") {
        let value = doc.get(&path).expect("a selected path leads somewhere");
        let again: Vec<Value> = doc.select(&path).map(|(_, v)| v).collect();
        assert_eq!(again, [value], "{path}");
    }
}

#[test]
fn mutated_inputs_never_panic_and_round_trip() {
    let corpus = corpus();
    let mut stats = Stats {
        inputs: 0,
        parsed: 0,
        slowest: std::time::Duration::ZERO,
    };
    for case in &corpus {
        check(case, &mut stats);
        // Every truncation.
        for end in 0..case.len() {
            check(&case[..end], &mut stats);
        }
        // At up to 64 positions (every one, in most cases): a deletion,
        // and every edit both replacing the byte there and inserted
        // before it.
        let step = case.len().div_ceil(64).max(1);
        for i in (0..case.len()).step_by(step) {
            let mut deleted = case.clone();
            deleted.remove(i);
            check(&deleted, &mut stats);
            for e in EDITS {
                let mut replaced = case.clone();
                replaced.splice(i..i + 1, e.iter().copied());
                check(&replaced, &mut stats);
                let mut inserted = case.clone();
                inserted.splice(i..i, e.iter().copied());
                check(&inserted, &mut stats);
            }
        }
    }
    println!(
        "robustness: {} inputs, {} parsed and round-tripped; slowest parse {:?}",
        stats.inputs, stats.parsed, stats.slowest
    );
    let required = std::env::var("JSON_TEST_SUITE_REQUIRED").as_deref() == Ok("1");
    assert!(
        stats.inputs > if required { 150_000 } else { 5_000 },
        "{}",
        stats.inputs
    );
    // Linear time: no input of these sizes takes long.
    assert!(stats.slowest.as_millis() < 250, "{:?}", stats.slowest);
}

#[test]
fn deep_nesting_is_an_error() {
    for (open, close) in [("[", "]"), ("{\"a\":", "}")] {
        let deep = format!("{}1{}", open.repeat(100_000), close.repeat(100_000));
        let err = Document::parse(&deep).unwrap_err();
        assert_eq!(err.kind(), ErrorKind::Depth, "{open}");
        // Unclosed, too.
        let err = Document::parse(&open.repeat(100_000)).unwrap_err();
        assert_eq!(err.kind(), ErrorKind::Depth, "{open}");
    }
    let ok = format!("{}1{}", "[".repeat(512), "]".repeat(512));
    assert!(Document::parse(&ok).is_ok());
    let limited = ParseOptions::default().with_max_depth(8);
    let nine = format!("{}1{}", "[".repeat(9), "]".repeat(9));
    assert_eq!(
        Document::parse_with(&nine, &limited).unwrap_err().kind(),
        ErrorKind::Depth
    );
}
