//! Add dependencies to a Cargo.toml, as `cargo add` does: a version, a
//! table with features, a new section, a platform's dependencies, and a
//! feature on one that's there. Nothing else in the file changes.
//!
//! ```sh
//! cargo run -p forgo_lib_toml --example add_dependency
//! ```

use forgo_lib_toml::{Document, Item};

const MANIFEST: &str = r#"[package]
name = "demo"
version = "0.1.0"
edition = "2024"

[dependencies]
# Errors for the CLI.
anyhow = "1"
tokio = { version = "1", features = ["rt"] }
"#;

fn main() -> Result<(), forgo_lib_toml::Error> {
    let mut doc = Document::parse(MANIFEST)?;

    // A version: a new line at the end of the `[dependencies]` section.
    doc.set("dependencies.log", "0.4")?;

    // A table, written inline: `{ version = "1", features = ["derive"] }`.
    let serde = Item::table([
        ("version", Item::from("1")),
        ("features", Item::array([Item::from("derive")])),
    ]);
    doc.set("dependencies.serde", serde)?;

    // `insert` adds only what's missing, so the `tokio` there stays.
    assert!(!doc.insert("dependencies.tokio", "1.40")?);

    // A feature on a dependency that's there: a sorted set of strings.
    doc.edit_string_set("dependencies.tokio.features", |f| f.push("macros".into()))?;

    // A section that doesn't exist yet is added at the end. Paths quote
    // keys with dots or other characters TOML doesn't allow bare.
    doc.set("dev-dependencies.proptest", "1")?;
    doc.set(r#"target."cfg(windows)".dependencies.windows-sys"#, "0.59")?;

    let written = doc.to_string();
    print!("{written}");
    assert_eq!(
        written,
        r#"[package]
name = "demo"
version = "0.1.0"
edition = "2024"

[dependencies]
# Errors for the CLI.
anyhow = "1"
tokio = { version = "1", features = ["macros", "rt"] }
log = "0.4"
serde = { version = "1", features = ["derive"] }

[dev-dependencies]
proptest = "1"

[target."cfg(windows)".dependencies]
windows-sys = "0.59"
"#
    );

    // Read back, the new dependencies are there.
    let doc = Document::parse(&written)?;
    let features: Vec<&str> = doc.get_as("dependencies.serde.features")?;
    assert_eq!(features, ["derive"]);
    assert!(doc.contains(r#"target."cfg(windows)".dependencies.windows-sys"#));
    Ok(())
}
