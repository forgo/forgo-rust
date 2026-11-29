//! Edit, then write: parse a stream, make five edits to one Kubernetes
//! Deployment in it, and write the whole stream back, keeping everything
//! else byte for byte.
//!
//! The edits, made in this order to document 0 of "1 KB" and document
//! 400 of the 800 in "k8s":
//!
//! 1. set `spec.replicas` to 5 (a plain scalar, `replicas: 3`);
//! 2. add `env: prod` to `metadata.labels` (a flow mapping);
//! 3. remove `metadata.annotations` (a block mapping);
//! 4. append `"--verbose"` to the first container's `command` (a flow
//!    sequence);
//! 5. append `name: MODE` / `value: fast` to the first container's `env`
//!    (a block sequence of mappings).
//!
//! Each adapter makes the edits through its library's editing API, the
//! plain way. An edit the API can't make fails with `can't <edit>:
//! <why>`; no adapter rewrites text by hand.

use std::fmt::Display;
use std::ops::Range;

/// Libraries with an edit adapter, as named in the report.
pub const EDITORS: &[&str] = &["forgo_lib_yaml", "yaml-edit", "noyalib (CST)"];

/// Parse `text`, make the five edits to document `doc` (0 for "1 KB",
/// 400 for "k8s"), and write the stream back.
pub fn edit(editor: &str, text: &str, doc: usize) -> Result<String, String> {
    match editor {
        "forgo_lib_yaml" => forgo(text, doc),
        "yaml-edit" => yaml_edit(text, doc),
        "noyalib (CST)" => noyalib_cst(text, doc),
        _ => Err(format!("no edit adapter for {editor}")),
    }
}

/// The document edited in an input: the middle one of "k8s" (400 of
/// 800), else the first ("1 KB" has only one).
pub fn doc_index(input: &str) -> usize {
    if input == "k8s" { 400 } else { 0 }
}

// The edits, as errors name them.
const REPLICAS: &str = "set spec.replicas";
const LABEL: &str = "add a label to metadata.labels";
const ANNOTATIONS: &str = "remove metadata.annotations";
const COMMAND: &str = "append to the command";
const ENV: &str = "append to env";

fn cant(edit: &str, why: impl Display) -> String {
    format!("can't {edit}: {why}")
}

// ---------------------------------------------------------------------------
// The adapters
// ---------------------------------------------------------------------------

/// forgo_lib_yaml: the `Doc` tree's path visitors, then the format-keeping
/// writer. Paths have no index segment, so the first container is taken
/// from the `containers` list.
fn forgo(text: &str, doc: usize) -> Result<String, String> {
    use forgo_lib_yaml::{Doc, Elem, MapKey, Node};

    const CONTAINERS: &[&str; 4] = &["spec", "template", "spec", "containers"];

    /// Append `item` to the list under `key` in the first container.
    fn push(containers: &mut [Elem], key: &str, item: Elem) -> bool {
        let list = containers
            .first_mut()
            .and_then(|c| c.node_mut().as_map_mut())
            .and_then(|entries| entries.iter_mut().rfind(|(k, _)| k == key))
            .and_then(|(_, v)| v.node_mut().as_seq_mut());
        list.map(|l| l.push(item)).is_some()
    }
    let found = |hit: bool, edit: &str| hit.then_some(()).ok_or_else(|| cant(edit, "not found"));

    let mut docs = Doc::from_stream(text).map_err(|e| e.to_string())?;
    let d = docs
        .get_mut(doc)
        .ok_or_else(|| format!("no document {doc}"))?;
    let hit = d.visit_values_mut(&["spec", "replicas"], |v| {
        *v.node_mut() = Node::number(5);
        true
    });
    found(hit, REPLICAS)?;
    let hit = d.visit_maps_mut(&["metadata", "labels"], |labels| {
        labels.push((MapKey::from("env"), Elem::string("prod")));
        true
    });
    found(hit, LABEL)?;
    let hit = d.visit_maps_mut(&["metadata"], |metadata| {
        let n = metadata.len();
        metadata.retain(|(k, _)| k != "annotations");
        metadata.len() < n
    });
    found(hit, ANNOTATIONS)?;
    let hit = d.visit_sequences_mut(CONTAINERS, |c| {
        push(c, "command", Elem::string("--verbose"))
    });
    found(hit, COMMAND)?;
    let hit = d.visit_sequences_mut(CONTAINERS, |c| {
        let item = Node::Map(vec![
            (MapKey::from("name"), Elem::string("MODE")),
            (MapKey::from("value"), Elem::string("fast")),
        ]);
        push(c, "env", Elem::new(item))
    });
    found(hit, ENV)?;
    Doc::to_stream_string(&docs).map_err(|e| e.to_string())
}

/// yaml-edit: path lookups on the document, then `Mapping::set` and
/// `Sequence::push` on the nodes found. Edits change the shared syntax
/// tree in place, which writes back as text.
fn yaml_edit(text: &str, doc: usize) -> Result<String, String> {
    use std::str::FromStr as _;
    use yaml_edit::path::YamlPath as _;
    use yaml_edit::{MappingBuilder, YamlFile};

    let file = YamlFile::from_str(text).map_err(|e| e.to_string())?;
    let d = file
        .documents()
        .nth(doc)
        .ok_or_else(|| format!("no document {doc}"))?;
    d.try_set_path("spec.replicas", 5)
        .map_err(|e| cant(REPLICAS, e))?;
    let labels = d
        .try_get_path("metadata.labels")
        .map_err(|e| cant(LABEL, e))?;
    labels
        .as_mapping()
        .ok_or_else(|| cant(LABEL, "not a mapping"))?
        .set("env", "prod");
    d.try_remove_path("metadata.annotations")
        .map_err(|e| cant(ANNOTATIONS, e))?;
    let command = d
        .try_get_path("spec.template.spec.containers[0].command")
        .map_err(|e| cant(COMMAND, e))?;
    command
        .as_sequence()
        .ok_or_else(|| cant(COMMAND, "not a sequence"))?
        .push("--verbose");
    let env = d
        .try_get_path("spec.template.spec.containers[0].env")
        .map_err(|e| cant(ENV, e))?;
    let item = MappingBuilder::new()
        .pair("name", "MODE")
        .pair("value", "fast")
        .build_document();
    env.as_sequence()
        .ok_or_else(|| cant(ENV, "not a sequence"))?
        .push(item);
    Ok(file.to_string())
}

/// noyalib's lossless syntax tree: its path-addressed, typed mutators
/// (`set_value`, `insert_entry_value`, `remove`, `push_back_value`). Each
/// splices the source and checks that it reads back as intended.
fn noyalib_cst(text: &str, doc: usize) -> Result<String, String> {
    use noyalib::{Mapping, Value};

    let mut docs = noyalib::cst::parse_stream(text).map_err(|e| e.to_string())?;
    let d = docs
        .get_mut(doc)
        .ok_or_else(|| format!("no document {doc}"))?;
    d.set_value("spec.replicas", &Value::from(5_i64))
        .map_err(|e| cant(REPLICAS, e))?;
    d.insert_entry_value("metadata.labels", "env", "prod")
        .map_err(|e| cant(LABEL, e))?;
    d.remove("metadata.annotations")
        .map_err(|e| cant(ANNOTATIONS, e))?;
    d.push_back_value("spec.template.spec.containers[0].command", "--verbose")
        .map_err(|e| cant(COMMAND, e))?;
    let mut item = Mapping::new();
    item.insert("name", Value::from("MODE"));
    item.insert("value", Value::from("fast"));
    d.push_back_value(
        "spec.template.spec.containers[0].env",
        &Value::Mapping(item),
    )
    .map_err(|e| cant(ENV, e))?;
    Ok(docs.iter().map(ToString::to_string).collect())
}

// ---------------------------------------------------------------------------
// Checking an output
// ---------------------------------------------------------------------------

/// Check an output of [`edit`] against its input.
///
/// The expected output is the input with the edits made in the natural
/// formatting: `replicas: 5`; `env: prod` appended inside the labels'
/// braces; the two `annotations` lines gone; `, "--verbose"` before the
/// command's `]`; and `- name: MODE` / `value: fast` after the last `env`
/// item, indented like the others. That passes.
///
/// So does any output that differs from it only in the touched lines
/// (the labels line, the two annotations lines, the replicas line, the
/// command line, and the lines added to `env`), as long as the edited
/// document still reads back as the same data. Those lines may be quoted,
/// styled, broken across lines or commented differently (`--verbose`
/// unquoted, say). Everything else must equal the input byte for byte:
/// the other documents, the edited document's other lines, and the line
/// breaks.
///
/// Anything else is `wrong: changes N bytes outside the edits`. N comes
/// from a line diff of the input and the output, document by document:
/// lines outside the touched ones that the output drops or rewrites, and
/// lines it adds anywhere but beside them. In each run of changed lines,
/// the bytes from the first to the last that differ count; an untouched
/// line dropped next to a touched one counts whole, and so does
/// everything when over 1,000 lines differ. Or, when only the touched
/// lines differ but the data doesn't match, `wrong: the edited document
/// differs at <path>` (or `doesn't load`).
pub fn check(input: &str, output: &str, doc: usize) -> Result<(), String> {
    let (range, touches) = plan(input, doc)?;
    let expected = apply(input, &touches);
    if output == expected {
        return Ok(());
    }
    let changed = changed_outside(input, output, &touches);
    if changed > 0 {
        let s = if changed == 1 { "" } else { "s" };
        return Err(format!(
            "wrong: changes {changed} byte{s} outside the edits"
        ));
    }
    // Everything around the edited document is as it was, so the
    // document is what lies between.
    let tail = input.len() - range.end;
    let got = output
        .get(range.start..output.len().saturating_sub(tail))
        .ok_or("wrong: the edited document is missing")?;
    same_data(got, &expected[range.start..expected.len() - tail])
}

/// What an edit does to the input: replaces whole lines, or adds lines
/// where `at` is empty, with `text` in the expected output.
struct Touch {
    at: Range<usize>,
    text: String,
}

/// The edited document's byte range in `input`, and the edits' touches
/// in input order.
fn plan(input: &str, doc: usize) -> Result<(Range<usize>, Vec<Touch>), String> {
    let starts = doc_starts(input);
    let start = *starts
        .get(doc)
        .ok_or_else(|| format!("the input has no document {doc}"))?;
    let end = starts.get(doc + 1).copied().unwrap_or(input.len());
    let indent = |l: &str| l.len() - l.trim_start_matches(' ').len();
    // The document's line starting with `prefix` (its indentation too).
    let line = |prefix: &str| {
        let mut at = start;
        for l in input[start..end].split_inclusive('\n') {
            if l.starts_with(prefix) {
                return Ok(at..at + l.len());
            }
            at += l.len();
        }
        Err(format!("document {doc} has no line starting {prefix:?}"))
    };
    // A line and the more indented lines after it (its block).
    let block = |r: Range<usize>| {
        let mut end = r.end;
        for l in input[end..].split_inclusive('\n') {
            if l.trim().is_empty() || indent(l) <= indent(&input[r.clone()]) {
                break;
            }
            end += l.len();
        }
        r.start..end
    };
    // A one-line flow collection with `member` added before its `close`.
    let append = |r: &Range<usize>, close: char, member: &str| {
        let l = input[r.clone()].trim_end_matches('\n');
        let body = l
            .strip_suffix(close)
            .ok_or_else(|| format!("document {doc}: {l:?} doesn't end with {close:?}"))?;
        Ok::<_, String>(format!("{body}, {member}{close}\n"))
    };

    let labels = line("  labels: {")?;
    let annotations = block(line("  annotations:")?);
    let replicas = line("  replicas: ")?;
    let env = block(line("          env:")?);
    let command = line("          command: [")?;
    let item = input[env.clone()]
        .lines()
        .nth(1)
        .map(|l| " ".repeat(indent(l)))
        .ok_or_else(|| format!("document {doc}: env has no items"))?;
    let touches = vec![
        Touch {
            text: append(&labels, '}', "env: prod")?,
            at: labels,
        },
        Touch {
            at: annotations,
            text: String::new(),
        },
        Touch {
            at: replicas,
            text: "  replicas: 5\n".into(),
        },
        Touch {
            at: env.end..env.end,
            text: format!("{item}- name: MODE\n{item}  value: fast\n"),
        },
        Touch {
            text: append(&command, ']', "\"--verbose\"")?,
            at: command,
        },
    ];
    if touches.windows(2).any(|w| w[0].at.end > w[1].at.start) {
        return Err(format!("document {doc} isn't laid out as expected"));
    }
    Ok((start..end, touches))
}

/// Where each document starts: at its `---` line (every document of the
/// inputs has one).
fn doc_starts(text: &str) -> Vec<usize> {
    let mut starts = Vec::new();
    let mut at = 0;
    for l in text.split_inclusive('\n') {
        if is_marker(l) {
            starts.push(at);
        }
        at += l.len();
    }
    starts
}

/// A `---` line.
fn is_marker(line: &str) -> bool {
    line.trim_end() == "---" || line.starts_with("--- ")
}

/// The input with the touches made.
fn apply(input: &str, touches: &[Touch]) -> String {
    let mut out = String::with_capacity(input.len() + 64);
    let mut at = 0;
    for t in touches {
        out.push_str(&input[at..t.at.start]);
        out.push_str(&t.text);
        at = t.at.end;
    }
    out.push_str(&input[at..]);
    out
}

/// Bytes of the output that differ outside the touched lines (see
/// [`check`]): document by document when the output has as many
/// documents as the input, else as a whole.
fn changed_outside(input: &str, output: &str, touches: &[Touch]) -> usize {
    let a: Vec<&str> = input.split_inclusive('\n').collect();
    let b: Vec<&str> = output.split_inclusive('\n').collect();
    // touched[i]: the edits touch line i; added[i]: they add lines
    // before it.
    let mut touched = vec![false; a.len()];
    let mut added = vec![false; a.len() + 1];
    let mut at = 0;
    for i in 0..=a.len() {
        for t in touches {
            if t.at.is_empty() {
                added[i] |= t.at.start == at;
            } else if i < a.len() {
                touched[i] |= t.at.contains(&at);
            }
        }
        at += a.get(i).map_or(0, |l| l.len());
    }
    // The lines where documents start (and whatever precedes the first).
    let docs = |lines: &[&str]| {
        let mut starts = vec![0];
        starts.extend((1..lines.len()).filter(|&i| is_marker(lines[i])));
        starts.push(lines.len());
        starts
    };
    let (da, db) = (docs(&a), docs(&b));
    let parts = if da.len() == db.len() {
        da.windows(2)
            .zip(db.windows(2))
            .map(|(x, y)| (x[0]..x[1], y[0]..y[1]))
            .collect()
    } else {
        vec![(0..a.len(), 0..b.len())]
    };
    parts
        .into_iter()
        .map(|(r, s)| {
            diff(
                &a[r.clone()],
                &touched[r.clone()],
                &added[r.start..=r.end],
                &b[s],
            )
        })
        .sum()
}

/// The changed bytes between input lines `a` and output lines `b`
/// outside the touched lines: `touched[i]` says the edits touch `a[i]`,
/// `added[i]` that they add lines before it.
fn diff(a: &[&str], touched: &[bool], added: &[bool], b: &[&str]) -> usize {
    // The same lines at both ends, short of anything touched.
    let (mut lo, mut hi, mut bhi) = (0, a.len(), b.len());
    while lo < hi && lo < bhi && !touched[lo] && !added[lo] && a[lo] == b[lo] {
        lo += 1;
    }
    while hi > lo && bhi > lo && !touched[hi - 1] && !added[hi] && a[hi - 1] == b[bhi - 1] {
        hi -= 1;
        bhi -= 1;
    }
    let (a, touched, added, b) = (&a[lo..hi], &touched[lo..hi], &added[lo..=hi], &b[lo..bhi]);
    let untouched = |r: Range<usize>| -> usize {
        a[r.clone()]
            .iter()
            .zip(&touched[r])
            .filter(|(_, t)| !**t)
            .map(|(l, _)| l.len())
            .sum()
    };
    let Some(kept) = align(a.len(), b.len(), |i, j| !touched[i] && a[i] == b[j]) else {
        // Too much changed to align: count all of it.
        return untouched(0..a.len()).max(b.iter().map(|l| l.len()).sum());
    };
    // Between two kept lines: input lines dropped and output lines added.
    // Beside a touched line or where lines are added, that's the edit's,
    // and only dropped untouched lines count.
    let mut changed = 0;
    let (mut i0, mut j0) = (0, 0);
    for (i, j) in kept.into_iter().chain([(a.len(), b.len())]) {
        changed += if touched[i0..i].contains(&true) || added[i0..=i].contains(&true) {
            untouched(i0..i)
        } else {
            differing(&a[i0..i], &b[j0..j])
        };
        (i0, j0) = (i + 1, j + 1);
    }
    changed
}

/// The bytes of `x` and `y` (lines) from the first to the last that
/// differ, of the longer.
fn differing(x: &[&str], y: &[&str]) -> usize {
    let (x, y) = (x.concat(), y.concat());
    let (x, y) = (x.as_bytes(), y.as_bytes());
    let p = x.iter().zip(y).take_while(|(c, d)| c == d).count();
    let s = x[p..]
        .iter()
        .rev()
        .zip(y[p..].iter().rev())
        .take_while(|(c, d)| c == d)
        .count();
    (x.len() - p - s).max(y.len() - p - s)
}

/// The kept pairs `(i, j)` of a shortest edit script turning a sequence
/// of `n` items into one of `m`, where `eq(i, j)` says items match, in
/// order (Myers' O((n + m)·d) diff). `None` past 1,000 edits.
fn align(n: usize, m: usize, eq: impl Fn(usize, usize) -> bool) -> Option<Vec<(usize, usize)>> {
    const MAX_D: isize = 1000;
    let (n, m) = (n as isize, m as isize);
    let max_d = MAX_D.min(n + m);
    // v[off + k]: the furthest x reached on diagonal k = x - y.
    let off = max_d + 1;
    let mut v = vec![0isize; (2 * max_d + 3) as usize];
    // trace[d]: v over diagonals -d - 1 ..= d + 1 before step d.
    let mut trace = Vec::new();
    let mut found = false;
    'steps: for d in 0..=max_d {
        trace.push(v[(off - d - 1) as usize..=(off + d + 1) as usize].to_vec());
        for k in (-d..=d).step_by(2) {
            let at = (off + k) as usize;
            let mut x = if k == -d || (k != d && v[at - 1] < v[at + 1]) {
                v[at + 1]
            } else {
                v[at - 1] + 1
            };
            let mut y = x - k;
            while x < n && y < m && eq(x as usize, y as usize) {
                x += 1;
                y += 1;
            }
            v[at] = x;
            if x >= n && y >= m {
                found = true;
                break 'steps;
            }
        }
    }
    if !found {
        return None;
    }
    let mut kept = Vec::new();
    let (mut x, mut y) = (n, m);
    for (d, v) in trace.iter().enumerate().rev() {
        let d = d as isize;
        let at = |k: isize| v[(k + d + 1) as usize];
        let k = x - y;
        let prev = if k == -d || (k != d && at(k - 1) < at(k + 1)) {
            k + 1
        } else {
            k - 1
        };
        let (px, py) = (at(prev), at(prev) - prev);
        while x > px && y > py {
            x -= 1;
            y -= 1;
            kept.push((x as usize, y as usize));
        }
        (x, y) = (px, py);
    }
    kept.reverse();
    Some(kept)
}

/// The edited document as written reads back as the same data as the
/// expected text. Read with serde_yaml (libyaml), which none of the
/// editors use.
fn same_data(got: &str, want: &str) -> Result<(), String> {
    use serde_yaml::Value;
    let want: Value =
        serde_yaml::from_str(want).map_err(|e| format!("the expected text doesn't load: {e}"))?;
    let got: Value = serde_yaml::from_str(got)
        .map_err(|e| format!("wrong: the edited document doesn't load: {e}"))?;
    match difference(&got, &want) {
        None => Ok(()),
        Some(at) => Err(format!("wrong: the edited document differs at `{at}`")),
    }
}

/// The path to the first place `got` differs from `want`.
fn difference(got: &serde_yaml::Value, want: &serde_yaml::Value) -> Option<String> {
    use serde_yaml::Value;
    let join = |head: String, rest: String| match rest.chars().next() {
        None => head,
        Some('[') => head + &rest,
        Some(_) => format!("{head}.{rest}"),
    };
    let key = |k: &Value| k.as_str().map_or_else(|| format!("{k:?}"), str::to_string);
    match (got, want) {
        (Value::Mapping(g), Value::Mapping(w)) => w
            .iter()
            .find_map(|(k, wv)| match g.get(k) {
                None => Some(format!("{} (missing)", key(k))),
                Some(gv) => difference(gv, wv).map(|rest| join(key(k), rest)),
            })
            .or_else(|| {
                g.keys()
                    .find(|k| !w.contains_key(*k))
                    .map(|k| format!("{} (extra)", key(k)))
            }),
        (Value::Sequence(g), Value::Sequence(w)) if g.len() == w.len() => {
            g.iter().zip(w).enumerate().find_map(|(i, (gv, wv))| {
                difference(gv, wv).map(|rest| join(format!("[{i}]"), rest))
            })
        }
        _ => (got != want).then(String::new),
    }
}
