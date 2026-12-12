//! The files `cargo x new` writes for a crate.

use crate::cli::Kind;

/// The Rust edition of new crates.
pub const EDITION: &str = "2024";

/// `Cargo.toml` for a new crate.
pub fn manifest(kind: Kind, name: &str, public: bool) -> String {
    let template = match kind {
        Kind::Lib => LIB_MANIFEST,
        Kind::Bin => BIN_MANIFEST,
        Kind::Wasm => WASM_MANIFEST,
    };
    template
        .replace("{NAME}", name)
        .replace("{EDITION}", EDITION)
        .replace("{PUBLISH}", if public { "true" } else { "false" })
        .replace("{DESCRIPTION}", &description(kind, name))
}

fn description(kind: Kind, name: &str) -> String {
    match kind {
        Kind::Lib => format!("Library crate: {name}"),
        Kind::Bin => format!("Binary crate: {name}"),
        Kind::Wasm => format!("WASM library crate: {name}"),
    }
}

/// `README.md` for a new crate.
pub fn readme(kind: Kind, name: &str) -> String {
    let (tagline, example) = match kind {
        Kind::Lib => (
            "A library crate in the Forgo monorepo.",
            format!("cargo build -p {name}"),
        ),
        Kind::Bin => (
            "A binary crate in the Forgo monorepo.",
            format!("cargo run -p {name} -- --help"),
        ),
        Kind::Wasm => (
            "A WebAssembly library crate (cdylib + wasm-bindgen) in the Forgo monorepo.",
            format!("cargo build -p {name} --features wasm"),
        ),
    };
    format!("# {name}\n\n{tagline}\n\n## Quick start\n\n```bash\n{example}\n```\n")
}

/// Every file of a new crate, as (path within the crate, contents), in
/// the order they are created.
pub fn files(kind: Kind, name: &str, public: bool) -> Vec<(&'static str, String)> {
    let mut out = vec![
        ("Cargo.toml", manifest(kind, name, public)),
        ("README.md", readme(kind, name)),
    ];
    match kind {
        Kind::Lib => {
            out.push(("CHANGELOG.md", CHANGELOG.replace("{NAME}", name)));
            out.push(("LICENSE", LICENSE.to_string()));
            out.push(("src/lib.rs", LIB_RS.replace("{NAME}", name)));
            out.push(("tests/README.md", TESTS_README.replace("{NAME}", name)));
        }
        Kind::Bin => out.push(("src/main.rs", MAIN_RS.to_string())),
        Kind::Wasm => out.push(("src/lib.rs", WASM_RS.to_string())),
    }
    out
}

const LIB_MANIFEST: &str = r#"[package]
name = "{NAME}"
version = "0.0.0"
edition = "{EDITION}"
rust-version = "1.88"
publish = {PUBLISH}
license = "MIT"
description = "{DESCRIPTION}"
repository = "https://github.com/forgo/forgo-rust"
readme = "README.md"

[dependencies]

[package.metadata.docs.rs]
all-features = true
rustdoc-args = ["--cfg", "docsrs"]
"#;

const BIN_MANIFEST: &str = r#"[package]
name = "{NAME}"
version = "0.0.0"
edition = "{EDITION}"
publish = {PUBLISH}
license = "MIT"
description = "{DESCRIPTION}"
repository = "https://github.com/forgo/forgo-rust"
readme = "README.md"

[dependencies]

[[bin]]
name = "{NAME}"
path = "src/main.rs"
"#;

const WASM_MANIFEST: &str = r#"[package]
name = "{NAME}"
version = "0.0.0"
edition = "{EDITION}"
publish = {PUBLISH}
license = "MIT"
description = "{DESCRIPTION}"
repository = "https://github.com/forgo/forgo-rust"
readme = "README.md"

[lib]
crate-type = ["cdylib", "rlib"]

[features]
default = ["wasm"]
wasm = ["dep:wasm-bindgen"]

[dependencies]
wasm-bindgen = { version = "0.2", optional = true }
"#;

const LIB_RS: &str = r#"//! {NAME}: what it is for, in one sentence.
//!
//! ```
//! assert_eq!({NAME}::add(2, 2), 4);
//! ```

#![forbid(unsafe_code)]
#![warn(missing_docs)]
#![cfg_attr(docsrs, feature(doc_cfg))]

/// The README's examples, compiled and run as doctests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
pub struct ReadmeDoctests;

/// Adds two numbers.
pub fn add(left: u64, right: u64) -> u64 {
    left + right
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_works() {
        assert_eq!(add(2, 2), 4);
    }
}
"#;

const CHANGELOG: &str = r#"# Changelog

Notable changes to {NAME}. Versions follow [Semantic
Versioning](https://semver.org).

## Unreleased

The first release (not yet published).
"#;

const TESTS_README: &str = r#"# {NAME} tests

What each test file covers, and the data it needs (conformance suites
are fetched by `scripts/`; set the suite's `*_REQUIRED` variable to make
a missing suite fail instead of skip).
"#;

const LICENSE: &str = r#"MIT License

Copyright (c) 2025 Elliott Richerson

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
"#;

const MAIN_RS: &str = r#"fn main() {
    println!("Hello, world!");
}
"#;

const WASM_RS: &str = r#"#[cfg(feature = "wasm")]
use wasm_bindgen::prelude::*;

/// Adds two numbers; exported to JavaScript with the `wasm` feature.
#[cfg_attr(feature = "wasm", wasm_bindgen)]
pub fn add(left: u32, right: u32) -> u32 {
    left + right
}
"#;
