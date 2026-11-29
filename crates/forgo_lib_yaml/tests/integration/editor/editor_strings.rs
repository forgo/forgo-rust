//! Editor String Normalization Tests
//!
//! **Related YAML 1.2.2 Spec Sections:**
//! - §7.4.1: Flow Sequences (target format for normalization)
//! - §8.2.1: Block Sequences (source format)
//! - §7.3: Flow Scalar Styles (quoting behavior)
//!
//! **Purpose:**
//! These integration tests validate the editor API's string list normalization
//! functionality, which converts between block and flow sequence representations.
//! This tests `Document::edit_string_set` (sort and dedup a list of strings)
//! across different quoting scenarios and formats: a list with items that
//! aren't strings is an error, and once they are strings, the ones that
//! would read back as other types are quoted.

use forgo_lib_yaml::{Document, Elem, ErrorKind, Seg};

/// Turn every item of the list at `path` that isn't a string into a string
/// of its text as written (`true`, `2`, `null`).
fn items_to_strings(d: &mut Document, path: &[Seg]) {
    d.edit_array(path, |items| {
        for e in items.iter_mut().filter(|e| e.as_str().is_none()) {
            let text = e.node().as_scalar().expect("a scalar").to_string();
            e.set(Elem::string(text));
        }
    })
    .unwrap();
}

#[test]
fn normalize_list_with_typed_values() {
    let input = r#"
list: [true, 2, "x", null, true]
"#;
    let mut d = Document::parse(input).unwrap();

    let path: &[Seg] = &["list".into()];
    // Items that aren't strings make it an error (at the first one), and
    // the list stays as it was.
    let err = d.edit_string_set(path, |_| {}).unwrap_err();
    assert_eq!(err.kind(), ErrorKind::Type, "{err}");
    assert_eq!(
        err.path().map(ToString::to_string).as_deref(),
        Some("list[0]")
    );
    assert_eq!(d.to_string(), input);

    // Made strings first, they sort and dedup.
    items_to_strings(&mut d, path);
    d.edit_string_set(path, |_| {}).unwrap();
    let out = d.to_string();

    // Everything becomes a string, sorted and deduped; the flow style and
    // the quotes as written stay. Strings that would read back as other
    // types are quoted.
    assert!(out.contains(r#"list: ["2", "null", "true", "x"]"#), "{out}");
    let back = Document::parse(&out).unwrap();
    let items: Vec<_> = back.root().node().as_map().unwrap()[0]
        .1
        .node()
        .as_seq()
        .unwrap()
        .iter()
        .map(|e| e.node().as_str().map(str::to_string))
        .collect();
    assert_eq!(
        items,
        ["2", "null", "true", "x"].map(|s| Some(s.to_string()))
    );
}

#[test]
fn normalize_handles_exponents_negatives_and_prefixes() {
    let input = r#"list: ["01", -3, 1.0e3, "5", x]"#;
    let mut d = Document::parse(input).unwrap();
    let path: &[Seg] = &["list".into()];
    // Numbers aren't strings: an error (at the first one), and the list
    // stays as it was.
    let err = d.edit_string_set(path, |_| {}).unwrap_err();
    assert_eq!(err.kind(), ErrorKind::Type, "{err}");
    assert_eq!(
        err.path().map(ToString::to_string).as_deref(),
        Some("list[1]")
    );
    assert_eq!(d.to_string(), input);

    items_to_strings(&mut d, path);
    d.edit_string_set(path, |_| {}).unwrap();
    let out = d.to_string();
    // All strings now; ones that look like numbers must be quoted.
    for quoted in ["01", "-3", "5"] {
        assert!(out.contains(&format!("\"{quoted}\"")), "{out}");
    }
    assert!(
        out.contains("\"1.0e3\"") || out.contains("\"1.0E3\""),
        "{out}"
    );
    let back = Document::parse(&out).unwrap();
    for e in back.root().node().as_map().unwrap()[0]
        .1
        .node()
        .as_seq()
        .unwrap()
    {
        assert!(e.node().as_str().is_some(), "not a string: {e:?}\n{out}");
    }
}
