//! Read YAML into your own types with serde, and write them back: one
//! document, a whole Kubernetes manifest, or one part of a document.
//!
//! ```sh
//! cargo run -p forgo_lib_yaml --example serde_manifests --features serde
//! ```

use forgo_lib_yaml::{Document, ErrorKind, Stream};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// A Compose file's services, which share settings through a `<<` merge
/// key.
#[derive(Debug, PartialEq, Deserialize, Serialize)]
struct Compose {
    services: BTreeMap<String, Service>,
}

#[derive(Debug, PartialEq, Deserialize, Serialize)]
struct Service {
    image: String,
    restart: String,
    #[serde(default)]
    ports: Vec<String>,
    // A missing key reads as `None`. `None` is written as `null`, unless
    // it's skipped.
    #[serde(skip_serializing_if = "Option::is_none")]
    replicas: Option<u32>,
}

const COMPOSE: &str = "\
x-defaults: &defaults
  restart: always
services:
  web:
    <<: *defaults
    image: nginx:1.27
    ports: [\"80:80\", \"443:443\"]
    replicas: 2
  worker:
    <<: *defaults
    image: registry.example.com/worker:1.4.0
";

/// The parts of a Kubernetes object this program needs.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Object {
    kind: String,
    metadata: Metadata,
}

#[derive(Debug, Deserialize)]
struct Metadata {
    name: String,
}

const MANIFEST: &str = "\
apiVersion: apps/v1
kind: Deployment
metadata:
  name: web
---
apiVersion: v1
kind: Service
metadata:
  name: web
";

/// Borrows its strings from the document instead of copying them.
#[derive(Debug, Deserialize)]
struct Image<'a> {
    image: &'a str,
}

fn main() -> Result<(), forgo_lib_yaml::Error> {
    // Text straight into your types; aliases and merge keys apply.
    let compose: Compose = forgo_lib_yaml::from_str(COMPOSE)?;
    println!("{compose:#?}");
    let worker = &compose.services["worker"];
    assert_eq!((worker.restart.as_str(), worker.replicas), ("always", None));
    assert_eq!(compose.services["web"].ports, ["80:80", "443:443"]);

    // Every document of a stream.
    let objects: Vec<Object> = forgo_lib_yaml::from_str_all(MANIFEST)?;
    let names: Vec<String> = objects
        .iter()
        .map(|o| format!("{}/{}", o.kind, o.metadata.name))
        .collect();
    assert_eq!(names, ["Deployment/web", "Service/web"]);
    // From a parsed stream, the same, one document at a time.
    let stream = Stream::parse(MANIFEST)?;
    let service: Object = forgo_lib_yaml::from_document(&stream[1])?;
    assert_eq!(service.kind, "Service");

    // From a parsed document, your types can borrow its strings, and read
    // one part of it.
    let doc = Document::parse(COMPOSE)?;
    let web: Image = forgo_lib_yaml::from_value(doc.get("services.web").unwrap())?;
    assert_eq!(web.image, "nginx:1.27");

    // Back to YAML. The merge key was applied, so each service has its
    // own `restart`.
    let written = forgo_lib_yaml::to_string(&compose)?;
    print!("{written}");
    assert_eq!(
        written,
        "\
services:
  web:
    image: nginx:1.27
    restart: always
    ports:
      - 80:80
      - 443:443
    replicas: 2
  worker:
    image: registry.example.com/worker:1.4.0
    restart: always
    ports: []
"
    );
    assert_eq!(forgo_lib_yaml::from_str::<Compose>(&written)?, compose);

    // An error says which value, and where it is in the text.
    let err = forgo_lib_yaml::from_str::<Compose>(&COMPOSE.replace("replicas: 2", "replicas: two"))
        .unwrap_err();
    println!("rejected: {err}");
    assert_eq!(err.kind(), ErrorKind::Type);
    assert_eq!(
        err.path().map(|p| p.to_string()).as_deref(),
        Some("services.web.replicas")
    );
    assert_eq!((err.line(), err.column()), (Some(8), Some(15)));

    // One document is expected: `from_str_all` reads a stream.
    let err = forgo_lib_yaml::from_str::<Object>(MANIFEST).unwrap_err();
    assert_eq!(err.kind(), ErrorKind::MultipleDocuments);
    Ok(())
}
