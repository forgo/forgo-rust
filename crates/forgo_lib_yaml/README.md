# forgo_lib_yaml

YAML 1.2.2 for Rust: read documents by path, edit them in place keeping
every comment, build them in code, and write them; with serde, straight
into your types. No required dependencies (serde is optional), no
`unsafe`.

- **Complete.** Passes all 402 cases of the official
  [yaml-test-suite](https://github.com/yaml/yaml-test-suite) with exact
  results, plus the YAML 1.2.2 rules the suite skips
  ([COMPLIANCE.md](COMPLIANCE.md)).
- **Edits keep the file.** Untouched documents write back byte for byte,
  and an edit rewrites only what changed. Comments, blank lines,
  indentation and quoting everywhere else stay as they were.
- **Fast.** The fastest Rust YAML loader on every input tested
  ([How it compares](#how-it-compares)).
- **Errors say what and where:** a kind, a message, and a line and
  column, or the path of the value.

## Install

```sh
cargo add forgo_lib_yaml                    # documents, paths, editing
cargo add forgo_lib_yaml --features serde   # and Rust types through serde
```

## Quick start

```rust
use forgo_lib_yaml::Document;

// Read a value.
let doc = Document::parse("spec:\n  replicas: 3\n")?;
let replicas: u32 = doc.get_as("spec.replicas")?;
assert_eq!(replicas, 3);

// Edit and write: only the edited text changes.
let mut doc = Document::parse("image: app:1.0   # pinned by CD\n")?;
doc.set("image", "app:1.1")?;
assert_eq!(doc.to_string(), "image: app:1.1   # pinned by CD\n");
# Ok::<(), forgo_lib_yaml::Error>(())
```

With `serde`, `forgo_lib_yaml::from_str::<YourType>(text)` reads straight
into your types, and `edit_file_in_place(path, |doc| ...)` edits a file
on disk ([Edit](#edit), [serde](#serde)).

## Read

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

### Streams

A file of several documents (separated by `---`) is a `Stream`.
`Document::parse` refuses one, so a multi-document file is never read,
edited and written back as just its first document.

```rust
use forgo_lib_yaml::Stream;

let mut stream = Stream::parse("kind: Deployment\nreplicas: 2\n---\nkind: Service\n")?;
for doc in stream.iter_mut() {
    if doc.get("kind").and_then(|v| v.as_str()) == Some("Deployment") {
        doc.set("replicas", 3)?;
    }
}
assert_eq!(stream.to_string(), "kind: Deployment\nreplicas: 3\n---\nkind: Service\n");
# Ok::<(), forgo_lib_yaml::Error>(())
```

Documents that don't change are written back byte for byte.
`edit_stream_in_place` edits a multi-document file in place. A document
with no content (a `---` with nothing after it, or only comments, as Helm
writes) is a null, and reads below it find nothing; `from_str_all` skips
such documents.

### Events

`syntax::events` parses without building a tree, with the source span of
each event. Values borrow from the input unless escapes or folding change
them.

```rust
use forgo_lib_yaml::syntax::{events, Event};

let mut scalars = Vec::new();
for item in events("a: [1, 'two']\n") {
    let (event, span) = item?;
    if let Event::Scalar { value, .. } = event {
        scalars.push((value.into_owned(), span.start.col));
    }
}
assert_eq!(scalars, [("a".to_string(), 0), ("1".into(), 4), ("two".into(), 7)]);
# Ok::<(), forgo_lib_yaml::Error>(())
```

`Events::comments` gives the comments. An event displays in the
yaml-test-suite notation (`=VAL :a`); in this repository, `cargo run -p
forgo_lib_yaml --example events -- file.yaml` prints a file's events that
way.

## Edit

```rust
use forgo_lib_yaml::{Document, Mapping};

let mut doc = Document::parse("\
image: nginx:1.27    # pinned
replicas: 2

env:
  - name: MODE
    value: production
")?;

doc.set("image", "nginx:1.28")?;
doc.edit_array("env", |env| {
    env.push(Mapping::from_iter([("name", "LOG"), ("value", "info")]).into());
})?;
doc.set("resources.limits.memory", "512Mi")?;

// Only the changed value and the new lines differ from the input.
assert_eq!(doc.to_string(), "\
image: nginx:1.28    # pinned
replicas: 2

env:
  - name: MODE
    value: production
  - name: LOG
    value: info
resources:
  limits:
    memory: 512Mi
");
# Ok::<(), forgo_lib_yaml::Error>(())
```

- `set` replaces a value (keeping its comments, anchor and quoting) or
  adds it, making the mappings on the way; `insert` only adds;
  `remove` takes an entry out with its comments (above it, and on its
  line).
- `edit_array` changes a sequence as a list; `edit_string_set` keeps one
  sorted and without duplicates.
- With a wildcard, an edit changes every match, or none if one fails:
  `doc.set("jobs.*.runs-on", "ubuntu-24.04")`.
- `get_mut` and `select_mut` hand out the elements to change in place.
- To change only some matches, read first, then edit: collect the paths
  `select` gives (a document can't be edited while it's being read), or
  change the elements `select_mut` gives.
- A failed edit changes nothing.
- Edits never go through an alias (that would change every place using
  it) or a merge key: `set` on a merged key adds the mapping's own entry.
- New strings that YAML 1.1 readers (kubectl, PyYAML) would read as
  something else are quoted: `"no"`, `"on"`, `"y"`, `"12:30"`. Text you
  didn't change stays as it is written.

```rust
use forgo_lib_yaml::Document;

let mut doc = Document::parse("\
steps:
  - uses: actions/checkout@v4
  - uses: actions/cache@v4
  - uses: actions/checkout@v4
    with: {fetch-depth: 0}
")?;
let checkouts: Vec<_> = doc
    .select("steps[*].uses")
    .filter(|(_, uses)| uses.as_str() == Some("actions/checkout@v4"))
    .map(|(path, _)| path)
    .collect();
for path in checkouts {
    doc.set(&path, "actions/checkout@v5")?;
}
assert_eq!(doc.select("steps[*].uses").filter(|(_, u)| u.as_str() == Some("actions/checkout@v5")).count(), 2);
# Ok::<(), forgo_lib_yaml::Error>(())
```

`edit_file_in_place` reads a file, runs your edits and writes it back
only if it changed: atomically (a temporary file renamed over it), with
its permissions, through a symbolic link to the file it points to. It
refuses an edit that can't keep the file's layout rather than reformat
the file (`reformat()` asks for that, so it is allowed).

```rust,no_run
use forgo_lib_yaml::edit_file_in_place;

edit_file_in_place(".github/workflows/ci.yaml", |doc| {
    doc.set("jobs.*.runs-on", "ubuntu-24.04")
})?;
# Ok::<(), forgo_lib_yaml::Error>(())
```

## Write

```rust
use forgo_lib_yaml::{Document, Elem, Mapping};

let mut root = Mapping::new();
root.set("name", "demo");
root.set("ports", Elem::from_iter([80, 443]));
root.set("motd", Elem::from("Hello,\nworld!\n").with_trailing_comment("shown at login"));
assert_eq!(Document::new(root).to_string(), "\
name: demo
ports:
  - 80
  - 443
motd: | # shown at login
  Hello,
  world!
");
```

The emitter quotes a string only when it has to (`"true"`, `"1.10"`),
picks a block scalar for multi-line text, and writes floats so they read
back as the same float (`1.0`, `.inf`). `with_style`, `prefer_flow` and
`prefer_quoted` ask for a specific style; `with_anchor`, `with_tag` and
the comment builders add the rest.

| Part of the document | Written as |
|---|---|
| untouched document | its source text, byte for byte |
| unchanged entry | its source text, with comments and blank lines |
| changed scalar | new text in place; the rest of the line stays |
| new or rewritten entry | in the file's indentation style |
| emptied block list or mapping | `[]` or `{}` in its place |
| built in code, or `reformat()` | the emitter's layout |

The emitter indents by two spaces, writes `- key: value` items compactly
and keeps each node's comments, quoting, block style, anchors, tags and
spellings (`~`, `True`, `0x1F`). Every edit is checked: the output must
read back as the edited document, or the whole document is rendered
instead. A value replaced in place is checked on its own, so changing
values costs no second parse; other edits parse the edited document
again (only it, in a stream). `to_string_preserving` returns an error
instead of rendering, for tools that must never reformat a file.

## serde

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

## Threads

Every type is `Send` and `Sync`: a parsed `Document` can be read from many
threads at once, without locks; nothing is shared between documents.

A large stream parses on several threads with
`Stream::parse_with(text, &ParseOptions::default().with_threads(0))` (0:
every core). The text is cut before document markers (`---` lines can't
be inside a node), the pieces are parsed at once, and the result is the
same as on one thread, errors included: about three times as fast on
eight cores for a Kubernetes manifest of 800 documents.

## Errors

One [`Error`] type for everything: a kind ([`ErrorKind`]), a message, and
where. In a document's text, the line and column; about a value, its
path, and the line and column where it is written; from a file, the
file.

```rust
use forgo_lib_yaml::{Document, ErrorKind};

let err = Document::parse("labels: {app: web\nimage: nginx\n").unwrap_err();
assert_eq!(err.kind(), ErrorKind::Syntax);
assert_eq!((err.line(), err.column()), (Some(2), Some(1)));
assert_eq!(
    err.with_file("deploy.yaml").to_string(),
    "deploy.yaml:2:1: a line inside the `{` at line 1, column 9 must be indented more than the block around it (is its closing `}` missing?)"
);

let doc = Document::parse("replicas: three\n")?;
let err = doc.get_as::<u32>("replicas").unwrap_err();
assert_eq!(err.kind(), ErrorKind::Type);
assert_eq!(err.to_string(), "`replicas`: expected an integer, found a string at line 1, column 11");
# Ok::<(), forgo_lib_yaml::Error>(())
```

`Document::read`, `Stream::read`, `edit_file_in_place` and
`edit_stream_in_place` add the file to every error, and an I/O error is
the `source()` of an `ErrorKind::Io` error.

| Kinds | When |
|---|---|
| `Syntax`, `Encoding` (not UTF-8, UTF-16 or UTF-32), `Depth`, `Alias` (an alias without its anchor), `MultipleDocuments` (more than one document where one is expected) | parsing |
| `Path` (not a path), `NotFound`, `Type` (a value of another type, there or on the way), `Alias` (copying more than a million nodes through aliases) | reading and editing by path |
| `Duplicate` | `Document::check_unique_keys` |
| `Unsupported` (an edit that can't keep the layout, where it must), `Verify` (an edit that didn't read back as intended: a bug) | editing |
| `Io`, `Custom` | files; your own (`Error::custom`) |

## Limits and spec choices

- `Document::from_slice` and `syntax::events_from_bytes` read UTF-8,
  UTF-16 or UTF-32, with or without a byte order mark (spec §5.2).
- `ParseOptions::with_max_depth(n)` (512 by default) turns hostile
  nesting into an error instead of a stack overflow.

## How it compares

Every Rust YAML library in use on crates.io, measured on November 23,
2026 by [forgo_lib_yaml_bench](https://github.com/forgo/forgo-rust/tree/main/crates/forgo_lib_yaml_bench). The full tables
are in [RESULTS.md](https://github.com/forgo/forgo-rust/blob/main/crates/forgo_lib_yaml_bench/RESULTS.md).

### Compliance

Share of the 402 official test cases passed, counting every check that
applies: accept or reject, the loaded data, and a write and re-read.

| Library | Version | Suite | Keeps comments | Edits keep layout |
|---|---|--:|:-:|:-:|
| **forgo_lib_yaml** | 0.0.0 | **100%** | ✓ | ✓ |
| yaml-rust2 | 0.13.2 | 99.8% | — | — |
| noyalib | 0.0.63 | 99.8% | `cst` | `cst` |
| yaml-edit | 0.3.6 | 99.8% | ✓ | ✓ |
| saphyr | 0.4.0 | 96.3% | — | — |
| serde-saphyr | 2.2.0 | 95.8% | per value | — |
| yaml-rust | 0.4.5 | 82.8% | — | — |
| rust-yaml | 1.1.0 | 82.3% | partly | — |
| serde_yaml ¹ | 0.9.34 | 80.3% | — | — |
| yaml-peg | 1.0.9 | 41.8% | — | — |

¹ serde_yaml_ng 0.10.0, serde_norway 0.9.42 and yaml_serde 0.10.7 share
its parser (libyaml) and score the same.

- Only forgo_lib_yaml reproduces the suite's expected parse events
  exactly: 308 of 308, against 269 for granit-parser and 252 for libyaml.
  yaml-rust2 and saphyr-parser match at the data level, but their event
  APIs omit anchor names and styles.
- Other languages, same checks: yaml (JavaScript) 96.5%, js-yaml 92.5%,
  ruamel.yaml 80.3%, go-yaml 76.4%, PyYAML 74.1%.

### Performance

The same inputs for every library, release builds, each number the
median of 11 runs in a fresh process, on an Apple M2 Max with Rust
1.97.1. MB is 10⁶ bytes.

Loading 800 Kubernetes manifests (0.70 MB) into each library's tree:

| Library | Load MB/s | 1 KB µs | Allocs | Heap MB | Emit MB/s |
|---|--:|--:|--:|--:|--:|
| **forgo_lib_yaml** | **50.8** | **17.3** | **73k** | 8.7 | **330** |
| noyalib | 41.0 | 23.8 | 130k | 12.3 | 135 |
| saphyr | 40.2 | 23.2 | 123k | 11.6 | 198 |
| yaml-rust2 | 39.8 | 25.7 | 314k | 8.7 | 167 |
| yaml-rust | 39.1 | 24.2 | 195k | 10.1 | 211 |
| yaml-edit | 31.7 | 38.1 | 271k | 17.5 | — |
| serde_yaml ¹ | 31.0 | 30.5 | 366k | 10.2 | 63.3 |
| serde-saphyr | 19.7 | 46.2 | 86k | **4.7** | 131 |

- **Load**: parse into the library's tree. forgo_lib_yaml is also
  fastest on the other inputs: CI workflows 56.9, deep nesting 194, long
  scalars 493, flow-heavy 27.5 MB/s.
- **1 KB**: microseconds to load one small manifest.
- **Allocs** and **Heap**: allocations and peak heap during one load.
  serde-saphyr keeps data only; forgo_lib_yaml's tree also keeps every
  comment, style and source position.
- **Emit**: rendering the tree as YAML, in MB of output per second.
  Writing back an untouched parsed document copies its source, at 3,190
  MB/s.

Parsing to events (no tree), MB/s:

| Library | k8s | CI | deep | long | flow |
|---|--:|--:|--:|--:|--:|
| **forgo_lib_yaml** | **85.5** | **98.6** | **289** | **511** | 43.8 |
| libyaml-safer | 71.3 | 78.7 | 130 | 161 | **47.2** |
| yaml-rust | 62.3 | 67.6 | 140 | 235 | 41.1 |
| yaml-rust2 | 61.4 | 67.1 | 200 | 360 | 31.8 |
| libyaml | 59.3 | 66.4 | 127 | 159 | 35.5 |
| saphyr-parser | 54.4 | 60.5 | 120 | 393 | 29.7 |
| granit-parser | 39.3 | 45.3 | 141 | 469 | 23.0 |

Inputs: 800 Kubernetes manifests (0.70 MB), 1,500 CI workflows (0.78
MB), 40 deeply nested blocks (0.64 MB), long scalars of every style (1.45
MB), and 8,000 flow mappings (0.84 MB).

### Testing

```sh
scripts/fetch-yaml-test-suite.sh   # official suite data, pinned (once)
cargo test -p forgo_lib_yaml
```

[tests/README.md](tests/README.md) describes each test.

## Coming from other crates

| With `serde_yaml` / `yaml-rust2` | With forgo_lib_yaml |
|---|---|
| `serde_yaml::from_str::<T>(s)` | `forgo_lib_yaml::from_str::<T>(s)` (`serde` feature) |
| `serde_yaml::Deserializer::from_str(s)`, each document | `forgo_lib_yaml::from_str_all::<T>(s)` |
| `serde_yaml::to_string(&value)` | `forgo_lib_yaml::to_string(&value)` |
| `let v: serde_yaml::Value = serde_yaml::from_str(s)?` | `let doc = Document::parse(s)?` |
| `v["spec"]["replicas"].as_u64()` | `doc.get("spec.replicas").and_then(\|v\| v.as_u64())` |
| `v.apply_merge()?` | nothing: merge keys apply when you read |
| `YamlLoader::load_from_str(s)?` (yaml-rust2) | `Stream::parse(s)?` |
| `YamlEmitter::new(&mut out).dump(&doc)?` | `doc.to_string()` (keeps every comment and blank line) |

## MSRV and license

Rust 1.88 or newer. MIT license.

[`Path`]: https://docs.rs/forgo_lib_yaml/latest/forgo_lib_yaml/struct.Path.html
[`Error`]: https://docs.rs/forgo_lib_yaml/latest/forgo_lib_yaml/struct.Error.html
[`ErrorKind`]: https://docs.rs/forgo_lib_yaml/latest/forgo_lib_yaml/enum.ErrorKind.html
