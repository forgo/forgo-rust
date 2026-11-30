//! Read an application's settings: values by path as the types you need,
//! tables and arrays of tables, and errors that say where.
//!
//! ```sh
//! cargo run -p forgo_lib_toml --example read_config
//! ```

use forgo_lib_toml::{Datetime, Document, ErrorKind, Table};

const CONFIG: &str = r#"
# Checkout service
title = "checkout"

[server]
host = "0.0.0.0"
port = 8443
timeout = 2.5            # seconds
started = 2026-11-01T09:30:00Z

[database]
url = "postgres://db.internal/checkout"
pool = { min = 2, max = 16 }

[[upstream]]
name = "payments"
url = "https://payments.internal"
retries = 3

[[upstream]]
name = "inventory"
url = "https://inventory.internal"
"#;

fn main() -> Result<(), forgo_lib_toml::Error> {
    // `Document::read("config.toml")` reads a file; its errors name it.
    let doc = Document::parse(CONFIG)?;

    // Read by path, as the type you need.
    let host: &str = doc.get_as("server.host")?;
    let port: u16 = doc.get_as("server.port")?;
    let timeout: f64 = doc.get_as("server.timeout")?;
    let started: Datetime = doc.get_as("server.started")?;
    let pool_max: u32 = doc.get_as("database.pool.max")?;
    println!("{host}:{port}, {timeout} s timeout, up since {started}, pool of {pool_max}");
    assert_eq!((host, port, pool_max), ("0.0.0.0", 8443, 16));
    assert_eq!(started.date.map(|d| d.month), Some(11));

    // `Option` reads a missing value as `None`; `unwrap_or` gives a default.
    let workers: Option<u32> = doc.get_as("server.workers")?;
    assert_eq!(workers.unwrap_or(4), 4);

    // `get` gives a value to look at, or `None` if there's nothing there.
    assert_eq!(doc.get("title").and_then(|v| v.as_str()), Some("checkout"));
    assert!(doc.get("server.tls").is_none());

    // `[[upstream]]` is an array of tables: `upstream[0]` is the first,
    // and `upstream[*]` every one.
    let first: &str = doc.get_as("upstream[0].name")?;
    assert_eq!(first, "payments");
    for (path, upstream) in doc.select("upstream[*]") {
        let name: &str = upstream.get_as("name")?;
        let retries: Option<u32> = upstream.get_as("retries")?;
        println!("{path}: {name}, {} retries", retries.unwrap_or(0));
    }
    let names: Vec<&str> = doc
        .select("upstream[*].name")
        .filter_map(|(_, v)| v.as_str())
        .collect();
    assert_eq!(names, ["payments", "inventory"]);

    // A table's keys come in the order they are written.
    let server: Table = doc.get_as("server")?;
    for (key, value) in server {
        println!("server.{key} = {value} ({})", value.type_name());
    }
    assert_eq!(
        server.keys().collect::<Vec<_>>(),
        ["host", "port", "timeout", "started"]
    );

    // A value of the wrong type is an error that says which, and where it
    // is written; a missing one, which.
    let err = doc.get_as::<u16>("server.host").unwrap_err();
    println!("rejected: {err}");
    assert_eq!(err.kind(), ErrorKind::Type);
    assert_eq!(
        err.to_string(),
        "`server.host`: expected an integer, found a string at line 6, column 8"
    );
    let err = doc.get_as::<u16>("server.workers").unwrap_err();
    assert_eq!(err.kind(), ErrorKind::NotFound);
    println!("rejected: {err}");

    // So is text that isn't TOML, with the line and column.
    let err = Document::parse("[server]\nport = 8443\nport = 8444\n").unwrap_err();
    let err = err.with_file("config.toml");
    println!("rejected: {err}");
    assert_eq!(err.kind(), ErrorKind::Duplicate);
    assert_eq!((err.line(), err.column()), (Some(3), Some(1)));
    assert_eq!(
        err.to_string(),
        "config.toml:3:1: the key `port` is defined twice (first on line 2)"
    );
    Ok(())
}
