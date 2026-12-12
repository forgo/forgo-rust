//! Edits that keep the text: the exact text after each edit, in each
//! style a document can have; failed edits change nothing.

use forgo_lib_json::{
    Document, ErrorKind, Item, ParseOptions, edit_file_in_place, edit_file_in_place_with,
};

fn json(s: &str) -> Document {
    Document::parse(s).unwrap_or_else(|e| panic!("{s:?}: {e}"))
}

fn jsonc(s: &str) -> Document {
    Document::parse_jsonc(s).unwrap_or_else(|e| panic!("{s:?}: {e}"))
}

const PACKAGE: &str = r#"{
  "name": "demo",
  "version": "0.1.0",
  "scripts": {
    "build": "tsc"
  },
  "files": [
    "dist"
  ]
}
"#;

// ---------------------------------------------------------------------
// set
// ---------------------------------------------------------------------

#[test]
fn set_replaces_a_value_where_it_is() {
    let mut doc = json(PACKAGE);
    doc.set("version", "0.2.0").unwrap();
    doc.set("scripts.build", "tsc -p .").unwrap();
    doc.set("files[0]", "lib").unwrap();
    assert_eq!(
        doc.to_string(),
        PACKAGE
            .replace("0.1.0", "0.2.0")
            .replace("\"tsc\"", "\"tsc -p .\"")
            .replace("\"dist\"", "\"lib\"")
    );
    assert_eq!(doc.get_as::<&str>("version").unwrap(), "0.2.0");
}

#[test]
fn set_adds_members_in_the_documents_style() {
    let mut doc = json(PACKAGE);
    doc.set("license", "MIT").unwrap();
    doc.set("scripts.test", "vitest").unwrap();
    doc.set("engines.node", ">=20").unwrap();
    assert_eq!(
        doc.to_string(),
        r#"{
  "name": "demo",
  "version": "0.1.0",
  "scripts": {
    "build": "tsc",
    "test": "vitest"
  },
  "files": [
    "dist"
  ],
  "license": "MIT",
  "engines": {
    "node": ">=20"
  }
}
"#
    );
}

#[test]
fn styles_are_learned_from_the_document() {
    // Four spaces, tabs, CRLF.
    let mut doc = json("{\n    \"a\": {\n        \"b\": 1\n    }\n}");
    doc.set("a.c", Item::object([("d", Item::from(2))]))
        .unwrap();
    assert_eq!(
        doc.to_string(),
        "{\n    \"a\": {\n        \"b\": 1,\n        \"c\": {\n            \"d\": 2\n        }\n    }\n}"
    );
    let mut doc = json("{\r\n\t\"a\": [\r\n\t\t1\r\n\t]\r\n}\r\n");
    doc.set("b", true).unwrap();
    doc.edit_array("a", |items| items.push(2.into())).unwrap();
    assert_eq!(
        doc.to_string(),
        "{\r\n\t\"a\": [\r\n\t\t1,\r\n\t\t2\r\n\t],\r\n\t\"b\": true\r\n}\r\n"
    );
    // Compact, and spaced on one line.
    let mut doc = json(r#"{"a":1,"b":[1,2]}"#);
    doc.set("c", Item::object([("d", Item::array([1, 2]))]))
        .unwrap();
    assert_eq!(doc.to_string(), r#"{"a":1,"b":[1,2],"c":{"d":[1,2]}}"#);
    let mut doc = json(r#"{"a": 1, "b": [1, 2]}"#);
    doc.set("c", Item::object([("d", Item::array([1, 2]))]))
        .unwrap();
    assert_eq!(
        doc.to_string(),
        r#"{"a": 1, "b": [1, 2], "c": {"d": [1, 2]}}"#
    );
}

#[test]
fn empty_objects_fill_as_their_surroundings_are_written() {
    let mut doc = json("{}");
    doc.set("a", 1).unwrap();
    assert_eq!(doc.to_string(), r#"{"a": 1}"#);
    let mut doc = json("{\n  \"deps\": {}\n}\n");
    doc.set("deps.x", "1").unwrap();
    assert_eq!(
        doc.to_string(),
        "{\n  \"deps\": {\n    \"x\": \"1\"\n  }\n}\n"
    );
    let mut doc = json("{\n}");
    doc.set("a", 1).unwrap();
    assert_eq!(doc.to_string(), "{\n  \"a\": 1\n}");
    let mut doc = json(r#"{"a": {}}"#);
    doc.set("a.b", 1).unwrap();
    assert_eq!(doc.to_string(), r#"{"a": {"b": 1}}"#);
}

#[test]
fn a_new_value_over_several_lines_is_indented_where_it_goes() {
    let mut doc = json(PACKAGE);
    doc.set(
        "scripts",
        Item::object([
            ("build", Item::from("tsc")),
            ("lint", Item::from("eslint .")),
        ]),
    )
    .unwrap();
    doc.set("files", Item::array(["dist", "types"])).unwrap();
    assert_eq!(
        doc.to_string(),
        r#"{
  "name": "demo",
  "version": "0.1.0",
  "scripts": {
    "build": "tsc",
    "lint": "eslint ."
  },
  "files": [
    "dist",
    "types"
  ]
}
"#
    );
}

#[test]
fn jsonc_comments_and_trailing_commas_stay() {
    let text = r#"{
  // The compiler.
  "compilerOptions": {
    "target": "ES2022", // modern
    "strict": true /* always */,
  },
  /* Paths */
  "include": ["src"],
}
"#;
    let mut doc = jsonc(text);
    doc.set("compilerOptions.strict", false).unwrap();
    doc.set("compilerOptions.module", "NodeNext").unwrap();
    doc.set("exclude", Item::array(["dist"])).unwrap();
    assert_eq!(
        doc.to_string(),
        r#"{
  // The compiler.
  "compilerOptions": {
    "target": "ES2022", // modern
    "strict": false /* always */,
    "module": "NodeNext",
  },
  /* Paths */
  "include": ["src"],
  "exclude": [
    "dist"
  ],
}
"#
    );
}

#[test]
fn a_new_member_goes_after_the_last_ones_comment() {
    let mut doc = jsonc("{\n  \"a\": 1,\n  \"b\": 2 // two\n}");
    doc.set("c", 3).unwrap();
    assert_eq!(
        doc.to_string(),
        "{\n  \"a\": 1,\n  \"b\": 2, // two\n  \"c\": 3\n}"
    );
    let mut doc = json("{\n  \"a\": 1}");
    doc.set("b", 2).unwrap();
    assert_eq!(doc.to_string(), "{\n  \"a\": 1,\n  \"b\": 2}");
}

#[test]
fn strings_and_keys_are_escaped() {
    let mut doc = json("{}");
    doc.set(["a \"quoted\"\nkey"], "tab\there é").unwrap();
    assert_eq!(doc.to_string(), r#"{"a \"quoted\"\nkey": "tab\there é"}"#);
    assert_eq!(
        doc.get_as::<&str>(["a \"quoted\"\nkey"]).unwrap(),
        "tab\there é"
    );
}

#[test]
fn repeated_keys_set_the_last_and_remove_every_one() {
    let mut doc = json(r#"{"a": 1, "b": 2, "a": 3}"#);
    doc.set("a", 4).unwrap();
    assert_eq!(doc.to_string(), r#"{"a": 1, "b": 2, "a": 4}"#);
    assert!(doc.remove("a").unwrap());
    assert_eq!(doc.to_string(), r#"{"b": 2}"#);
}

#[test]
fn insert_never_replaces() {
    let mut doc = json(PACKAGE);
    assert!(!doc.insert("version", "9").unwrap());
    assert!(doc.insert("private", true).unwrap());
    assert!(!doc.insert("private", false).unwrap());
    assert!(doc.get_as::<bool>("private").unwrap());
    assert_eq!(doc.get_as::<&str>("version").unwrap(), "0.1.0");
}

// ---------------------------------------------------------------------
// remove
// ---------------------------------------------------------------------

#[test]
fn remove_takes_the_members_lines() {
    let text = "{\n  \"a\": 1,\n  // About b.\n  // More.\n  \"b\": {\n    \"x\": 1\n  },\n\n  \"c\": 3 // three\n}\n";
    let mut doc = jsonc(text);
    assert!(doc.remove("b").unwrap());
    assert_eq!(
        doc.to_string(),
        "{\n  \"a\": 1,\n\n  \"c\": 3 // three\n}\n"
    );
    assert!(doc.remove("c").unwrap());
    assert_eq!(doc.to_string(), "{\n  \"a\": 1\n\n}\n");
    assert!(doc.remove("a").unwrap());
    assert_eq!(doc.to_string(), "{}\n");
    assert!(!doc.remove("a").unwrap());
}

#[test]
fn remove_on_one_line() {
    let mut doc = json(r#"{"a": 1, "b": 2, "c": 3}"#);
    doc.remove("b").unwrap();
    assert_eq!(doc.to_string(), r#"{"a": 1, "c": 3}"#);
    doc.remove("c").unwrap();
    assert_eq!(doc.to_string(), r#"{"a": 1}"#);
    doc.remove("a").unwrap();
    assert_eq!(doc.to_string(), "{}");
    let mut doc = json("[1,2,3]");
    doc.remove("[0]").unwrap();
    assert_eq!(doc.to_string(), "[2,3]");
    // A trailing comma stays a trailing comma.
    let mut doc = jsonc("[1, 2,]");
    doc.remove("[1]").unwrap();
    assert_eq!(doc.to_string(), "[1,]");
}

#[test]
fn remove_keeps_the_trailing_comma_style() {
    let mut doc = jsonc("{\n  \"a\": 1,\n  \"b\": 2,\n}");
    doc.remove("b").unwrap();
    assert_eq!(doc.to_string(), "{\n  \"a\": 1,\n}");
    let mut doc = json("{\n  \"a\": 1,\n  \"b\": 2\n}");
    doc.remove("b").unwrap();
    assert_eq!(doc.to_string(), "{\n  \"a\": 1\n}");
}

#[test]
fn remove_array_items_by_index_and_wildcard() {
    let mut doc = json("{\"x\": [\n  1,\n  2,\n  3\n]}");
    assert!(doc.remove("x[1]").unwrap());
    assert_eq!(doc.to_string(), "{\"x\": [\n  1,\n  3\n]}");
    assert!(!doc.remove("x[5]").unwrap());
    assert!(doc.remove("x[*]").unwrap());
    assert_eq!(doc.to_string(), "{\"x\": []}");
}

// ---------------------------------------------------------------------
// edit_array and edit_string_set
// ---------------------------------------------------------------------

#[test]
fn edit_array_keeps_items_that_stay() {
    let text = "{\n  \"files\": [\n    // Built.\n    \"dist\", // output\n\n    \"src\",\n    \"types\"\n  ]\n}";
    let mut doc = jsonc(text);
    let changed = doc
        .edit_array("files", |items| {
            items.retain(|i| i.as_str() != Some("src"));
            items.insert(0, "README.md".into());
            items.push(Item::object([("glob", Item::from("*.md"))]));
        })
        .unwrap();
    assert!(changed);
    assert_eq!(
        doc.to_string(),
        "{\n  \"files\": [\n    \"README.md\",\n    // Built.\n    \"dist\", // output\n    \"types\",\n    {\n      \"glob\": \"*.md\"\n    }\n  ]\n}"
    );
    assert!(!doc.edit_array("files", |_| {}).unwrap());
}

#[test]
fn edit_array_on_one_line_and_empty() {
    let mut doc = json(r#"{"a": [1, 2, 3], "b": [], "c": [ "x" ]}"#);
    doc.edit_array("a", |i| i.reverse()).unwrap();
    doc.edit_array("b", |i| i.push("new".into())).unwrap();
    doc.edit_array("c", |i| i.push("y".into())).unwrap();
    assert_eq!(
        doc.to_string(),
        r#"{"a": [3, 2, 1], "b": ["new"], "c": [ "x", "y" ]}"#
    );
    doc.edit_array("a", Vec::clear).unwrap();
    assert_eq!(
        doc.to_string(),
        r#"{"a": [], "b": ["new"], "c": [ "x", "y" ]}"#
    );
    // A missing array is made when items are added.
    assert!(!doc.edit_array("d", |_| {}).unwrap());
    assert!(doc.edit_array("d", |i| i.push(1.into())).unwrap());
    assert_eq!(doc.get("d").unwrap().to_string(), "[1]");
    // The root can be an array.
    let mut doc = json("[\n  1\n]");
    doc.edit_array("", |i| i.push(2.into())).unwrap();
    assert_eq!(doc.to_string(), "[\n  1,\n  2\n]");
}

#[test]
fn edit_array_keeps_a_trailing_comma() {
    let mut doc = jsonc("[\n  1,\n  2,\n]");
    doc.edit_array("", |i| i.push(3.into())).unwrap();
    assert_eq!(doc.to_string(), "[\n  1,\n  2,\n  3,\n]");
    let mut doc = jsonc("[1, 2,]");
    doc.edit_array("", |i| i.push(3.into())).unwrap();
    assert_eq!(doc.to_string(), "[1, 2, 3,]");
}

#[test]
fn edit_string_set_sorts_and_dedups() {
    let mut doc = json("{\n  \"workspaces\": [\n    \"b\",\n    \"a\"\n  ]\n}");
    let changed = doc
        .edit_string_set("workspaces", |w| {
            w.push("c".into());
            w.push("a".into());
        })
        .unwrap();
    assert!(changed);
    assert_eq!(
        doc.to_string(),
        "{\n  \"workspaces\": [\n    \"a\",\n    \"b\",\n    \"c\"\n  ]\n}"
    );
    let mut doc = json(r#"{"w": ["a", 1]}"#);
    let err = doc.edit_string_set("w", |_| {}).unwrap_err();
    assert_eq!(err.kind(), ErrorKind::Type);
    assert_eq!(
        err.to_string(),
        "`w[1]`: expected a string, found a number at line 1, column 13"
    );
}

// ---------------------------------------------------------------------
// Wildcards and errors
// ---------------------------------------------------------------------

#[test]
fn wildcards_edit_every_match_or_none() {
    let mut doc = json(r#"{"a": {"v": 1}, "b": {"v": 2}, "c": {}}"#);
    doc.set("*.v", 0).unwrap();
    assert_eq!(
        doc.to_string(),
        r#"{"a": {"v": 0}, "b": {"v": 0}, "c": {"v": 0}}"#
    );
    let before = doc.to_string();
    let mut doc2 = json(r#"{"a": {"v": 1}, "b": "text"}"#);
    let err = doc2.set("*.v", 0).unwrap_err();
    assert_eq!(err.kind(), ErrorKind::Type);
    assert_eq!(doc2.to_string(), r#"{"a": {"v": 1}, "b": "text"}"#);
    assert!(doc.remove("*.v").unwrap());
    assert_eq!(doc.to_string(), r#"{"a": {}, "b": {}, "c": {}}"#);
    assert_ne!(doc.to_string(), before);
}

#[test]
fn failed_edits_change_nothing_and_say_why() {
    let mut doc = json(PACKAGE);
    let cases: &[(&str, ErrorKind, &str)] = &[
        (
            "name.first",
            ErrorKind::Type,
            "`name`: expected an object (for the key `first`), found a string at line 2, column 11",
        ),
        (
            "files[3]",
            ErrorKind::NotFound,
            "`files[3]`: past the end of the array (1 item); add items with `edit_array`",
        ),
        (
            "list[0]",
            ErrorKind::NotFound,
            "`list`: not set, so it has no items (set the whole array, or add items with `edit_array`)",
        ),
        (
            "",
            ErrorKind::Path,
            "the root: can't be replaced by an edit (parse a new document instead) at line 1, column 1",
        ),
        (
            "a..b",
            ErrorKind::Path,
            "`a..b` isn't a path: expected a key at column 3",
        ),
    ];
    for &(path, kind, message) in cases {
        let err = doc.set(path, 1).unwrap_err();
        assert_eq!(err.kind(), kind, "{path}");
        assert_eq!(err.to_string(), message, "{path}");
        assert_eq!(doc.to_string(), PACKAGE);
    }
    let err = doc.edit_array("name", |_| {}).unwrap_err();
    assert_eq!(
        err.to_string(),
        "`name`: expected an array, found a string at line 2, column 11"
    );
    assert_eq!(doc.remove("").unwrap_err().kind(), ErrorKind::Path);
}

#[test]
fn edits_keep_a_byte_order_mark_and_line_endings() {
    let mut doc = json("\u{feff}{\r\n  \"a\": 1\r\n}");
    doc.set("b", 2).unwrap();
    assert_eq!(
        doc.to_string(),
        "\u{feff}{\r\n  \"a\": 1,\r\n  \"b\": 2\r\n}"
    );
}

#[test]
fn edited_documents_read_and_edit_again() {
    let mut doc = json(PACKAGE);
    for i in 0..50 {
        doc.set(format!("deps.p{i}"), format!("^{i}.0.0")).unwrap();
    }
    for i in (0..50).step_by(2) {
        assert!(doc.remove(format!("deps.p{i}")).unwrap());
    }
    let deps = doc.get("deps").unwrap().as_object().unwrap();
    assert_eq!(deps.len(), 25);
    assert_eq!(deps.get("p49").and_then(|v| v.as_str()), Some("^49.0.0"));
    assert_eq!(Document::parse(doc.source()).unwrap(), doc);
}

// ---------------------------------------------------------------------
// Files
// ---------------------------------------------------------------------

fn scratch(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "forgo_lib_json-editing-{}-{name}",
        std::process::id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir.join(name)
}

#[test]
fn edit_file_in_place_writes_only_changes() {
    let path = scratch("package.json");
    std::fs::write(&path, PACKAGE).unwrap();
    assert!(edit_file_in_place(&path, |doc| doc.set("version", "1.0.0")).unwrap());
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        PACKAGE.replace("0.1.0", "1.0.0")
    );
    assert!(!edit_file_in_place(&path, |doc| doc.insert("version", "2.0.0")).unwrap());
    let err = edit_file_in_place(&path, |doc| doc.set("name.x", 1)).unwrap_err();
    assert_eq!(err.file(), Some(path.as_path()));
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        PACKAGE.replace("0.1.0", "1.0.0")
    );

    let tsconfig = scratch("tsconfig.json");
    std::fs::write(&tsconfig, "{\n  // strict\n  \"strict\": true,\n}\n").unwrap();
    assert!(edit_file_in_place(&tsconfig, |doc| doc.set("strict", false)).is_err());
    edit_file_in_place_with(&tsconfig, &ParseOptions::jsonc(), |doc| {
        doc.set("strict", false)
    })
    .unwrap();
    assert_eq!(
        std::fs::read_to_string(&tsconfig).unwrap(),
        "{\n  // strict\n  \"strict\": false,\n}\n"
    );
    std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    std::fs::remove_dir_all(tsconfig.parent().unwrap()).unwrap();
}
