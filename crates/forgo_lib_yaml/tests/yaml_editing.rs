//! Format-preserving editing.
//!
//! Untouched documents write back byte for byte (`yaml_test_suite` checks
//! that on the whole official suite). Here each input is edited many ways,
//! one edit at a time, and the output must be exactly the source with only
//! the edited entry changed:
//!
//! - `replace`: a scalar value (in a block collection, or at any depth of
//!   a flow collection) gets a new value: only its text changes;
//! - `delete`: an entry (not the first) of a block collection is removed:
//!   exactly its lines go, with the comments and blank lines above it;
//! - `append`: a block collection gets a new last entry: exactly one new
//!   line, right after the last entry;
//! - `rename`: a plain key whose value is on its line is renamed: only the
//!   key's text changes;
//! - `empty`: a nested block collection loses all its entries: it is
//!   written `[]` or `{}` in its place, and the strict writer
//!   ([`Stream::to_string_preserving`]) accepts the edit.
//!
//! Every output must also read back as the edited documents. Inputs: the
//! files in `tests/editing/` (also with CRLF line breaks, and without a
//! final line break), and every valid case of the official suite when its
//! data is present.

use forgo_lib_yaml::{Document, Elem, ErrorKind, MapKey, Node, Scalar, Stream, Style};
use std::path::Path;

#[derive(Clone, Copy, Debug)]
enum Step {
    /// The value of a mapping entry.
    Value(usize),
    /// A sequence item.
    Item(usize),
}

fn get<'a>(mut e: &'a Elem, path: &[Step]) -> &'a Elem {
    for s in path {
        e = match (s, &e.node()) {
            (Step::Value(i), Node::Map(m)) => &m[*i].1,
            (Step::Item(i), Node::Seq(v)) => &v[*i],
            _ => unreachable!("path follows the tree"),
        };
    }
    e
}

fn get_mut<'a>(mut e: &'a mut Elem, path: &[Step]) -> &'a mut Elem {
    for s in path {
        e = match (s, e.node_mut()) {
            (Step::Value(i), Node::Map(m)) => &mut m[*i].1,
            (Step::Item(i), Node::Seq(v)) => &mut v[*i],
            _ => unreachable!("path follows the tree"),
        };
    }
    e
}

fn block(e: &Elem) -> bool {
    let non_empty = match &e.node() {
        Node::Map(m) => !m.is_empty(),
        Node::Seq(s) => !s.is_empty(),
        _ => false,
    };
    non_empty && e.meta().style() != Some(Style::Flow)
}

/// Paths of the block collections reachable through block collections.
fn collections(e: &Elem, path: &mut Vec<Step>, out: &mut Vec<Vec<Step>>) {
    if !block(e) {
        return;
    }
    out.push(path.clone());
    let children: Vec<(Step, &Elem)> = match &e.node() {
        Node::Map(m) => m
            .iter()
            .enumerate()
            .map(|(i, (_, v))| (Step::Value(i), v))
            .collect(),
        Node::Seq(s) => s
            .iter()
            .enumerate()
            .map(|(i, v)| (Step::Item(i), v))
            .collect(),
        _ => Vec::new(),
    };
    for (step, child) in children {
        path.push(step);
        collections(child, path, out);
        path.pop();
    }
}

/// Paths of the scalars at `e` (itself, or inside it through flow
/// collections; block collections have their own turn).
fn scalar_paths(e: &Elem, path: &mut Vec<Step>, out: &mut Vec<Vec<Step>>) {
    match &e.node() {
        Node::Scalar(_) => out.push(path.clone()),
        Node::Map(m) if !block(e) => {
            for (i, (_, v)) in m.iter().enumerate() {
                path.push(Step::Value(i));
                scalar_paths(v, path, out);
                path.pop();
            }
        }
        Node::Seq(s) if !block(e) => {
            for (i, v) in s.iter().enumerate() {
                path.push(Step::Item(i));
                scalar_paths(v, path, out);
                path.pop();
            }
        }
        _ => {}
    }
}

fn children(e: &Elem) -> Vec<&Elem> {
    match &e.node() {
        Node::Map(m) => m.iter().map(|(_, v)| v).collect(),
        Node::Seq(s) => s.iter().collect(),
        _ => Vec::new(),
    }
}

/// Position after the line break of the line holding the byte before `pos`.
fn line_end_after(text: &str, pos: usize) -> usize {
    if pos == 0 || text.as_bytes()[pos - 1] == b'\n' {
        return pos;
    }
    text[pos..].find('\n').map_or(text.len(), |i| pos + i + 1)
}

fn line_start(text: &str, pos: usize) -> usize {
    text[..pos].rfind('\n').map_or(0, |i| i + 1)
}

/// The node's source range, if it has text.
fn range(e: &Elem) -> Option<std::ops::Range<usize>> {
    e.span().filter(|r| r.end > r.start)
}

/// Ends in a `|+` or `>+` block scalar (whose trailing blank lines are
/// content, so they belong to it).
fn ends_with_keep(e: &Elem) -> bool {
    match &e.node() {
        Node::Map(m) if block(e) => m.last().is_some_and(|(_, v)| ends_with_keep(v)),
        Node::Seq(s) if block(e) => s.last().is_some_and(ends_with_keep),
        _ => matches!(
            e.meta().style(),
            Some(Style::Literal(h) | Style::Folded(h)) if h.chomping == forgo_lib_yaml::Chomping::Keep
        ),
    }
}

/// Removing an anchor would leave its aliases dangling.
fn has_anchor(e: &Elem) -> bool {
    e.meta().anchor().is_some()
        || match &e.node() {
            Node::Map(m) => m
                .iter()
                .any(|(k, v)| has_anchor(v) || matches!(k, MapKey::Complex(k) if has_anchor(k))),
            Node::Seq(s) => s.iter().any(has_anchor),
            _ => false,
        }
}

struct Run<'a> {
    name: &'a str,
    docs: Stream,
    edits: usize,
    failures: Vec<String>,
}

impl Run<'_> {
    /// Apply `edit` to a copy of document `d` and compare the output with
    /// `expected`.
    fn check(
        &mut self,
        kind: &str,
        d: usize,
        path: &[Step],
        expected: String,
        edit: impl FnOnce(&mut Document),
    ) {
        self.edits += 1;
        let mut docs = self.docs.clone();
        edit(&mut docs[d]);
        let out = docs.to_string();
        if out != expected {
            self.failures.push(format!(
                "{} {kind} doc {d} {path:?}:\n  expected {expected:?}\n  got      {out:?}",
                self.name
            ));
            return;
        }
        match Stream::parse(&out) {
            Ok(back) if back == docs => {}
            Ok(_) => self.failures.push(format!(
                "{} {kind} doc {d} {path:?}: reads back differently",
                self.name
            )),
            Err(e) => self.failures.push(format!(
                "{} {kind} doc {d} {path:?}: output doesn't parse: {e}",
                self.name
            )),
        }
    }
}

/// Give the scalar at `path` a new value: only its text may change.
fn replace(run: &mut Run, text: &str, d: usize, path: Vec<Step>) {
    let v = get(run.docs[d].root().elem(), &path);
    let (Node::Scalar(_), Some(r)) = (&v.node(), range(v)) else {
        return;
    };
    let quoted = match v.meta().style() {
        Some(Style::Plain) => "edited",
        Some(Style::SingleQuoted) => "'edited'",
        Some(Style::DoubleQuoted) => "\"edited\"",
        _ => return,
    };
    if v.meta().anchor().is_some() || v.meta().tag().is_some() {
        return;
    }
    let expected = format!("{}{quoted}{}", &text[..r.start], &text[r.end..]);
    let p = path.clone();
    run.check("replace", d, &path, expected, move |doc| {
        let e = get_mut(doc.root_mut(), &p);
        *e.node_mut() = Node::Scalar(Scalar::Str("edited".into()));
        e.meta_mut().set_spelling(None);
    });
}

fn edit_all(name: &str, text: &str) -> (usize, Vec<String>) {
    let docs = match Stream::parse(text) {
        Ok(d) => d,
        Err(_) => return (0, Vec::new()),
    };
    let mut run = Run {
        name,
        docs,
        edits: 0,
        failures: Vec::new(),
    };
    let nl = if text.contains("\r\n") { "\r\n" } else { "\n" };
    for d in 0..run.docs.len() {
        // A flow root (a JSON-style document): its scalars, at any depth.
        let root = run.docs[d].root().elem();
        if !block(root) && !matches!(root.node(), Node::Scalar(_)) {
            let mut targets = Vec::new();
            scalar_paths(root, &mut Vec::new(), &mut targets);
            for path in targets {
                replace(&mut run, text, d, path);
            }
        }
        let mut paths = Vec::new();
        collections(run.docs[d].root().elem(), &mut Vec::new(), &mut paths);
        for cpath in paths {
            let c = get(run.docs[d].root().elem(), &cpath).clone();
            let kids = children(&c);
            let step = |i: usize| match c.node() {
                Node::Map(_) => Step::Value(i),
                _ => Step::Item(i),
            };

            // replace: each scalar value of this block collection, and each
            // scalar at any depth of a flow collection it holds
            let mut targets = Vec::new();
            for (i, v) in kids.iter().enumerate() {
                let mut path = cpath.clone();
                path.push(step(i));
                scalar_paths(v, &mut path, &mut targets);
            }
            for path in targets {
                replace(&mut run, text, d, path);
            }

            // delete
            for i in 1..kids.len() {
                let (prev, cur) = (kids[i - 1], kids[i]);
                let (Some(a), Some(b)) = (range(prev), range(cur)) else {
                    continue;
                };
                if ends_with_keep(prev) || ends_with_keep(cur) || has_anchor(cur) {
                    continue;
                }
                if let Node::Map(m) = &c.node()
                    && matches!(&m[i].0, MapKey::Complex(k) if k.span().is_some_and(|r| r.start < a.end))
                {
                    continue;
                }
                let (a, b) = (line_end_after(text, a.end), line_end_after(text, b.end));
                let expected = format!("{}{}", &text[..a], &text[b..]);
                let p = cpath.clone();
                run.check("delete", d, &cpath, expected, move |doc| {
                    match get_mut(doc.root_mut(), &p).node_mut() {
                        Node::Map(m) => drop(m.remove_at(i)),
                        Node::Seq(s) => drop(s.remove(i)),
                        _ => unreachable!(),
                    }
                });
            }

            // append
            let last = kids[kids.len() - 1];
            if let (Some(r), Some(cr)) = (range(last), c.span())
                && c.meta().anchor().is_none()
                && c.meta().tag().is_none()
                && !ends_with_keep(last)
            {
                let col = cr.start - line_start(text, cr.start);
                let line = match c.node() {
                    Node::Map(_) => format!("{}added: value{nl}", " ".repeat(col)),
                    _ => format!("{}- added{nl}", " ".repeat(col)),
                };
                let at = line_end_after(text, r.end);
                let expected = if at == text.len() && !text.ends_with('\n') {
                    format!("{text}{nl}{line}")
                } else {
                    format!("{}{line}{}", &text[..at], &text[at..])
                };
                let p = cpath.clone();
                run.check("append", d, &cpath, expected, move |doc| {
                    match get_mut(doc.root_mut(), &p).node_mut() {
                        Node::Map(m) => m.push(
                            MapKey::from("added"),
                            Elem::string("value").with_style(Style::Plain),
                        ),
                        Node::Seq(s) => s.push(Elem::string("added").with_style(Style::Plain)),
                        _ => unreachable!(),
                    }
                });
            }

            // rename
            if let Node::Map(m) = &c.node() {
                for (i, (k, v)) in m.iter().enumerate() {
                    let (MapKey::Str(k), Some(r)) = (k, range(v)) else {
                        continue;
                    };
                    let ls = line_start(text, r.start);
                    let Some(colon) = text[ls..r.start].rfind(':').map(|c| ls + c) else {
                        continue;
                    };
                    let key_end = ls + text[ls..colon].trim_end_matches([' ', '\t']).len();
                    if k.is_empty()
                        || key_end < k.len()
                        || text.get(key_end - k.len()..key_end) != Some(k.as_str())
                    {
                        continue;
                    }
                    if !text[colon + 1..r.start]
                        .trim_matches([' ', '\t'])
                        .is_empty()
                    {
                        continue;
                    }
                    let expected =
                        format!("{}renamed{}", &text[..key_end - k.len()], &text[key_end..]);
                    let p = cpath.clone();
                    run.check("rename", d, &cpath, expected, move |doc| {
                        if let Node::Map(m) = get_mut(doc.root_mut(), &p).node_mut() {
                            m[i].0 = MapKey::from("renamed");
                        }
                    });
                }
            }
        }
    }
    (run.edits, run.failures)
}

fn inputs() -> Vec<(String, String)> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests");
    let mut out = Vec::new();
    for name in ["k8s.yaml", "workflow.yaml", "compose.yaml", "package.json"] {
        let text = std::fs::read_to_string(dir.join("editing").join(name)).unwrap();
        out.push((format!("{name} (CRLF)"), text.replace('\n', "\r\n")));
        out.push((
            format!("{name} (no final line break)"),
            text.trim_end_matches('\n').to_string(),
        ));
        out.push((name.to_string(), text));
    }
    let suite = dir.join("yaml-test-suite-data");
    if let Ok(entries) = std::fs::read_dir(&suite) {
        let mut cases: Vec<_> = entries.flatten().map(|e| e.path()).collect();
        cases.sort();
        for case in cases {
            // `name/` and `tags/` index the cases again by symlinks.
            if case.ends_with("name") || case.ends_with("tags") {
                continue;
            }
            let mut dirs = vec![case.clone()];
            if let Ok(sub) = std::fs::read_dir(&case) {
                let mut sub: Vec<_> = sub
                    .flatten()
                    .map(|e| e.path())
                    .filter(|p| p.is_dir())
                    .collect();
                sub.sort();
                dirs.extend(sub);
            }
            for d in dirs {
                let (input, error) = (d.join("in.yaml"), d.join("error"));
                if input.exists()
                    && !error.exists()
                    && let Ok(text) = std::fs::read_to_string(&input)
                {
                    let id = d.strip_prefix(&suite).unwrap().display().to_string();
                    out.push((format!("suite {id}"), text));
                }
            }
        }
    }
    out
}

#[test]
fn edits_change_only_the_edited_entry() {
    let mut total = 0;
    let mut failures = Vec::new();
    let inputs = inputs();
    for (name, text) in &inputs {
        let (n, f) = edit_all(name, text);
        total += n;
        failures.extend(f);
    }
    println!(
        "editing: {total} edits on {} inputs, {} failures",
        inputs.len(),
        failures.len()
    );
    assert!(
        failures.is_empty(),
        "{} of {total} edits changed more than the edited entry:\n{}",
        failures.len(),
        failures
            .iter()
            .take(25)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
}

/// Empty each nested block collection of each document, one at a time:
/// the strict writer must keep the source layout (it errors otherwise),
/// and the output must read back as the edited documents, with the
/// emptied collection in flow style.
#[test]
fn emptying_a_nested_collection_keeps_the_layout() {
    let (mut total, mut failures) = (0, Vec::new());
    for (name, text) in &inputs() {
        let Ok(docs) = Stream::parse(text) else {
            continue;
        };
        for d in 0..docs.len() {
            let mut paths = Vec::new();
            collections(docs[d].root().elem(), &mut Vec::new(), &mut paths);
            for path in paths.into_iter().filter(|p| !p.is_empty()) {
                // Keep-chomped block scalars own the lines after them, and
                // an anchor can't go while aliases may still refer to it.
                let c = get(docs[d].root().elem(), &path);
                if ends_with_keep(c) || has_anchor(c) {
                    continue;
                }
                total += 1;
                let mut edited = docs.clone();
                match get_mut(edited[d].root_mut(), &path).node_mut() {
                    Node::Map(m) => m.clear(),
                    Node::Seq(s) => s.clear(),
                    _ => unreachable!(),
                }
                let out = match edited.to_string_preserving() {
                    Ok(out) => out,
                    Err(e) => {
                        failures.push(format!("{name} doc {d} {path:?}: {e}"));
                        continue;
                    }
                };
                get_mut(edited[d].root_mut(), &path)
                    .meta_mut()
                    .set_style(Some(Style::Flow));
                match Stream::parse(&out) {
                    Ok(back) if back == edited => {}
                    _ => failures.push(format!("{name} doc {d} {path:?}: reads back differently")),
                }
            }
        }
    }
    println!("emptying: {total} edits, {} failures", failures.len());
    assert!(
        failures.is_empty(),
        "{} of {total} emptied collections didn't keep the layout:\n{}",
        failures.len(),
        failures
            .iter()
            .take(25)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
}

#[test]
fn an_emptied_collection_is_written_in_its_place() {
    fn empty(text: &str, path: &[Step]) -> String {
        let mut doc = Document::parse(text).unwrap();
        match get_mut(doc.root_mut(), path).node_mut() {
            Node::Map(m) => m.clear(),
            Node::Seq(s) => s.clear(),
            _ => unreachable!(),
        }
        doc.to_string_preserving().unwrap()
    }
    use Step::{Item, Value};
    let cases: &[(&str, &[Step], &str)] = &[
        (
            "a:\n  b:\n    - x\n    - y\n  c: 1\n",
            &[Value(0), Value(0)],
            "a:\n  b: []\n  c: 1\n",
        ),
        (
            "a:\n  b:\n    k: v\n  c: 1\n",
            &[Value(0), Value(0)],
            "a:\n  b: {}\n  c: 1\n",
        ),
        // A comment on the key's line stays; the items' comments go with
        // them; the next entry's comment stays.
        (
            "a:\n  b:  # note\n    - x\n  c: 1\n",
            &[Value(0), Value(0)],
            "a:\n  b: [] # note\n  c: 1\n",
        ),
        (
            "a:\n  b:\n    # first\n    - x\n    - y  # why\n  # about c\n  c: 1\n",
            &[Value(0), Value(0)],
            "a:\n  b: []\n  # about c\n  c: 1\n",
        ),
        (
            "a:\r\n  b:\r\n    - x\r\n  c: 1\r\n",
            &[Value(0), Value(0)],
            "a:\r\n  b: []\r\n  c: 1\r\n",
        ),
        ("a:\n  - x", &[Value(0)], "a: []"),
        (
            "z: 1\na:\n  b:\n    - x",
            &[Value(1), Value(0)],
            "z: 1\na:\n  b: []",
        ),
        ("a:\n- x\n- y\nb: 1\n", &[Value(0)], "a: []\nb: 1\n"),
        (
            "a: &anchor\n  - x\nb: 1\n",
            &[Value(0)],
            "a: &anchor []\nb: 1\n",
        ),
        (
            "a: !!seq\n  - x\nb: 1\n",
            &[Value(0)],
            "a: !!seq []\nb: 1\n",
        ),
        ("- - x\n  - y\n- z\n", &[Item(0)], "- []\n- z\n"),
        ("- k: v\n  j: 2\n- z\n", &[Item(0)], "- {}\n- z\n"),
        ("- z\n- - x\n  - y", &[Item(1)], "- z\n- []"),
    ];
    for (text, path, expected) in cases {
        assert_eq!(empty(text, path), *expected, "{text:?}");
    }
    // An emptied root collection can't keep the layout around it.
    let mut doc = Document::parse("- x\n").unwrap();
    if let Node::Seq(s) = doc.root_mut().node_mut() {
        s.clear();
    }
    assert!(doc.to_string_preserving().is_err());
    assert_eq!(doc.to_string(), "[]\n");
}

#[test]
fn edit_stream_in_place_keeps_every_document() {
    let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join("edit_stream_in_place.yaml");
    let text = "\
# Dependencies of each service.
deps: [b, a]   # unsorted
other: 1
---
deps:
- z    # last
- y
";
    std::fs::write(&path, text).unwrap();
    let wrote = forgo_lib_yaml::edit_stream_in_place(&path, |stream| {
        for doc in stream.iter_mut() {
            doc.edit_string_set("deps", |names| names.push("c".into()))?;
        }
        Ok(())
    })
    .unwrap();
    assert!(wrote);
    // Both documents stay; only the two lists change, and the second
    // list's items move as whole lines (with their comments).
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        "\
# Dependencies of each service.
deps: [a, b, c]   # unsorted
other: 1
---
deps:
- c
- y
- z    # last
"
    );
    // Nothing to change: the file isn't written.
    let before = std::fs::metadata(&path).unwrap().modified().unwrap();
    let wrote = forgo_lib_yaml::edit_stream_in_place(&path, |stream| {
        stream[0].edit_string_set("deps", |names| names.push("a".into()))?;
        Ok(())
    })
    .unwrap();
    assert!(!wrote);
    assert_eq!(
        std::fs::metadata(&path).unwrap().modified().unwrap(),
        before
    );
}

#[test]
fn edit_file_in_place_refuses_a_stream_and_leaves_files_alone_on_errors() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR"));
    // A file of two documents: editing it as one would lose the second.
    let path = dir.join("edit_file_in_place_stream.yaml");
    let text = "a: 1\n---\nb: 2\n";
    std::fs::write(&path, text).unwrap();
    let err = forgo_lib_yaml::edit_file_in_place(&path, |doc| doc.set("a", 2)).unwrap_err();
    assert_eq!(err.kind(), ErrorKind::MultipleDocuments);
    assert_eq!(err.file(), Some(path.as_path()));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), text);

    // The edit fails: nothing is written, and the error names the file.
    let path = dir.join("edit_file_in_place_error.yaml");
    let text = "name: web   # the service\nports: [80]\n";
    std::fs::write(&path, text).unwrap();
    let err = forgo_lib_yaml::edit_file_in_place(&path, |doc| {
        doc.set("name", "api")?;
        doc.set("ports.http", 8080)
    })
    .unwrap_err();
    assert_eq!(err.kind(), ErrorKind::Type);
    assert_eq!(
        err.to_string(),
        format!(
            "{}:2:8: `ports`: expected a mapping (for the key `http`), found a sequence",
            path.display()
        )
    );
    assert_eq!(std::fs::read_to_string(&path).unwrap(), text);

    // A good edit: only the value changes, and no temporary file is left.
    let wrote = forgo_lib_yaml::edit_file_in_place(&path, |doc| doc.set("name", "api")).unwrap();
    assert!(wrote);
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        "name: api   # the service\nports: [80]\n"
    );
    // This file's own temporary files (other tests write in the same
    // directory at the same time).
    let leftovers: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .filter_map(|e| e.ok())
        .filter(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            name.starts_with(".edit_file_in_place_error.yaml.") && name.ends_with(".tmp")
        })
        .collect();
    assert!(leftovers.is_empty(), "{leftovers:?}");
}

#[test]
fn flow_collections_keep_their_padding_when_they_grow() {
    let mut doc =
        Document::parse("lint: { runs-on: x, timeout: 5 }   # quick\nargs: [ a, b ]\ntight: [a]\n")
            .unwrap();
    doc.set("lint.env", "prod").unwrap();
    doc.edit_array("args", |a| a.push("c".into())).unwrap();
    doc.edit_array("tight", |a| a.push("b".into())).unwrap();
    assert_eq!(
        doc.to_string_preserving().unwrap(),
        "lint: { runs-on: x, timeout: 5, env: prod }   # quick\nargs: [ a, b, c ]\ntight: [a, b]\n"
    );
}

#[test]
fn a_file_of_comments_keeps_them_above_new_content() {
    let mut doc =
        Document::parse("# Settings for the service\n\n# Keep this file sorted.\n").unwrap();
    assert!(doc.is_placeholder());
    doc.set("service.name", "web").unwrap();
    let want = "# Settings for the service\n\n# Keep this file sorted.\nservice:\n  name: web\n";
    assert_eq!(doc.to_string_preserving().unwrap(), want);
    assert_eq!(doc.to_string(), want);
    // In a file too.
    let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join("comments_only.yaml");
    std::fs::write(&path, "# Settings\n").unwrap();
    assert!(forgo_lib_yaml::edit_file_in_place(&path, |doc| doc.set("a", 1)).unwrap());
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        "# Settings\na: 1\n"
    );
}

#[test]
fn new_strings_stay_strings_for_yaml_1_1_readers() {
    // YAML 1.1 readers (PyYAML, kubectl's parser) read `no`, `on` or
    // `12:30` written plain as a boolean or a number: new strings like
    // these are quoted.
    let mut doc =
        Document::parse("env:\n  - name: DEBUG\n    value: yes   # as written\n").unwrap();
    doc.set("env[0].value", "no").unwrap();
    doc.edit_array("env", |env| {
        let var: forgo_lib_yaml::Mapping =
            [("name", "AT"), ("value", "12:30")].into_iter().collect();
        env.push(var.into());
    })
    .unwrap();
    assert_eq!(
        doc.to_string(),
        "env:\n  - name: DEBUG\n    value: \"no\"   # as written\n  - name: AT\n    value: \"12:30\"\n"
    );
    // What was written plain stays plain, even when the document is
    // written again in the emitter's layout.
    let mut doc = Document::parse("become: yes\nlist: [on,  off]\n").unwrap();
    doc.reformat();
    assert_eq!(doc.to_string(), "become: yes\nlist: [on, off]\n");
}

#[cfg(unix)]
#[test]
fn edit_file_in_place_follows_a_symbolic_link() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("symlink");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("real")).unwrap();
    let target = dir.join("real/deploy.yaml");
    let link = dir.join("deploy.yaml");
    std::fs::write(
        &target,
        "replicas: 1   # scaled by CI
---
kind: Service
",
    )
    .unwrap();
    std::os::unix::fs::symlink("real/deploy.yaml", &link).unwrap();
    let wrote =
        forgo_lib_yaml::edit_stream_in_place(&link, |stream| stream[0].set("replicas", 3)).unwrap();
    assert!(wrote);
    // The file it points to is edited, and the link stays a link.
    assert_eq!(
        std::fs::read_to_string(&target).unwrap(),
        "replicas: 3   # scaled by CI\n---\nkind: Service\n"
    );
    assert!(
        std::fs::symlink_metadata(&link)
            .unwrap()
            .file_type()
            .is_symlink()
    );
    std::fs::write(&target, "a: 1\n").unwrap();
    assert!(forgo_lib_yaml::edit_file_in_place(&link, |doc| doc.set("a", 2)).unwrap());
    assert_eq!(std::fs::read_to_string(&target).unwrap(), "a: 2\n");
    assert!(
        std::fs::symlink_metadata(&link)
            .unwrap()
            .file_type()
            .is_symlink()
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[cfg(unix)]
#[test]
fn edit_file_in_place_keeps_the_permissions() {
    use std::os::unix::fs::PermissionsExt;
    let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join("edit_file_in_place_mode.yaml");
    std::fs::write(&path, "a: 1\n").unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o640)).unwrap();
    assert!(forgo_lib_yaml::edit_file_in_place(&path, |doc| doc.set("a", 2)).unwrap());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "a: 2\n");
    let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o640);
}
