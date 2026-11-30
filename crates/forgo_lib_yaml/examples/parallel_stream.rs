//! Parse a large multi-document stream on every core, and check it is the
//! stream one thread parses.
//!
//! ```sh
//! cargo run --release -p forgo_lib_yaml --example parallel_stream
//! ```

use forgo_lib_yaml::{ParseOptions, Stream};
use std::fmt::Write as _;
use std::time::Instant;

/// A manifest of `n` Deployments, about 600 bytes each.
fn manifest(n: usize) -> String {
    let mut text = String::new();
    for i in 0..n {
        let _ = write!(
            text,
            "\
---
# Service {i}
apiVersion: apps/v1
kind: Deployment
metadata:
  name: svc-{i}
  labels: {{app: svc-{i}, tier: backend}}
spec:
  replicas: {replicas}
  selector:
    matchLabels: {{app: svc-{i}}}
  template:
    spec:
      containers:
        - name: app
          image: registry.example.com/svc-{i}:1.{i}.0   # pinned
          args: [\"--port\", \"8080\"]
          resources:
            limits: {{cpu: 500m, memory: 256Mi}}
",
            replicas = i % 5 + 1
        );
    }
    text
}

fn main() -> Result<(), forgo_lib_yaml::Error> {
    let text = manifest(4_000);

    // One thread (the default)...
    let start = Instant::now();
    let one = Stream::parse(&text)?;
    let one_time = start.elapsed();

    // ...and every core (0). Streams under 256 KiB parse on one thread
    // anyway: there, splitting costs more than it saves.
    let threads = std::thread::available_parallelism().map_or(1, usize::from);
    let options = ParseOptions::default().with_threads(0);
    let start = Instant::now();
    let all = Stream::parse_with(&text, &options)?;
    let all_time = start.elapsed();

    println!(
        "{} documents, {:.1} MB: {:.0} ms on one thread, {:.0} ms on {threads}",
        one.len(),
        text.len() as f64 / 1e6,
        one_time.as_secs_f64() * 1e3,
        all_time.as_secs_f64() * 1e3,
    );

    // The same documents, the same text written back.
    assert_eq!(all.len(), 4_000);
    assert_eq!(format!("{all:?}"), format!("{one:?}"));
    assert_eq!(all.to_string(), text);
    let replicas: u32 = all[123].get_as("spec.replicas")?;
    assert_eq!(replicas, 4);

    // And the same errors: a stream with a bad document fails as it would
    // on one thread, at the same place.
    let bad = text.replacen("replicas: 3", "replicas: [3", 1);
    let one_err = Stream::parse(&bad).unwrap_err();
    let all_err = Stream::parse_with(&bad, &options).unwrap_err();
    println!("rejected: {all_err}");
    assert_eq!(all_err, one_err);
    Ok(())
}
