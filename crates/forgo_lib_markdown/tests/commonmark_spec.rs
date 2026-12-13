//! The CommonMark spec's examples (0.31.2, 652 of them): each one's
//! Markdown, written as HTML, must be the spec's HTML exactly.
//!
//! The spec is fetched by `scripts/fetch-commonmark-spec.sh` into
//! `tests/commonmark-spec-data/`. Without it the test is skipped, unless
//! `COMMONMARK_SPEC_REQUIRED` is set (as in CI), when it fails.
//!
//! `tests/commonmark_known_failures.txt` lists the examples that don't
//! pass yet (while inline parsing is still to come). The test fails when
//! one of them passes, so the list only shrinks, and when any other
//! example fails.

use forgo_lib_markdown::Document;
use std::collections::BTreeSet;
use std::path::PathBuf;

/// An example of the spec.
struct Example {
    number: usize,
    section: String,
    markdown: String,
    html: String,
}

/// The examples of `spec.txt`: between a line of 32 backticks and
/// ` example`, and a line of 32 backticks; the Markdown, a `.` line, then
/// the HTML. Tabs are written `→`.
fn examples(spec: &str) -> Vec<Example> {
    let fence = "`".repeat(32);
    let open = format!("{fence} example");
    let mut out = Vec::new();
    let mut section = String::new();
    let mut lines = spec.lines();
    while let Some(line) = lines.next() {
        if line == open {
            let mut markdown = String::new();
            for line in lines.by_ref() {
                if line == "." {
                    break;
                }
                markdown.push_str(line);
                markdown.push('\n');
            }
            let mut html = String::new();
            for line in lines.by_ref() {
                if line == fence {
                    break;
                }
                html.push_str(line);
                html.push('\n');
            }
            out.push(Example {
                number: out.len() + 1,
                section: section.clone(),
                markdown: markdown.replace('→', "\t"),
                html: html.replace('→', "\t"),
            });
        } else if let Some(heading) = line.strip_prefix('#') {
            section = heading.trim_start_matches('#').trim().to_string();
        }
    }
    out
}

fn data_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/commonmark-spec-data")
}

fn known_failures() -> BTreeSet<usize> {
    let path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/commonmark_known_failures.txt");
    let text = std::fs::read_to_string(path).unwrap_or_default();
    text.lines()
        .map(|l| l.split('#').next().unwrap_or("").trim())
        .filter(|l| !l.is_empty())
        .map(|l| l.parse().expect("an example number"))
        .collect()
}

#[test]
fn commonmark_spec() {
    let spec = match std::fs::read_to_string(data_dir().join("spec.txt")) {
        Ok(spec) => spec,
        Err(_) if std::env::var_os("COMMONMARK_SPEC_REQUIRED").is_none() => {
            eprintln!("skipped: no CommonMark spec (scripts/fetch-commonmark-spec.sh)");
            return;
        }
        Err(e) => panic!("the CommonMark spec is required: {e}"),
    };
    let examples = examples(&spec);
    assert_eq!(examples.len(), 652, "examples in spec.txt");

    let mut failing = BTreeSet::new();
    // Per section: (examples, passing).
    let mut sections: Vec<(String, usize, usize)> = Vec::new();
    for ex in &examples {
        let html = Document::parse(&ex.markdown).to_html();
        let pass = html == ex.html;
        if !pass {
            failing.insert(ex.number);
        }
        match sections.last_mut() {
            Some((name, n, ok)) if *name == ex.section => {
                *n += 1;
                *ok += usize::from(pass);
            }
            _ => sections.push((ex.section.clone(), 1, usize::from(pass))),
        }
    }
    let passing = examples.len() - failing.len();
    eprintln!(
        "CommonMark 0.31.2: {passing}/{} examples pass",
        examples.len()
    );
    for (name, n, ok) in &sections {
        if ok < n {
            eprintln!("  {name}: {ok}/{n}");
        }
    }

    let known = known_failures();
    let fixed: Vec<usize> = known.difference(&failing).copied().collect();
    let broken: Vec<&Example> = examples
        .iter()
        .filter(|ex| failing.contains(&ex.number) && !known.contains(&ex.number))
        .collect();
    for ex in broken.iter().take(10) {
        eprintln!(
            "\nexample {} ({}):\n--- markdown\n{}--- expected\n{}--- got\n{}",
            ex.number,
            ex.section,
            ex.markdown,
            ex.html,
            Document::parse(&ex.markdown).to_html()
        );
    }
    assert!(
        fixed.is_empty(),
        "these examples pass now: take them out of tests/commonmark_known_failures.txt: {fixed:?}"
    );
    assert!(
        broken.is_empty(),
        "{} examples fail that aren't known to: {:?}",
        broken.len(),
        broken.iter().map(|ex| ex.number).collect::<Vec<_>>()
    );
}
