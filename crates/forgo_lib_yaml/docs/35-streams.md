# Streams and events

## Streams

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

## Large streams on several threads

A large stream parses on several threads with
`Stream::parse_with(text, &ParseOptions::default().with_threads(0))` (0:
every core). The text is cut before document markers (`---` lines can't
be inside a node), the pieces are parsed at once, and the result is the
same as on one thread, errors included: about three times as fast on
eight cores for a Kubernetes manifest of 800 documents.

## Events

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
