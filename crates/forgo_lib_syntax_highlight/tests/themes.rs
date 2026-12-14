//! The built-in themes are their JSON: each, loaded from the files
//! `scripts/fetch-themes.sh` fetches, gives the same stylesheets as the
//! built-in data (which `scripts/themes.py` generates from them).
//!
//! Without the files the test is skipped, unless `THEMES_REQUIRED=1` (as
//! in CI).

#![cfg(feature = "themes")]

use forgo_lib_syntax_highlight::{CssOptions, Theme};
use std::path::Path;

#[test]
fn builtin_themes_are_their_json() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("theme-data");
    if !dir.join(".pinned-commit").exists() {
        assert!(
            std::env::var_os("THEMES_REQUIRED").is_none(),
            "theme-data/ is missing: run scripts/fetch-themes.sh"
        );
        eprintln!(
            "skipped: run scripts/fetch-themes.sh to compare the built-in themes with their JSON"
        );
        return;
    }
    for name in Theme::builtin_names() {
        let builtin = Theme::builtin(name).unwrap();
        let mut json = std::fs::read_to_string(dir.join(format!("{name}.json"))).unwrap();
        // VS Code takes the kind from the extension, which the built-in
        // data records; the JSON's `type` says only light or dark.
        let kind = match builtin.kind() {
            k if k.is_high_contrast() && k.is_dark() => "hc-black",
            k if k.is_high_contrast() => "hc-light",
            k if k.is_dark() => "dark",
            _ => "light",
        };
        for t in ["\"type\": \"dark\"", "\"type\": \"light\""] {
            json = json.replace(t, &format!("\"type\": \"{kind}\""));
        }
        let loaded = Theme::from_vscode_json(&json).unwrap();
        assert_eq!(loaded.name(), name);
        assert_eq!(loaded.kind(), builtin.kind(), "{name}");
        assert_eq!(loaded.default_style(), builtin.default_style(), "{name}");
        assert_eq!(
            loaded.css(&CssOptions::scopes()),
            builtin.css(&CssOptions::scopes()),
            "{name}"
        );
        assert_eq!(
            loaded.css(&CssOptions::short()),
            builtin.css(&CssOptions::short()),
            "{name}"
        );
    }
}
