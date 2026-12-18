//! VS Code's colorize tests (`extensions/vscode-colorize-tests`, fetched by
//! `scripts/fetch-vscode.sh`): each fixture's language, found from its file
//! name or else its first line, is the one VS Code coloured it as (the
//! scope every token VS Code recorded for it starts with).

#![cfg(feature = "languages")]

use forgo_lib_json::Document;
use std::path::Path;

#[test]
fn colorize_fixtures() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("vscode-data");
    if !dir.join(".pinned-commit").exists() {
        assert!(
            std::env::var_os("VSCODE_DATA_REQUIRED").is_none(),
            "vscode-data/ is missing: run scripts/fetch-vscode.sh"
        );
        eprintln!("skipped: run scripts/fetch-vscode.sh for VS Code's colorize tests");
        return;
    }
    let tests = dir.join("extensions/vscode-colorize-tests/test");
    let mut names: Vec<String> = std::fs::read_dir(tests.join("colorize-fixtures"))
        .unwrap()
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .collect();
    names.sort();
    assert_eq!(names.len(), 109);
    let mut failures = Vec::new();
    for name in &names {
        let text = std::fs::read_to_string(tests.join("colorize-fixtures").join(name)).unwrap();
        let first = text.split(['\r', '\n']).next().unwrap_or("");
        let found = forgo_lib_languages::for_path(name)
            .or_else(|| forgo_lib_languages::for_first_line(first))
            .map(|l| l.scope());
        let results = tests
            .join("colorize-results")
            .join(format!("{}.json", name.replacen('.', "_", 1)));
        let results = std::fs::read_to_string(results).unwrap();
        let results = Document::parse(&results).unwrap();
        let mut roots: Vec<&str> = results
            .root()
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|t| t.as_object()?.get("t")?.as_str())
            .map(|t| t.split(' ').next().unwrap_or(""))
            .collect();
        roots.dedup();
        if roots.len() != 1 || found != Some(roots[0]) {
            failures.push(format!("{name}: found {found:?}, VS Code {roots:?}"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
