//! The data-format libraries' READMEs are front doors: one screen with the
//! same parts, leading to guides in `docs/`. The guides have the same names,
//! so a reader who knows one library finds their way in the other.

use std::fs;
use std::path::{Path, PathBuf};

/// The libraries written this way, each with the guides only it has.
const LIBRARIES: [(&str, &[&str]); 2] = [
    ("forgo_lib_toml", &[]),
    ("forgo_lib_yaml", &["35-streams.md"]),
];

/// The guides every one of them has.
const GUIDES: [&str; 8] = [
    "10-reading.md",
    "20-editing.md",
    "30-writing.md",
    "40-serde.md",
    "50-errors.md",
    "60-limits.md",
    "70-comparison.md",
    "80-migrating.md",
];

fn library(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join(name)
}

fn read(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// The `##` headings outside code blocks.
fn outline(text: &str) -> Vec<&str> {
    let mut code = false;
    let mut out = Vec::new();
    for line in text.lines() {
        if line.starts_with("```") {
            code = !code;
        } else if !code && let Some(h) = line.strip_prefix("## ") {
            out.push(h.trim());
        }
    }
    out
}

#[test]
fn readmes_are_one_screen_with_the_same_parts() {
    for (name, _) in LIBRARIES {
        let text = read(&library(name).join("README.md"));
        assert_eq!(
            outline(&text),
            ["Install", "Quick start", "Guides", "MSRV and license"],
            "{name}"
        );
        let lines = text.lines().count();
        assert!(lines <= 75, "{name}: {lines} lines; move detail to a guide");
    }
}

#[test]
fn guides_are_the_same_linked_and_tested() {
    for (name, own) in LIBRARIES {
        let mut wanted: Vec<&str> = GUIDES.iter().chain(own).copied().collect();
        wanted.sort_unstable();
        let mut guides: Vec<String> = fs::read_dir(library(name).join("docs"))
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        guides.sort();
        assert_eq!(guides, wanted, "{name}");
        let readme = read(&library(name).join("README.md"));
        let lib = read(&library(name).join("src/lib.rs"));
        for guide in guides {
            assert!(
                readme.contains(&format!("](docs/{guide})")),
                "{name}: the README doesn't link to {guide}"
            );
            assert!(
                lib.contains(&format!("include_str!(\"../docs/{guide}\")")),
                "{name}: the examples of {guide} aren't run"
            );
        }
    }
}
