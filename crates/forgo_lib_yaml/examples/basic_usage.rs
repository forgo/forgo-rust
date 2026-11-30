//! Read, edit and write a YAML document: the everyday calls.
//!
//! ```sh
//! cargo run -p forgo_lib_yaml --example basic_usage
//! ```

use forgo_lib_yaml::{Document, Elem, ErrorKind};
use std::collections::BTreeMap;

const CONFIG: &str = "\
# Service settings
name: checkout
version: 1.4.2      # bump on release
replicas: 2
debug: false
labels:
  team: payments
  tier: backend
ports: [8080, 8443]
";

fn main() -> Result<(), forgo_lib_yaml::Error> {
    let mut doc = Document::parse(CONFIG)?;

    // Read by path, as the type you need.
    let name: &str = doc.get_as("name")?;
    let version: String = doc.get_as("version")?;
    let replicas: u32 = doc.get_as("replicas")?;
    let ports: Vec<u16> = doc.get_as("ports")?;
    let labels: BTreeMap<String, String> = doc.get_as("labels")?;
    // `Option` reads a missing value as `None`.
    let timeout: Option<u64> = doc.get_as("timeout")?;
    println!("{name} {version}: {replicas} replicas on {ports:?}, labels {labels:?}");
    assert_eq!((name, version.as_str(), replicas), ("checkout", "1.4.2", 2));
    assert_eq!(ports, [8080, 8443]);
    assert_eq!(timeout, None);

    // Or look at the element itself.
    let tier = doc.get("labels.tier").and_then(|v| v.as_str());
    assert_eq!(tier, Some("backend"));
    assert!(doc.contains("labels.team"));

    // A wrong type is an error that says which value, what's wrong, and
    // where the value is written.
    let err = doc.get_as::<u32>("name").unwrap_err();
    assert_eq!(err.kind(), ErrorKind::Type);
    println!("rejected: {err}");
    assert_eq!(
        err.to_string(),
        "`name`: expected an integer, found a string at line 2, column 7"
    );

    // Edit by path. Each edit changes only its own entry: the comments,
    // blank lines and quoting of everything else stay as they were.
    doc.set("version", "1.5.0")?; // keeps `# bump on release`
    doc.set("replicas", 3)?;
    doc.set("labels.region", "eu-west-1")?; // a new entry, at the end
    doc.set("resources.limits.memory", "512Mi")?; // missing mappings are made
    doc.remove("debug")?;
    doc.edit_array("ports", |ports| ports.push(Elem::from(9090)))?;
    assert!(!doc.insert("name", "other")?); // `insert` never replaces
    // A string that would read back as another type is quoted.
    doc.set("labels.cost-center", "1042")?;

    let written = doc.to_string();
    print!("{written}");
    assert_eq!(
        written,
        "\
# Service settings
name: checkout
version: 1.5.0      # bump on release
replicas: 3
labels:
  team: payments
  tier: backend
  region: eu-west-1
  cost-center: \"1042\"
ports: [8080, 8443, 9090]
resources:
  limits:
    memory: 512Mi
"
    );
    Ok(())
}
