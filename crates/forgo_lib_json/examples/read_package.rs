//! Read a package manifest: values by path as the types you need, every
//! match of a wildcard, and errors that say where.
//!
//! ```sh
//! cargo run -p forgo_lib_json --example read_package
//! ```

use forgo_lib_json::{Document, ErrorKind};
use std::collections::BTreeMap;

const PACKAGE: &str = r#"{
  "name": "checkout",
  "version": "2.4.0",
  "private": true,
  "engines": {"node": ">=20"},
  "scripts": {
    "build": "tsc -p .",
    "test": "vitest run"
  },
  "dependencies": {
    "@types/node": "^22.0.0",
    "fastify": "^5.1.0"
  },
  "contributors": [
    {"name": "Ada", "email": "ada@example.com"},
    {"name": "Grace"}
  ],
  "port": 8443
}"#;

fn main() -> Result<(), forgo_lib_json::Error> {
    // `Document::read("package.json")` reads a file; its errors name it.
    let doc = Document::parse(PACKAGE)?;

    // Read by path, as the type you need. Strings borrow from the document.
    let name: &str = doc.get_as("name")?;
    let port: u16 = doc.get_as("port")?;
    let node: &str = doc.get_as("engines.node")?;
    println!("{name} on port {port}, node {node}");
    assert_eq!((name, port, node), ("checkout", 8443, ">=20"));

    // A key with dots or slashes is quoted in a path, or given as it is.
    let types: &str = doc.get_as(r#"dependencies."@types/node""#)?;
    let same: &str = doc.get_as(["dependencies", "@types/node"])?;
    assert_eq!(types, same);

    // `Option` reads a missing value (or `null`) as `None`.
    let license: Option<&str> = doc.get_as("license")?;
    assert_eq!(license.unwrap_or("UNLICENSED"), "UNLICENSED");

    // Objects read as maps, arrays as `Vec`s.
    let scripts: BTreeMap<&str, &str> = doc
        .get("scripts")
        .and_then(|v| v.as_object())
        .map(|o| {
            o.iter()
                .filter_map(|(k, v)| Some((k, v.as_str()?)))
                .collect()
        })
        .unwrap_or_default();
    assert_eq!(scripts["test"], "vitest run");
    let deps: BTreeMap<String, String> = doc.get_as("dependencies")?;
    assert_eq!(deps.len(), 2);

    // `*` matches every member or item; each match comes with its path.
    for (path, email) in doc.select("contributors[*].email") {
        println!("{path} = {email}");
    }
    let names: Vec<&str> = doc
        .select("contributors[*].name")
        .filter_map(|(_, v)| v.as_str())
        .collect();
    assert_eq!(names, ["Ada", "Grace"]);

    // Errors say what is wrong, at which path, and where it is written.
    let err = doc.get_as::<u16>("version").unwrap_err();
    println!("{err}");
    assert_eq!(err.kind(), ErrorKind::Type);
    assert_eq!(
        err.to_string(),
        "`version`: expected an integer, found a string at line 3, column 14"
    );
    let err = doc.get_as::<&str>("contributors[1].email").unwrap_err();
    assert_eq!(err.kind(), ErrorKind::NotFound);
    Ok(())
}
