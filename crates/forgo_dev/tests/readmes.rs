//! The library READMEs share one outline, so a reader who knows one finds
//! their way in the other: the same `##` sections in the same order.
//! (`###` sections are each format's own: TOML's versions, YAML's streams
//! and events.)

use std::path::Path;

/// The `##` headings of a README, outside code blocks.
fn outline(crate_name: &str) -> Vec<String> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../{crate_name}/README.md"));
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let mut code = false;
    let mut out = Vec::new();
    for line in text.lines() {
        if line.starts_with("```") {
            code = !code;
        } else if !code && let Some(h) = line.strip_prefix("## ") {
            out.push(h.trim().to_string());
        }
    }
    out
}

#[test]
fn the_library_readmes_share_one_outline() {
    let toml = outline("forgo_lib_toml");
    let yaml = outline("forgo_lib_yaml");
    assert_eq!(
        toml, yaml,
        "forgo_lib_toml's README outline differs from forgo_lib_yaml's"
    );
    assert_eq!(
        toml,
        [
            "Install",
            "Quick start",
            "Read",
            "Edit",
            "Write",
            "serde",
            "Threads",
            "Errors",
            "Limits and spec choices",
            "How it compares",
            "Coming from other crates",
            "MSRV and license",
        ]
    );
}
