//! Edit configuration files in place: bump a package's version, add a
//! script, and turn on a compiler option in a `tsconfig.json` with
//! comments. Only the edited text changes.
//!
//! ```sh
//! cargo run -p forgo_lib_json --example edit_configs
//! ```

use forgo_lib_json::{ParseOptions, edit_file_in_place, edit_file_in_place_with};

const PACKAGE: &str = r#"{
  "name": "checkout",
  "version": "2.4.0",
  "scripts": {
    "build": "tsc -p ."
  }
}
"#;

const TSCONFIG: &str = r#"{
  // Shared by every package.
  "compilerOptions": {
    "target": "ES2022",
    "strict": false, // TODO: turn on
  },
}
"#;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let dir = std::env::temp_dir().join(format!("forgo_lib_json-example-{}", std::process::id()));
    std::fs::create_dir_all(&dir)?;
    let package = dir.join("package.json");
    let tsconfig = dir.join("tsconfig.json");
    std::fs::write(&package, PACKAGE)?;
    std::fs::write(&tsconfig, TSCONFIG)?;

    // package.json is plain JSON.
    let changed = edit_file_in_place(&package, |doc| {
        let version: &str = doc.get_as("version")?;
        let next = bump_minor(version);
        doc.set("version", next.as_str())?;
        doc.insert("scripts.test", "vitest run")
    })?;
    assert!(changed);
    let after = std::fs::read_to_string(&package)?;
    print!("{after}");
    assert_eq!(
        after,
        PACKAGE.replace("2.4.0", "2.5.0").replace(
            "\"tsc -p .\"",
            "\"tsc -p .\",\n    \"test\": \"vitest run\""
        )
    );

    // tsconfig.json is JSONC: comments and trailing commas stay.
    edit_file_in_place_with(&tsconfig, &ParseOptions::jsonc(), |doc| {
        doc.set("compilerOptions.strict", true)
    })?;
    let after = std::fs::read_to_string(&tsconfig)?;
    print!("{after}");
    assert_eq!(
        after,
        TSCONFIG.replace("\"strict\": false", "\"strict\": true")
    );

    // An edit that changes nothing leaves the file alone.
    assert!(!edit_file_in_place(&package, |doc| doc.insert("name", "other"))?);

    std::fs::remove_dir_all(&dir)?;
    Ok(())
}

/// `1.2.3` to `1.3.0`.
fn bump_minor(version: &str) -> String {
    let mut parts = version.split('.').map(|p| p.parse::<u64>().unwrap_or(0));
    let (major, minor) = (parts.next().unwrap_or(0), parts.next().unwrap_or(0));
    format!("{major}.{}.0", minor + 1)
}
