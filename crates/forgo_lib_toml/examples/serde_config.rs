//! Read settings into your own types with serde, and write them back.
//!
//! ```sh
//! cargo run -p forgo_lib_toml --example serde_config --features serde
//! ```

use forgo_lib_toml::{Datetime, Document, ErrorKind};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, PartialEq, Deserialize, Serialize)]
struct Config {
    title: String,
    server: Server,
    #[serde(default)]
    upstream: Vec<Upstream>,
    #[serde(default)]
    features: BTreeMap<String, bool>,
}

#[derive(Debug, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
struct Server {
    host: String,
    port: u16,
    // A missing key reads as `None`, and `None` isn't written.
    timeout_secs: Option<f64>,
    // TOML's date-times read into `Datetime`.
    started: Datetime,
}

#[derive(Debug, PartialEq, Deserialize, Serialize)]
struct Upstream {
    name: String,
    url: String,
    #[serde(default)]
    retries: u32,
}

const CONFIG: &str = r#"
title = "checkout"

[server]
host = "0.0.0.0"
port = 8443
started = 2026-11-01T09:30:00Z

[features]
fraud-checks = true

[[upstream]]
name = "payments"
url = "https://payments.internal"
retries = 3

[[upstream]]
name = "inventory"
url = "https://inventory.internal"
"#;

/// A view of the same settings that borrows its strings from the
/// document instead of copying them.
#[derive(Debug, Deserialize)]
struct Names<'a> {
    #[serde(borrow)]
    upstream: Vec<Name<'a>>,
}

#[derive(Debug, Deserialize)]
struct Name<'a> {
    name: &'a str,
}

fn main() -> Result<(), forgo_lib_toml::Error> {
    // Text straight into your types (`from_slice` for bytes).
    let config: Config = forgo_lib_toml::from_str(CONFIG)?;
    println!("{config:#?}");
    assert_eq!(config.server.port, 8443);
    assert_eq!(config.server.timeout_secs, None);
    assert_eq!(config.server.started.to_string(), "2026-11-01T09:30:00Z");
    assert_eq!(config.upstream[1].retries, 0);
    assert_eq!(config.features.get("fraud-checks"), Some(&true));

    // From a parsed document, your types can borrow its strings; one parse
    // serves both kinds of read.
    let doc = Document::parse(CONFIG)?;
    let names: Names = forgo_lib_toml::from_document(&doc)?;
    assert_eq!(
        names.upstream.iter().map(|u| u.name).collect::<Vec<_>>(),
        ["payments", "inventory"]
    );
    // Or just one part of it.
    let first: Upstream = forgo_lib_toml::from_value(doc.get("upstream[0]").unwrap())?;
    assert_eq!(first.retries, 3);

    // Back to TOML: tables become `[sections]`, a `Vec` of tables
    // `[[array]]`s, and `None`s are left out.
    let written = forgo_lib_toml::to_string(&config)?;
    print!("{written}");
    assert_eq!(
        written,
        r#"title = "checkout"

[server]
host = "0.0.0.0"
port = 8443
started = 2026-11-01T09:30:00Z

[[upstream]]
name = "payments"
url = "https://payments.internal"
retries = 3

[[upstream]]
name = "inventory"
url = "https://inventory.internal"
retries = 0

[features]
fraud-checks = true
"#
    );
    // It reads back the same.
    assert_eq!(forgo_lib_toml::from_str::<Config>(&written)?, config);

    // An error names the value, and where it is in the text.
    let err = forgo_lib_toml::from_str::<Config>(&CONFIG.replace("8443", "\"8443\"")).unwrap_err();
    println!("rejected: {err}");
    assert_eq!(err.kind(), ErrorKind::Type);
    assert_eq!(
        err.path().map(|p| p.to_string()).as_deref(),
        Some("server.port")
    );
    println!("line {:?}, column {:?}", err.line(), err.column());
    Ok(())
}
