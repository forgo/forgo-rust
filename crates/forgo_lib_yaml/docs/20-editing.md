# Editing

Change a document where it is written; everything else in it stays.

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
