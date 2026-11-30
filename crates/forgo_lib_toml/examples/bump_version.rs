//! Bump a workspace's version in its Cargo.toml, on disk, the way a
//! release script would: the version, and every requirement on the
//! workspace's own crates. Every comment and blank line stays.
//!
//! ```sh
//! cargo run -p forgo_lib_toml --example bump_version
//! ```

use forgo_lib_toml::{Document, Error, edit_file_in_place};

const MANIFEST: &str = r#"# The demo workspace
[workspace]
members = ["crates/*"]
resolver = "3"

[workspace.package]
version = "0.4.2"     # released by CI
edition = "2024"

[workspace.dependencies]
# Our own crates: published together, so pinned together.
demo-core = { path = "crates/core", version = "0.4.2" }
demo-macros = { path = "crates/macros", version = "=0.4.2" }
# Everyone else's.
serde = "1"
"#;

/// `0.4.2` → `0.5.0`.
fn next_minor(version: &str) -> Option<String> {
    let mut parts = version.split('.').map(|p| p.parse::<u64>().ok());
    let (major, minor) = (parts.next()??, parts.next()??);
    Some(format!("{major}.{}.0", minor + 1))
}

/// Bump the workspace's version and the requirements on its own crates
/// (the dependencies with a `path`), keeping each requirement's operator.
fn bump(doc: &mut Document) -> Result<String, Error> {
    let old: String = doc.get_as("workspace.package.version")?;
    let new = next_minor(&old).ok_or_else(|| Error::custom(format!("`{old}` isn't a version")))?;
    doc.set("workspace.package.version", new.as_str())?;

    // Read first, then edit: the paths of the requirements to change.
    let ours: Vec<_> = doc
        .select("workspace.dependencies.*")
        .filter(|(_, dep)| dep.get("path").is_some())
        .filter_map(|(path, dep)| {
            Some((path.join("version"), dep.get_as::<String>("version").ok()?))
        })
        .collect();
    for (path, requirement) in ours {
        let operator = requirement.trim_end_matches(|c: char| c.is_ascii_digit() || c == '.');
        doc.set(&path, format!("{operator}{new}"))?;
    }
    Ok(new)
}

fn main() -> Result<(), Error> {
    let path = std::env::temp_dir().join(format!("bump_version_{}.toml", std::process::id()));
    std::fs::write(&path, MANIFEST)?;

    // Read, edit, and replace the file atomically; only if it changed.
    let mut released = None;
    let changed = edit_file_in_place(&path, |doc| {
        released = Some(bump(doc)?);
        Ok(())
    })?;
    assert!(changed);
    assert_eq!(released.as_deref(), Some("0.5.0"));

    let written = std::fs::read_to_string(&path)?;
    print!("{written}");
    assert_eq!(written, MANIFEST.replace("0.4.2", "0.5.0"));

    // Errors name the file, and the value.
    std::fs::write(&path, "[workspace.package]\nversion = 4\n")?;
    let err = edit_file_in_place(&path, bump).unwrap_err();
    println!("rejected: {err}");
    assert_eq!(err.file(), Some(path.as_path()));
    assert!(
        err.to_string()
            .ends_with("`workspace.package.version`: expected a string, found an integer")
    );
    std::fs::remove_file(&path)?;
    Ok(())
}
