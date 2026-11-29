//! Edit a multi-document Kubernetes manifest in place: bump every image,
//! scale one Deployment, label everything. The documents and lines that
//! don't change stay byte for byte.
//!
//! ```sh
//! cargo run -p forgo_lib_yaml --example kubernetes_stream
//! ```

use forgo_lib_yaml::{Stream, edit_stream_in_place};

const MANIFESTS: &str = "\
# Web front end
apiVersion: apps/v1
kind: Deployment
metadata:
  name: web
  labels: {app: web}
spec:
  replicas: 2
  template:
    spec:
      containers:
        - name: web
          image: registry.example.com/web:1.4.0   # pinned by CD
---
# Its service
apiVersion: v1
kind: Service
metadata:
  name: web
spec:
  ports:
    - port: 80
      targetPort: 8080
---
apiVersion: apps/v1
kind: Deployment
metadata:
  name: worker
spec:
  replicas: 1
  template:
    spec:
      containers:
        - name: worker
          image: registry.example.com/worker:1.4.0
";

/// The release: new image tags, more web replicas, and a label.
fn release(stream: &mut Stream) -> Result<(), forgo_lib_yaml::Error> {
    for doc in stream.iter_mut() {
        let kind: &str = doc.get_as("kind")?;
        let name: String = doc.get_as("metadata.name")?;
        if kind == "Deployment" {
            for (_, image) in doc.select_mut("spec.template.spec.containers[*].image") {
                let repo = image
                    .as_str()
                    .and_then(|i| i.split_once(':'))
                    .map(|(r, _)| r.to_string());
                if let Some(repo) = repo {
                    image.set(format!("{repo}:1.5.0"));
                }
            }
            if name == "web" {
                doc.set("spec.replicas", 3)?;
            }
        }
        doc.set("metadata.labels.env", "production")?;
    }
    Ok(())
}

fn main() -> Result<(), forgo_lib_yaml::Error> {
    // In memory...
    let mut stream = Stream::parse(MANIFESTS)?;
    assert_eq!(stream.len(), 3);
    release(&mut stream)?;
    let written = stream.to_string();
    print!("{written}");
    let expected = MANIFESTS
        .replace(":1.4.0", ":1.5.0")
        .replace("replicas: 2", "replicas: 3")
        .replace("labels: {app: web}", "labels: {app: web, env: production}")
        .replace(
            "  name: web\nspec:\n  ports:",
            "  name: web\n  labels:\n    env: production\nspec:\n  ports:",
        )
        .replace(
            "  name: worker\n",
            "  name: worker\n  labels:\n    env: production\n",
        );
    assert_eq!(written, expected);

    // ...or a file, edited in place: written atomically, and only if
    // something changed.
    let path = std::env::temp_dir().join(format!("kubernetes_stream_{}.yaml", std::process::id()));
    std::fs::write(&path, MANIFESTS).expect("write the example file");
    assert!(edit_stream_in_place(&path, release)?);
    assert_eq!(
        std::fs::read_to_string(&path).expect("read it back"),
        expected
    );
    // Releasing again changes nothing, so the file isn't written.
    assert!(!edit_stream_in_place(&path, release)?);
    std::fs::remove_file(&path).expect("remove the example file");
    Ok(())
}
