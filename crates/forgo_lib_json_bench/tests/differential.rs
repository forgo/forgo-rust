//! Every crate reads the same values as forgo_lib_json: on every
//! JSONTestSuite document that must be accepted, and on the benchmark
//! inputs. The differences that remain are listed, each with its reason.

use forgo_lib_json_bench::{CONTENDERS, INPUTS, input_text, item};

/// Known differences: crate, input (a suite case's file name, or a
/// benchmark input), and why.
const KNOWN: &[(&str, &str, &str)] = &[
    (
        "serde_json (Value)",
        "canada.json",
        "its default float parse is fast but not correctly rounded: 11,975 of the 111,126 numbers become a neighbor of the nearest f64 (its `float_roundtrip` feature reads them exactly)",
    ),
    (
        "json (JsonValue)",
        "canada.json",
        "it keeps a number as a 64-bit mantissa and a decimal exponent, and converts it with inexact float arithmetic: some floats aren't the nearest f64",
    ),
];

fn suite() -> Vec<(String, String)> {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../forgo_lib_json/tests/json-test-suite-data/test_parsing");
    let Ok(entries) = std::fs::read_dir(&dir) else {
        assert!(
            std::env::var("JSON_TEST_SUITE_REQUIRED").as_deref() != Ok("1"),
            "JSONTestSuite is missing: run crates/forgo_lib_json/scripts/fetch-json-test-suite.sh"
        );
        return Vec::new();
    };
    let mut out: Vec<(String, String)> = entries
        .map(|e| e.unwrap().path())
        .filter(|p| p.file_name().unwrap().to_string_lossy().starts_with("y_"))
        .filter_map(|p| {
            let text = String::from_utf8(std::fs::read(&p).ok()?).ok()?;
            Some((p.file_name()?.to_string_lossy().into_owned(), text))
        })
        .collect();
    out.sort();
    out
}

#[test]
fn every_crate_reads_the_same_values() {
    let mut cases = suite();
    for (name, _) in INPUTS {
        if let Ok(text) = input_text(name) {
            cases.push((name.to_string(), text));
        }
    }
    let mut differ = Vec::new();
    let mut compared = 0;
    for (case, text) in &cases {
        let want = item("forgo_lib_json", text).expect("forgo accepts every y_ case and input");
        for c in CONTENDERS.iter().filter(|c| c.name != "forgo_lib_json") {
            let known = KNOWN.iter().any(|(k, i, _)| *k == c.name && *i == case);
            let same = item(c.name, text).is_some_and(|got| got == want);
            compared += 1;
            if same == known {
                differ.push(format!(
                    "{} on {case}: {}",
                    c.name,
                    if known {
                        "listed as differing, but agrees"
                    } else {
                        "differs"
                    }
                ));
            }
        }
    }
    println!("{compared} comparisons");
    assert!(differ.is_empty(), "{}", differ.join("\n"));
}
