//! GitHub Flavored Markdown: the GFM spec's examples of its extensions
//! (tables, strikethrough, autolinks, the tag filter) and cmark-gfm's
//! `extensions.txt` (those again, footnotes and task lists), read with
//! `ParseOptions::gfm()`; each one's HTML must be cmark-gfm's exactly.
//!
//! GFM's core is CommonMark 0.29; this crate's is 0.31.2, tested by
//! `commonmark_spec.rs`, so the GFM spec's core examples aren't run here.
//!
//! The tests are fetched by `scripts/fetch-gfm-spec.sh` into
//! `tests/gfm-spec-data/`. Without them the test is skipped, unless
//! `GFM_SPEC_REQUIRED` is set (as in CI), when it fails.
//! `tests/gfm_known_failures.txt` lists the examples that don't pass; the
//! test fails when one of them passes or any other fails.

use forgo_lib_markdown::{Document, ParseOptions};
use std::collections::BTreeSet;
use std::path::PathBuf;

struct Example {
    /// `spec 198` or `extensions 3`.
    name: String,
    section: String,
    markdown: String,
    html: String,
}

/// The examples of a spec file; `wanted` says which by the word after
/// `example` (empty for none).
fn examples(file: &str, text: &str, wanted: impl Fn(&str) -> bool) -> Vec<Example> {
    let fence = "`".repeat(32);
    let open = format!("{fence} example");
    let mut out = Vec::new();
    let (mut section, mut n) = (String::new(), 0);
    let mut lines = text.lines();
    while let Some(line) = lines.next() {
        if let Some(kind) = line.strip_prefix(&open) {
            n += 1;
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
            if wanted(kind.trim()) {
                out.push(Example {
                    name: format!("{file} {n}"),
                    section: section.clone(),
                    markdown: markdown.replace('→', "\t"),
                    html: html.replace('→', "\t"),
                });
            }
        } else if let Some(heading) = line.strip_prefix('#') {
            section = heading.trim_start_matches('#').trim().to_string();
        }
    }
    out
}

fn path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(name)
}

fn known_failures() -> BTreeSet<String> {
    let text = std::fs::read_to_string(path("tests/gfm_known_failures.txt")).unwrap_or_default();
    text.lines()
        .map(|l| l.split('#').next().unwrap_or("").trim().to_string())
        .filter(|l| !l.is_empty())
        .collect()
}

#[test]
fn gfm_spec() {
    let data = path("tests/gfm-spec-data");
    let (spec, extensions) = match (
        std::fs::read_to_string(data.join("spec.txt")),
        std::fs::read_to_string(data.join("extensions.txt")),
    ) {
        (Ok(s), Ok(e)) => (s, e),
        _ if std::env::var_os("GFM_SPEC_REQUIRED").is_none() => {
            eprintln!("skipped: no GFM tests (scripts/fetch-gfm-spec.sh)");
            return;
        }
        (Err(e), _) | (_, Err(e)) => panic!("the GFM tests are required: {e}"),
    };
    let mut all = examples("spec", &spec, |kind| {
        matches!(kind, "table" | "strikethrough" | "autolink" | "tagfilter")
    });
    let from_spec = all.len();
    all.extend(examples("extensions", &extensions, |_| true));
    assert_eq!((from_spec, all.len() - from_spec), (22, 30), "examples");

    let options = ParseOptions::gfm();
    let mut failing = BTreeSet::new();
    for ex in &all {
        let html = Document::parse_with(&ex.markdown, &options).to_html();
        // `<IGNORE>`: only that it parses.
        if ex.html != "<IGNORE>\n" && html != ex.html {
            failing.insert(ex.name.clone());
        }
    }
    eprintln!(
        "GFM: {}/{} examples pass",
        all.len() - failing.len(),
        all.len()
    );
    let known = known_failures();
    let fixed: Vec<&String> = known.difference(&failing).collect();
    let broken: Vec<&Example> = all
        .iter()
        .filter(|ex| failing.contains(&ex.name) && !known.contains(&ex.name))
        .collect();
    for ex in broken.iter().take(10) {
        eprintln!(
            "\n{} ({}):\n--- markdown\n{}--- expected\n{}--- got\n{}",
            ex.name,
            ex.section,
            ex.markdown,
            ex.html,
            Document::parse_with(&ex.markdown, &options).to_html()
        );
    }
    assert!(
        fixed.is_empty(),
        "these examples pass now: take them out of tests/gfm_known_failures.txt: {fixed:?}"
    );
    assert!(
        broken.is_empty(),
        "{} examples fail that aren't known to: {:?}",
        broken.len(),
        broken.iter().map(|ex| &ex.name).collect::<Vec<_>>()
    );
}
