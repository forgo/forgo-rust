//! Edits at every path of every JSONTestSuite document that must be
//! accepted, and of a few of our own: each written as it is, pretty, and
//! pretty as JSONC with comments on every line and trailing commas. Each
//! edit must either be made (the editor checks each one by reading the
//! text back) or fail cleanly, leaving the text as it was; none may panic
//! or fail its own check.

use forgo_lib_json::{Document, ErrorKind, Item, ParseOptions, Path, Seg, Value};

const OWN: &[&str] = &[
    "{\n  \"name\": \"demo\",\n  \"scripts\": {\n    \"build\": \"tsc\"\n  },\n  \"files\": [\n    \"dist\"\n  ],\n  \"deps\": {}\n}\n",
    r#"{"a":[1,[2,[3]],{"b":{"c":[]}}],"d":"e"}"#,
    "[\n\t{\"id\": 1, \"tags\": [\"x\", \"y\"]},\n\t{\"id\": 2, \"tags\": []}\n]",
];

fn corpus() -> Vec<(String, ParseOptions)> {
    let mut texts: Vec<String> = OWN.iter().map(|s| s.to_string()).collect();
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/json-test-suite-data/test_parsing");
    match std::fs::read_dir(&dir) {
        Ok(entries) => {
            let mut names: Vec<_> = entries
                .map(|e| e.unwrap().path())
                .filter(|p| p.file_name().unwrap().to_string_lossy().starts_with("y_"))
                .collect();
            names.sort();
            // Each case, and all of them in one object, by file name.
            let mut all = String::from("{");
            for name in names {
                let bytes = std::fs::read(&name).unwrap();
                if let Ok(text) = String::from_utf8(bytes) {
                    let file = name.file_name().unwrap().to_string_lossy().into_owned();
                    if all.len() > 1 {
                        all.push(',');
                    }
                    all.push_str(&format!(
                        "\n{:?}: {}",
                        file,
                        text.trim_start_matches('\u{feff}')
                    ));
                    texts.push(text);
                }
            }
            all.push_str("\n}");
            texts.push(all);
        }
        Err(_) => assert!(
            std::env::var("JSON_TEST_SUITE_REQUIRED").as_deref() != Ok("1"),
            "JSONTestSuite is missing; run scripts/fetch-json-test-suite.sh"
        ),
    }
    let mut out = Vec::new();
    for text in texts {
        let doc = Document::parse(&text).unwrap();
        let pretty = format!("{:#}\n", doc.root());
        out.push((jsonc_of(&pretty), ParseOptions::jsonc()));
        out.push((pretty, ParseOptions::default()));
        out.push((text, ParseOptions::default()));
    }
    out
}

/// Pretty JSON as JSONC: a comment at the end of every line and before
/// every member or item, and a trailing comma after every last one.
fn jsonc_of(pretty: &str) -> String {
    let lines: Vec<&str> = pretty.lines().collect();
    let mut out = String::new();
    for (i, line) in lines.iter().enumerate() {
        let trimmed = line.trim_start();
        let indent = &line[..line.len() - trimmed.len()];
        let closes_next = lines
            .get(i + 1)
            .is_some_and(|n| n.trim_start().starts_with([']', '}']));
        let opens = line.ends_with(['[', '{']);
        let comma = if closes_next && !opens && !line.ends_with(',') {
            ","
        } else {
            ""
        };
        let before = if trimmed.starts_with([']', '}']) || i == 0 {
            ""
        } else {
            "/* c */ "
        };
        out.push_str(&format!("{indent}{before}{trimmed}{comma} // line {i}\n"));
    }
    out
}

/// The path of every value under the root, in document order.
fn paths(v: Value<'_>, at: &mut Path<'static>, out: &mut Vec<Path<'static>>) {
    match v {
        Value::Array(a) => {
            for (i, item) in a.iter().enumerate() {
                at.push(Seg::Index(i));
                out.push(at.clone());
                paths(item, at, out);
                at.pop();
            }
        }
        Value::Object(o) => {
            for (k, item) in o.iter() {
                at.push(Seg::key(k.to_string()));
                out.push(at.clone());
                paths(item, at, out);
                at.pop();
            }
        }
        _ => {}
    }
}

type Edit = Box<dyn Fn(&mut Document, &Path<'static>) -> forgo_lib_json::Result<bool>>;

fn edits() -> Vec<(&'static str, Edit)> {
    vec![
        (
            "set a number",
            Box::new(|d: &mut Document, p: &Path<'static>| d.set(p, 7).map(|()| true)),
        ),
        (
            "set a string",
            Box::new(|d: &mut Document, p: &Path<'static>| d.set(p, "s \"q\"\n").map(|()| true)),
        ),
        (
            "set an object",
            Box::new(|d: &mut Document, p: &Path<'static>| {
                d.set(
                    p,
                    Item::object([("k", Item::array([1, 2])), ("l", Item::Null)]),
                )
                .map(|()| true)
            }),
        ),
        (
            "set an empty array",
            Box::new(|d: &mut Document, p: &Path<'static>| {
                d.set(p, Item::Array(Vec::new())).map(|()| true)
            }),
        ),
        (
            "remove",
            Box::new(|d: &mut Document, p: &Path<'static>| d.remove(p)),
        ),
        (
            "insert under",
            Box::new(|d: &mut Document, p: &Path<'static>| {
                d.insert(p.clone().join("new key"), true)
            }),
        ),
        (
            "set deep under",
            Box::new(|d: &mut Document, p: &Path<'static>| {
                d.set(p.clone().join("x").join("y"), 1).map(|()| true)
            }),
        ),
        (
            "push",
            Box::new(|d: &mut Document, p: &Path<'static>| {
                d.edit_array(p, |i| i.push(Item::object([("z", Item::from(0))])))
            }),
        ),
        (
            "drop the first",
            Box::new(|d: &mut Document, p: &Path<'static>| {
                d.edit_array(p, |i| {
                    if !i.is_empty() {
                        i.remove(0);
                    }
                })
            }),
        ),
        (
            "reverse",
            Box::new(|d: &mut Document, p: &Path<'static>| d.edit_array(p, |i| i.reverse())),
        ),
    ]
}

#[test]
fn every_edit_is_made_or_refused_cleanly() {
    let corpus = corpus();
    let edits = edits();
    let (mut made, mut refused) = (0, 0);
    for (text, options) in &corpus {
        let doc = Document::parse_with(text, options).unwrap_or_else(|e| panic!("{text}\n{e}"));
        let mut all = Vec::new();
        paths(doc.root(), &mut Path::root(), &mut all);
        // The root too, for edits under it.
        all.insert(0, Path::root());
        for path in all.iter().take(2000) {
            for (what, edit) in &edits {
                let mut d = doc.clone();
                match edit(&mut d, path) {
                    Ok(_) => {
                        made += 1;
                        // The text reads back as the document holds it.
                        let again = Document::parse_with(d.source(), options).unwrap_or_else(|e| {
                            panic!(
                                "{what} at `{path}` in\n{text}\ngave unparsable\n{}\n{e}",
                                d.source()
                            )
                        });
                        assert!(again == d, "{what} at `{path}`");
                    }
                    Err(e) => {
                        refused += 1;
                        assert_ne!(
                            e.kind(),
                            ErrorKind::Verify,
                            "{what} at `{path}` in\n{text}\n{e}"
                        );
                        assert_eq!(
                            d.source(),
                            doc.source(),
                            "{what} at `{path}` failed but changed the text"
                        );
                    }
                }
            }
        }
    }
    println!(
        "edit robustness: {made} edits made, {refused} refused, on {} documents",
        corpus.len()
    );
    let required = std::env::var("JSON_TEST_SUITE_REQUIRED").as_deref() == Ok("1");
    assert!(made > if required { 6_000 } else { 300 }, "{made}");
}

#[test]
fn chains_of_edits_on_one_document() {
    for (text, options) in corpus().iter().take(60) {
        let mut doc = Document::parse_with(text, options).unwrap();
        let mut expected = doc.to_item();
        // A deterministic mix of edits, each checked against the same edit
        // made to an `Item`.
        for step in 0..12 {
            let mut all = Vec::new();
            paths(doc.root(), &mut Path::root(), &mut all);
            let Some(path) = all.get((step * 7) % all.len().max(1)).cloned() else {
                break;
            };
            match step % 3 {
                0 => {
                    if doc.set(&path, step).is_ok() {
                        set_item(&mut expected, path.segments(), Item::from(step));
                    }
                }
                1 => {
                    if doc.remove(&path).unwrap_or(false) {
                        remove_item(&mut expected, path.segments());
                    }
                }
                _ => {
                    let new = path.clone().join("added");
                    if doc.insert(&new, "x").unwrap_or(false) {
                        set_item(&mut expected, new.segments(), Item::from("x"));
                    }
                }
            }
            assert!(
                doc.to_item().same_json(&expected),
                "after step {step} on\n{text}\n{}",
                doc.source()
            );
        }
    }
}

trait SameJson {
    fn same_json(&self, other: &Item) -> bool;
}

impl SameJson for Item {
    fn same_json(&self, other: &Item) -> bool {
        self.to_string() == other.to_string()
    }
}

fn set_item(item: &mut Item, segs: &[Seg<'_>], value: Item) {
    let Some((seg, rest)) = segs.split_first() else {
        *item = value;
        return;
    };
    match (item, seg) {
        (Item::Object(members), Seg::Key(k)) => {
            match members.iter_mut().rev().find(|(key, _)| key == k) {
                Some((_, v)) => set_item(v, rest, value),
                None => {
                    // The chains only add a member directly under an object.
                    assert!(rest.is_empty());
                    members.push((k.to_string(), value));
                }
            }
        }
        (Item::Array(items), Seg::Index(i)) => set_item(&mut items[*i], rest, value),
        _ => panic!("no such path"),
    }
}

fn remove_item(item: &mut Item, segs: &[Seg<'_>]) {
    let (last, parent) = segs.split_last().unwrap();
    let mut at = item;
    for seg in parent {
        at = match (at, seg) {
            (Item::Object(m), Seg::Key(k)) => {
                &mut m.iter_mut().rev().find(|(key, _)| key == k).unwrap().1
            }
            (Item::Array(a), Seg::Index(i)) => &mut a[*i],
            _ => panic!("no such path"),
        };
    }
    match (at, last) {
        (Item::Object(m), Seg::Key(k)) => m.retain(|(key, _)| key != k),
        (Item::Array(a), Seg::Index(i)) => {
            a.remove(*i);
        }
        _ => panic!("no such path"),
    }
}
