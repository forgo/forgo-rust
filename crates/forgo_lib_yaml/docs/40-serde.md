# serde

With the `serde` feature (`cargo add forgo_lib_yaml --features serde`),
YAML reads into your types and back:

```rust
# #[cfg(feature = "serde")] {
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Deserialize, Serialize)]
struct Compose {
    services: BTreeMap<String, Service>,
}

#[derive(Deserialize, Serialize)]
struct Service {
    image: String,
    restart: String,
    ports: Vec<String>,
}

let c: Compose = forgo_lib_yaml::from_str("\
x-defaults: &defaults
  restart: always
services:
  web:
    <<: *defaults
    image: nginx:1.27
    ports: [\"80:80\"]
")?;
let web = &c.services["web"];
assert_eq!((web.image.as_str(), web.restart.as_str()), ("nginx:1.27", "always"));

assert_eq!(forgo_lib_yaml::to_string(&c)?, "\
services:
  web:
    image: nginx:1.27
    restart: always
    ports:
      - 80:80
");
# }
# Ok::<(), forgo_lib_yaml::Error>(())
```

- `from_str` deserializes straight from the parser's events, without
  building a tree, and lends strings without escapes from the text;
  `from_str_all` reads every document of a stream (a Kubernetes manifest,
  say). `from_document` and `from_value` deserialize what is already
  parsed, and lend the document's strings.
- Reading follows YAML: aliases expand to the nodes they name, `<<` merge
  keys apply, and plain scalars follow the core schema, while any scalar
  but a null reads into a `String` as written (`version: 1.10` is
  `"1.10"`). Copying through aliases stops at a million nodes, so a few
  lines can't expand into a huge value.
- An enum reads from a string, a mapping with one key, or a node tagged
  with its variant (`!Circle 2.0`).
- `to_string` writes a document, `to_elem` builds an `Elem`. Floats are
  written so they read back as the same float, and strings are quoted
  when they'd read back as something else (`"1.10"`, `"true"`, `"no"`).
  `None` is written as `null`; `#[serde(skip_serializing_if =
  "Option::is_none")]` leaves it out.
  `Document`, `Stream`, `Value`, `Elem` and `Node` are `Serialize`; `Elem`
  and `Node` are `Deserialize`, from any serde data.
- An error names the value, and says where it is: ``"`spec.replicas`:
  invalid type: string "two", expected u32 at line 3, column 13"``.
- The feature depends on `serde_core` only (serde's traits); your
  `#[derive]`s use the same traits.
