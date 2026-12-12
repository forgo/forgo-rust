//! JSONTestSuite (<https://github.com/nst/JSONTestSuite>), at the commit
//! pinned in `scripts/fetch-json-test-suite.sh`: every case of its
//! `test_parsing/` directory.
//!
//! - **`y_`** (must be accepted): the document parses; its compact output
//!   parses back to an equal document; and forgo_lib_yaml (JSON is YAML
//!   1.2), a separate parser, reads the same values from the text, except
//!   for the cases listed in [`YAML_DIFFERS`].
//! - **`n_`** (must be rejected): the document is rejected.
//! - **`i_`** (either): the outcome is the one listed in [`I_ACCEPTED`],
//!   so a change is noticed (COMPLIANCE.md explains each).
//!
//! Without the suite the tests are skipped, unless
//! `JSON_TEST_SUITE_REQUIRED=1` (as in CI), when they fail.

use forgo_lib_json::{Document, Value};
use std::path::{Path, PathBuf};

/// The `i_` cases this crate accepts; it rejects the rest.
const I_ACCEPTED: &[&str] = &[
    "i_number_double_huge_neg_exp.json",
    "i_number_huge_exp.json",
    "i_number_neg_int_huge_exp.json",
    "i_number_pos_double_huge_exp.json",
    "i_number_real_neg_overflow.json",
    "i_number_real_pos_overflow.json",
    "i_number_real_underflow.json",
    "i_number_too_big_neg_int.json",
    "i_number_too_big_pos_int.json",
    "i_number_very_big_negative_int.json",
    "i_structure_500_nested_arrays.json",
    "i_structure_UTF-8_BOM_empty_object.json",
];

/// The `y_` cases forgo_lib_yaml doesn't read as JSON does, and why.
const YAML_DIFFERS: &[(&str, &str)] = &[];

fn data_dir() -> Option<PathBuf> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/json-test-suite-data/test_parsing");
    if dir.is_dir() {
        return Some(dir);
    }
    assert!(
        std::env::var("JSON_TEST_SUITE_REQUIRED").as_deref() != Ok("1"),
        "{} is missing; run scripts/fetch-json-test-suite.sh",
        dir.display()
    );
    eprintln!("skipped: no JSONTestSuite data (scripts/fetch-json-test-suite.sh)");
    None
}

/// The cases whose names start with `prefix`, sorted, with their bytes.
fn cases(dir: &Path, prefix: &str) -> Vec<(String, Vec<u8>)> {
    let mut out: Vec<(String, Vec<u8>)> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .filter(|name| name.starts_with(prefix) && name.ends_with(".json"))
        .map(|name| {
            let bytes = std::fs::read(dir.join(&name)).unwrap();
            (name, bytes)
        })
        .collect();
    out.sort();
    out
}

#[test]
fn accepts_every_y_case() {
    let Some(dir) = data_dir() else { return };
    let cases = cases(&dir, "y_");
    assert_eq!(cases.len(), 95);
    let mut failures = Vec::new();
    for (name, bytes) in &cases {
        let doc = match Document::from_slice(bytes) {
            Ok(doc) => doc,
            Err(e) => {
                failures.push(format!("{name}: rejected: {e}"));
                continue;
            }
        };
        let out = doc.root().to_string();
        match Document::parse(&out) {
            Ok(again) if again == doc && again.root().to_string() == out => {}
            Ok(_) => failures.push(format!("{name}: {out} reads back differently")),
            Err(e) => failures.push(format!("{name}: {out} doesn't parse: {e}")),
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn rejects_every_n_case() {
    let Some(dir) = data_dir() else { return };
    let cases = cases(&dir, "n_");
    assert_eq!(cases.len(), 188);
    let accepted: Vec<&str> = cases
        .iter()
        .filter(|(_, bytes)| Document::from_slice(bytes).is_ok())
        .map(|(name, _)| name.as_str())
        .collect();
    assert!(accepted.is_empty(), "accepted: {accepted:#?}");
}

#[test]
fn i_cases_are_as_documented() {
    let Some(dir) = data_dir() else { return };
    let cases = cases(&dir, "i_");
    assert_eq!(cases.len(), 35);
    let accepted: Vec<&str> = cases
        .iter()
        .filter(|(_, bytes)| Document::from_slice(bytes).is_ok())
        .map(|(name, _)| name.as_str())
        .collect();
    assert_eq!(accepted, I_ACCEPTED);
}

#[test]
fn yaml_reads_the_same_values() {
    let Some(dir) = data_dir() else { return };
    let mut failures = Vec::new();
    for (name, bytes) in cases(&dir, "y_") {
        let differs = YAML_DIFFERS.iter().any(|(n, _)| *n == name);
        let doc = Document::from_slice(&bytes).unwrap();
        let text = doc.source().trim_start_matches('\u{feff}');
        let same = match forgo_lib_yaml::Document::parse(text) {
            Ok(yaml) => compare("", doc.root(), yaml.root().elem()),
            Err(e) => Err(format!("YAML rejects it: {e}")),
        };
        match (same, differs) {
            (Ok(()), false) | (Err(_), true) => {}
            (Ok(()), true) => failures.push(format!("{name}: listed in YAML_DIFFERS, but agrees")),
            (Err(why), false) => failures.push(format!("{name}: {why}")),
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// Whether `ours` and the YAML element hold the same values.
fn compare(path: &str, ours: Value<'_>, yaml: &forgo_lib_yaml::Elem) -> Result<(), String> {
    use forgo_lib_yaml::{Node, Scalar};
    match (ours, yaml.node()) {
        (Value::Null, Node::Scalar(Scalar::Null)) => Ok(()),
        (Value::Bool(a), Node::Scalar(Scalar::Bool(b))) if a == *b => Ok(()),
        (Value::Number(n), Node::Scalar(Scalar::Num { text })) if n.as_str() == &**text => Ok(()),
        (Value::String(s), Node::Scalar(Scalar::Str(t))) if s == &**t => Ok(()),
        (Value::Array(a), Node::Seq(items)) if a.len() == items.len() => {
            for (i, (v, e)) in a.iter().zip(items).enumerate() {
                compare(&format!("{path}[{i}]"), v, e)?;
            }
            Ok(())
        }
        (Value::Object(o), Node::Map(m)) if o.len() == m.len() => {
            for ((k, v), (yk, e)) in o.iter().zip(m) {
                if yk.as_str() != Some(k) {
                    return Err(format!("{path}: key {k:?} here, {yk:?} in YAML"));
                }
                compare(&format!("{path}.{k}"), v, e)?;
            }
            Ok(())
        }
        (v, node) => Err(format!("{path}: {v:?} here, {node:?} in YAML")),
    }
}
