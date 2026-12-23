# Reading

Parse a document, then read values by path, as the Rust types you want.

```rust
use forgo_lib_yaml::Document;

let doc = Document::parse("\
name: checkout
version: 1.10
replicas: 3
ports: [8080, 8443]
labels:
  team: payments
")?;

// Values by path: dotted keys, with [N] for an item.
assert_eq!(doc.get("labels.team").and_then(|v| v.as_str()), Some("payments"));
assert_eq!(doc.get("ports[1]").and_then(|v| v.as_i64()), Some(8443));

// Read straight into Rust types; `Option` for what may be missing.
let replicas: u32 = doc.get_as("replicas")?;
let ports: Vec<u16> = doc.get_as("ports")?;
let debug: Option<bool> = doc.get_as("debug")?;
assert_eq!((replicas, ports, debug), (3, vec![8080, 8443], None));

// A plain scalar reads as a string as it was written: `1.10`, not 1.1.
assert_eq!(doc.get_as::<&str>("version")?, "1.10");
# Ok::<(), forgo_lib_yaml::Error>(())
```

- A path is a string (`spec.replicas`, `steps[0].uses`, `jobs.*.runs-on`),
  keys as they are with no syntax (`["metadata", "labels"]`), or a
  [`Path`] built in code. A key with dots, spaces or other punctuation is
  quoted: `metadata.labels."app.kubernetes.io/name"`.
- `get` on a document or a value takes a path; a `Map`'s `get` takes one
  key, as a map does (`labels.get("app.kubernetes.io/name")`).
- `*` matches every value of a mapping or item of a sequence;
  `select` gives every match with its path.
- `as_str` is a string's text, and `None` for anything else, `1.10`
  included. `get_as::<&str>` (or `String`) reads any scalar but a null as
  its text, and `get_as::<Vec<String>>` a list of them: `[3.9, 3.10]`
  gives `["3.9", "3.10"]`.
- Plain scalars are typed by the YAML 1.2 core schema (`0x1F` is an
  integer, `True` a boolean, `~` a null). Quoted and block scalars are
  always strings, and tags such as `!!str` override.
- A key repeated in a mapping reads as its last entry;
  `Document::check_unique_keys` enforces the spec's uniqueness rule when
  you want it.
- Reads see the values YAML means: an alias reads as the node it names,
  and a `<<` merge key adds the entries of the mappings it names (the
  mapping's own keys win). `get` gives a `Value`, a view of the
  document; `as_map` and `as_seq` give its collections.
- Reading into a Rust type copies what aliases name, at most a million
  nodes in all, so a few lines can't expand into a huge value.

```rust
use forgo_lib_yaml::Document;

let doc = Document::parse("\
x-defaults: &defaults
  restart: always
  image: app:1.0
services:
  web:
    <<: *defaults
    image: app:1.1
")?;
let web = doc.get("services.web").and_then(|v| v.as_map()).unwrap();
assert_eq!(web.get("restart").and_then(|v| v.as_str()), Some("always"));
assert_eq!(web.get("image").and_then(|v| v.as_str()), Some("app:1.1"));
let keys: Vec<String> = web.keys().map(|k| k.to_string()).collect();
assert_eq!(keys, ["restart", "image"]);
# Ok::<(), forgo_lib_yaml::Error>(())
```

Mappings and sequences iterate in order. `doc.root()` is the document's
root as a value; `root().elem()` is the tree as written, with comments,
styles and spans. A `Value` isn't an enum, since it resolves aliases: its
`as_*` accessors and `type_name` say what it is, and `node()` gives the
`Node` enum to `match` on.

```rust
use forgo_lib_yaml::Document;

let doc = Document::parse("\
jobs:
  test: {runs-on: ubuntu-latest}
  lint: {runs-on: macos-latest, timeout-minutes: 5}
")?;
for (name, job) in doc.get("jobs").and_then(|v| v.as_map()).unwrap() {
    let runner: &str = job.get_as("runs-on")?;
    let timeout: Option<u32> = job.get_as("timeout-minutes")?;
    println!("{name}: {runner}, {} minutes", timeout.unwrap_or(360));
}
// With a wildcard, each match comes with its path.
let jobs: Vec<String> = doc
    .select("jobs.*")
    .filter_map(|(path, _)| path.last_key().map(str::to_string))
    .collect();
assert_eq!(jobs, ["test", "lint"]);
# Ok::<(), forgo_lib_yaml::Error>(())
```

[`Path`]: https://docs.rs/forgo_lib_yaml/latest/forgo_lib_yaml/struct.Path.html
