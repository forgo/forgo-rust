//! General Emitter Tests
//!
//! **Related YAML 1.2.2 Spec Sections:**
//! - §7: Flow Styles
//! - §8: Block Styles
//! - §10.2: Serialization and presentation
//!
//! **Purpose:**
//! These are unit tests for the YAML emitter. They test implementation-specific
//! behavior and edge cases not explicitly covered by the spec. Unlike spec
//! tests which validate compliance, these tests validate internal correctness
//! and error handling.

use forgo_lib_yaml::Document;

fn norm_indent(s: &str) -> String {
    s.lines()
        .map(|l| l.trim_start())
        .collect::<Vec<_>>()
        .join("\n")
}

fn has_quoted_value(line: &str, val: &str) -> bool {
    line.contains(&format!(r#""{val}""#)) || line.contains(&format!("'{val}'"))
}

#[test]
fn emit_keeps_inline_flow_list_unless_block_requested() {
    let mut d = Document::parse("m:\n  n:\n    list: [zeta, alpha, alpha]\n").unwrap();
    let out = d.to_string();
    // A flow list in the source stays a flow list.
    assert!(out.contains("    list: [zeta, alpha, alpha]\n"), "{out}");

    // Requesting block style turns it into dash items.
    let path: &[forgo_lib_yaml::Seg] = &["m".into(), "n".into(), "list".into()];
    let meta = d.get_mut(path).unwrap().meta_mut();
    meta.set_style(Some(forgo_lib_yaml::Style::Block));
    let out = d.to_string();
    assert!(
        out.contains("    list:\n      - zeta\n      - alpha\n      - alpha\n"),
        "{out}"
    );
}

#[test]
fn emit_quotes_when_needed() {
    // Plain text with spaces needs no quotes...
    let d = Document::parse("key: value with spaces\n").unwrap();
    assert_eq!(d.to_string(), "key: value with spaces\n");
    // ...but a value that would read back differently does.
    let mut d = Document::parse("key: x\n").unwrap();
    *d.get_mut("key").unwrap() = forgo_lib_yaml::Elem::string("a: b");
    let out = d.to_string();
    let norm = norm_indent(&out);
    let rhs = norm.lines().find_map(|l| l.strip_prefix("key: ")).unwrap();
    assert!(has_quoted_value(rhs, "a: b"), "got:\n{out}");
}

#[test]
fn roundtrip_map_seq_scalar() {
    let s = "jobs:\n  build:\n    strategy:\n      matrix:\n        project: [b, a, a]\n";
    let d1 = Document::parse(s).unwrap();
    let s2 = d1.to_string();
    let d2 = Document::parse(&s2).unwrap();
    assert_eq!(d1, d2);
}

#[test]
fn emit_quotes_for_yaml_keywords() {
    // Typed scalars stay bare (and the flow list stays flow).
    let d = Document::parse("list: [true, null, 2]\n").unwrap();
    assert_eq!(d.to_string(), "list: [true, null, 2]\n");
    // Strings that look like keywords are quoted.
    let d = Document::parse("list: ['true', 'null', '2']\n").unwrap();
    let out = d.to_string();
    assert_eq!(out, "list: ['true', 'null', '2']\n");
}

#[test]
fn emit_block_scalar_for_multiline_strings() {
    let d = Document::parse("k: |\n  line1\n  line2\n").unwrap();
    let out = d.to_string();
    assert!(out.contains("k: |"));
    assert!(out.contains("\n  line1\n"));
    assert!(out.contains("\n  line2\n"));
}

#[test]
fn quotes_colon_space_and_dot_keywords() {
    // `a: foo: bar` is invalid YAML (a mapping can't start on a key's line),
    // so set the string values directly and check the emitter quotes them.
    let mut d = Document::parse("a: x\nb: y\n").unwrap();
    *d.get_mut("a").unwrap() = forgo_lib_yaml::Elem::string("foo: bar");
    *d.get_mut("b").unwrap() = forgo_lib_yaml::Elem::string(".NaN");
    let out = d.to_string();
    assert!(out.contains(r#"a: "foo: bar""#), "{out}"); // colon-space
    assert!(out.contains(r#"b: ".NaN""#), "{out}"); // would otherwise be a float
    // Plain `.NaN` in the source is a float under the core schema.
    let f = Document::parse("b: .NaN\n").unwrap();
    assert!(
        f.root().node().as_map().unwrap()[0]
            .1
            .node()
            .as_f64()
            .unwrap()
            .is_nan()
    );
}
