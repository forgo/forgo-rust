//! Build YAML in code: mappings, sequences, comments, styles and anchors.
//!
//! ```sh
//! cargo run -p forgo_lib_yaml --example fluent_builders
//! ```

use forgo_lib_yaml::{Document, Elem, Mapping, Node};

fn main() {
    // Values convert into elements: strings, numbers, booleans, `Option`s
    // (`None` is a null), and iterators of them (a sequence).
    let mut logging = Mapping::new();
    logging.set("level", "info");
    logging.set("json", true);

    // Presentation is added with `with_*`: comments, anchors, tags, styles.
    let mut defaults = Mapping::new();
    defaults.set(
        "restart",
        Elem::from("always").with_trailing_comment("survive reboots"),
    );
    defaults.set("logging", logging);

    let mut web = Mapping::new();
    // `<<: *defaults` merges the anchored mapping (YAML's merge key).
    web.push("<<", Node::Alias("defaults".into()));
    web.set("image", "nginx:1.27");
    web.set("ports", Elem::from_iter(["80:80", "443:443"]).prefer_flow());
    web.set("replicas", 3);
    web.set("memory", 0.5);

    let mut services = Mapping::new();
    services.set("web", web);

    let mut root = Mapping::new();
    root.set("x-defaults", Elem::from(defaults).with_anchor("defaults"));
    root.set(
        "services",
        Elem::from(services).with_leading_comment("One service per entry"),
    );

    let doc = Document::new(root);
    let written = doc.to_string();
    print!("{written}");
    assert_eq!(
        written,
        "\
x-defaults: &defaults
  restart: always # survive reboots
  logging:
    level: info
    json: true
# One service per entry
services:
  web:
    <<: *defaults
    image: nginx:1.27
    ports: [80:80, 443:443]
    replicas: 3
    memory: 0.5
"
    );

    // It reads back with the same values.
    let back = Document::parse(&written).unwrap();
    let ports: Vec<String> = back.get_as("services.web.ports").unwrap();
    assert_eq!(ports, ["80:80", "443:443"]);
    assert_eq!(back.get_as::<f64>("services.web.memory").unwrap(), 0.5);

    // A value's `Display` is YAML in flow style.
    let web = doc.get("services.web").unwrap();
    println!("{web}");
    assert_eq!(
        web.to_string(),
        "{<<: *defaults, image: nginx:1.27, ports: [80:80, 443:443], replicas: 3, memory: 0.5}"
    );
}
