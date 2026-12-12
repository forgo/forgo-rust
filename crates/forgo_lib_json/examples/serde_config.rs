//! Read a configuration into your own types with serde, straight from the
//! text, and write it back; errors say the path and the position.
//!
//! ```sh
//! cargo run -p forgo_lib_json --example serde_config --features serde
//! ```

use serde::{Deserialize, Serialize};

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct Config<'a> {
    service: &'a str,
    listen: Listen,
    #[serde(default)]
    log_level: Level,
    upstreams: Vec<Upstream>,
}

#[derive(Debug, Deserialize, Serialize)]
struct Listen {
    host: String,
    port: u16,
}

#[derive(Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "lowercase")]
enum Level {
    Debug,
    #[default]
    Info,
    Warn,
}

#[derive(Debug, Deserialize, Serialize)]
struct Upstream {
    name: String,
    url: String,
    #[serde(default)]
    retries: u8,
}

const CONFIG: &str = r#"{
  "service": "checkout",
  "listen": {"host": "0.0.0.0", "port": 8443},
  "upstreams": [
    {"name": "payments", "url": "https://payments.internal", "retries": 3},
    {"name": "inventory", "url": "https://inventory.internal"}
  ]
}"#;

fn main() -> Result<(), forgo_lib_json::Error> {
    // Straight from the text: `service` borrows from it.
    let config: Config = forgo_lib_json::from_str(CONFIG)?;
    println!("{config:?}");
    assert_eq!(config.service, "checkout");
    assert_eq!(config.log_level, Level::Info);
    assert_eq!(config.upstreams[1].retries, 0);

    // Back to JSON, compact or pretty.
    let pretty = forgo_lib_json::to_string_pretty(&config)?;
    println!("{pretty}");
    let again: Config = forgo_lib_json::from_str(&pretty)?;
    assert_eq!(again.upstreams.len(), 2);

    // A value that doesn't fit says where it is, and its path.
    let bad = CONFIG.replace("8443", "\"8443\"");
    let err = forgo_lib_json::from_str::<Config>(&bad).unwrap_err();
    println!("{err}");
    assert_eq!(
        err.to_string(),
        "`listen.port`: invalid type: string \"8443\", expected u16 at line 3, column 41"
    );
    // Text that isn't JSON gets the parser's own message.
    let err = forgo_lib_json::from_str::<Config>("{\"service\": \"x\",}").unwrap_err();
    assert_eq!(
        err.to_string(),
        "expected a key (a string), found `}` (a trailing comma isn't allowed) at line 1, column 17"
    );
    Ok(())
}
