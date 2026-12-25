//! Paths, typed reads, selection, wildcard edits, files and errors.

use forgo_lib_toml::{
    Datetime, Document, ErrorKind, Item, ParseOptions, Path, Seg, Value, edit_file_in_place,
};
use std::collections::{BTreeMap, HashMap};

const MANIFEST: &str = "\
[package]
name = \"demo\"
version = \"0.1.0\"
rust-version = 1.88
authors = [\"A\", \"B\"]

[dependencies]
serde = { version = \"1\", features = [\"derive\"] }
anyhow = \"1\"

[target.'cfg(unix)'.dependencies]
libc = \"0.2\"

[target.'cfg(windows)'.dependencies]
windows-sys = { version = \"0.59\" }

[[bin]]
name = \"a\"

[[bin]]
name = \"b\"
";

fn doc() -> Document {
    Document::parse(MANIFEST).unwrap()
}

// ---------------------------------------------------------------------
// The path syntax
// ---------------------------------------------------------------------

#[test]
fn paths_read_keys_indexes_and_wildcards() {
    let p = Path::parse(r#"a."b.c".'d e'[0][12].*.f"#).unwrap();
    assert_eq!(
        p.segments(),
        [
            Seg::key("a"),
            Seg::key("b.c"),
            Seg::key("d e"),
            Seg::Index(0),
            Seg::Index(12),
            Seg::Wildcard,
            Seg::key("f"),
        ]
    );
    assert!(p.has_wildcard());
    assert_eq!(Path::parse("").unwrap(), Path::root());
    assert_eq!(
        Path::parse("  a . b  ").unwrap().segments(),
        [Seg::key("a"), Seg::key("b")]
    );
    assert_eq!(
        Path::parse("[0].name").unwrap().segments(),
        [Seg::Index(0), Seg::key("name")]
    );
    assert_eq!(
        Path::parse("list[*]").unwrap().segments(),
        [Seg::key("list"), Seg::Wildcard]
    );
    assert_eq!(Path::parse("*").unwrap().segments(), [Seg::Wildcard]);
}

#[test]
fn quoted_keys_decode_escapes() {
    let p = Path::parse(r#""tab\there"."\u00e9"."\x41""#).unwrap();
    assert_eq!(
        p.segments(),
        [Seg::key("tab\there"), Seg::key("é"), Seg::key("A")]
    );
    // A literal key has no escapes.
    let p = Path::parse(r#"'C:\path'"#).unwrap();
    assert_eq!(p.segments(), [Seg::key(r"C:\path")]);
}

#[test]
fn malformed_paths_say_where() {
    for (text, column) in [
        ("a..b", 3),
        ("a.", 3),
        (".a", 1),
        ("a.[0]", 3),
        ("a[x]", 3),
        ("a[0", 4),
        ("\"open", 1),
        ("'open", 1),
        ("a b", 3),
        (r#""\q""#, 2),
        (r#""\uD800""#, 2),
    ] {
        let err = forgo_lib_toml::Error::from(Path::parse(text).unwrap_err());
        assert_eq!(err.kind(), ErrorKind::Path, "{text}");
        assert!(
            err.message().ends_with(&format!("at column {column}")),
            "{text}: {}",
            err.message()
        );
    }
}

#[test]
fn paths_display_as_they_parse() {
    for text in [
        "package.version",
        r#"dependencies."my.crate".features[0]"#,
        "target.*.dependencies",
        "bin[1].name",
        "[3]",
        "*",
        r#""""#,
        r#""tab\there""#,
        "a[0][1].*.b",
    ] {
        let p = Path::parse(text).unwrap();
        assert_eq!(p.to_string(), text);
        assert_eq!(Path::parse(&p.to_string()).unwrap(), p);
    }
    // Literal keys come back as basic strings.
    assert_eq!(
        Path::parse("target.'cfg(unix)'").unwrap().to_string(),
        r#"target."cfg(unix)""#
    );
    let owned: Path<'static> = "a.b".parse().unwrap();
    assert_eq!(owned.len(), 2);
}

#[test]
fn keys_as_they_are_have_no_syntax() {
    let doc = Document::parse("\"a.b\" = 1\n[a]\nb = 2\n").unwrap();
    assert_eq!(doc.get(["a.b"]).and_then(|v| v.as_i64()), Some(1));
    assert_eq!(doc.get("a.b").and_then(|v| v.as_i64()), Some(2));
    assert_eq!(doc.get(r#""a.b""#).and_then(|v| v.as_i64()), Some(1));
    let keys = vec!["a".to_string(), "b".to_string()];
    assert_eq!(doc.get(keys.as_slice()).and_then(|v| v.as_i64()), Some(2));
    assert_eq!(doc.get(&keys).and_then(|v| v.as_i64()), Some(2));
    let path = Path::root().join("a").join("b");
    assert_eq!(doc.get(&path).and_then(|v| v.as_i64()), Some(2));
}

// ---------------------------------------------------------------------
// Reading
// ---------------------------------------------------------------------

#[test]
fn get_follows_tables_and_arrays() {
    let d = doc();
    assert_eq!(d.get("package.name").and_then(|v| v.as_str()), Some("demo"));
    assert_eq!(
        d.get("package.authors[1]").and_then(|v| v.as_str()),
        Some("B")
    );
    assert_eq!(d.get("bin[1].name").and_then(|v| v.as_str()), Some("b"));
    assert_eq!(
        d.get(r#"target."cfg(unix)".dependencies.libc"#)
            .and_then(|v| v.as_str()),
        Some("0.2")
    );
    assert!(d.get("package.missing").is_none());
    assert!(d.get("package.name.inner").is_none());
    assert!(d.get("bin[9]").is_none());
    // A malformed path reads as nothing.
    assert!(d.get("package..name").is_none());
    // A wildcard gives the first match.
    assert_eq!(d.get("bin[*].name").and_then(|v| v.as_str()), Some("a"));
    assert!(d.contains("dependencies.serde.features"));
    assert!(!d.contains("dependencies.clap"));
    assert!(matches!(d.get(""), Some(Value::Table(_))));
}

#[test]
fn get_as_reads_rust_types() {
    let d = doc();
    let name: &str = d.get_as("package.name").unwrap();
    let owned: String = d.get_as("package.version").unwrap();
    let rust: f64 = d.get_as("package.rust-version").unwrap();
    let authors: Vec<String> = d.get_as("package.authors").unwrap();
    let missing: Option<bool> = d.get_as("package.publish").unwrap();
    let present: Option<&str> = d.get_as("package.name").unwrap();
    let deps: BTreeMap<String, Item> = d.get_as("dependencies").unwrap();
    let names: HashMap<String, String> = d.get_as("bin[0]").unwrap();
    assert_eq!((name, owned.as_str(), rust), ("demo", "0.1.0", 1.88));
    assert_eq!(authors, ["A", "B"]);
    assert_eq!((missing, present), (None, Some("demo")));
    assert_eq!(deps.keys().collect::<Vec<_>>(), ["anyhow", "serde"]);
    assert_eq!(names["name"], "a");

    let n = Document::parse("big = 300\nneg = -1\nwhole = 2\n").unwrap();
    assert_eq!(n.get_as::<u16>("big").unwrap(), 300);
    assert_eq!(n.get_as::<f64>("whole").unwrap(), 2.0);
    assert_eq!(n.get_as::<i8>("neg").unwrap(), -1);
}

#[test]
fn get_as_errors_name_the_path() {
    let d = doc();
    let e = d.get_as::<u32>("package.name").unwrap_err();
    assert_eq!(e.kind(), ErrorKind::Type);
    assert_eq!(e.path().unwrap().to_string(), "package.name");
    assert_eq!(
        e.to_string(),
        "`package.name`: expected an integer, found a string at line 2, column 8"
    );

    let e = d.get_as::<String>("package.edition").unwrap_err();
    assert_eq!(e.kind(), ErrorKind::NotFound);
    assert_eq!(e.to_string(), "`package.edition`: not set");

    let e = d.get_as::<Vec<u8>>("package.authors").unwrap_err();
    assert_eq!(e.path().unwrap().to_string(), "package.authors[0]");

    let e = d
        .get_as::<BTreeMap<String, String>>("dependencies")
        .unwrap_err();
    assert_eq!(e.path().unwrap().to_string(), "dependencies.serde");
    assert_eq!(e.message(), "expected a string, found a table");

    let e = d.get_as::<String>("package.name.inner").unwrap_err();
    assert_eq!(e.kind(), ErrorKind::Type);
    assert_eq!(
        e.to_string(),
        "`package.name`: expected a table (for the key `inner`), found a string at line 2, column 8"
    );

    let e = d.get_as::<String>("bin.name").unwrap_err();
    assert_eq!(e.kind(), ErrorKind::Type);

    let e = d.get_as::<String>("a..b").unwrap_err();
    assert_eq!(e.kind(), ErrorKind::Path);

    let n = Document::parse("big = 300\n").unwrap();
    let e = n.get_as::<u8>("big").unwrap_err();
    assert_eq!(
        e.to_string(),
        "`big`: 300 is out of range for u8 (from 0 to 255) at line 1, column 7"
    );
}

#[test]
fn typed_read_errors_say_where_the_value_is() {
    let doc = Document::parse(
        r#"top = "x"
"quoted key" = "y"
a.b.c = "z"
inline = { n = "1", list = [1, "two"] }
long = """
text"""
"esc\u0061ped" = "w"

[table]
items = [
  "one",
  2,
]
"#,
    )
    .unwrap();
    let at = |path: &str| {
        let e = doc.get_as::<bool>(path).unwrap_err();
        (e.line(), e.column())
    };
    // The value, after the `=`.
    assert_eq!(at("top"), (Some(1), Some(7)));
    assert_eq!(at(r#""quoted key""#), (Some(2), Some(16)));
    assert_eq!(at("a.b.c"), (Some(3), Some(9)));
    assert_eq!(at("inline.n"), (Some(4), Some(16)));
    assert_eq!(at("long"), (Some(5), Some(8)));
    // A string item where its quote is; another item where its array is.
    assert_eq!(at("inline.list[1]"), (Some(4), Some(32)));
    assert_eq!(at("table.items[0]"), (Some(11), Some(3)));
    assert_eq!(at("table.items[1]"), (Some(10), Some(9)));
    // A table where its key is: in a header, or dotted.
    assert_eq!(at("table"), (Some(9), Some(2)));
    assert_eq!(at("a.b"), (Some(3), Some(3)));
    // Nothing to point at: a key with escapes, or a value that's missing.
    assert_eq!(at("escaped"), (None, None));
    assert_eq!(at("missing"), (None, None));
    // From a value, the path is relative and the position the same.
    let e = doc.get("inline").unwrap().get_as::<u8>("n").unwrap_err();
    assert_eq!(
        e.to_string(),
        "`n`: expected an integer, found a string at line 4, column 16"
    );
}

#[test]
fn views_iterate_and_paths_name_their_keys() {
    let doc = Document::parse(
        "[dependencies]\nserde = \"1\"\nlog = \"0.4\"\n[package]\nkeywords = [\"a\", \"b\"]\n",
    )
    .unwrap();
    let deps = doc.get("dependencies").and_then(|v| v.as_table()).unwrap();
    let mut names = Vec::new();
    for (name, version) in deps {
        names.push(format!("{name} {}", version.as_str().unwrap()));
    }
    assert_eq!(names, ["serde 1", "log 0.4"]);
    let keywords = doc
        .get("package.keywords")
        .and_then(|v| v.as_array())
        .unwrap();
    let words: Vec<&str> = keywords
        .into_iter()
        .rev()
        .filter_map(|v| v.as_str())
        .collect();
    assert_eq!(words, ["b", "a"]);
    // The key each match of a wildcard stands for.
    let names: Vec<String> = doc
        .select("dependencies.*")
        .filter_map(|(path, _)| path.last_key().map(str::to_string))
        .collect();
    assert_eq!(names, ["serde", "log"]);
    assert_eq!(Path::parse("bin[0]").unwrap().last_key(), None);
    // A path can be an owned `String`.
    let name = String::from("serde");
    assert!(doc.get(format!("dependencies.{name}")).is_some());
}

#[test]
fn errors_say_what_to_fix() {
    let msg = |text: &str| Document::parse(text).unwrap_err().to_string();
    // A second definition says where the first is.
    assert_eq!(
        msg("[server]\nport = 1\nport = 2\n"),
        "the key `port` is defined twice (first on line 2) at line 3, column 1"
    );
    assert_eq!(
        msg("[a]\nx = 1\n[a]\n"),
        "the table `a` is defined twice (first on line 1) at line 3, column 1"
    );
    // What isn't closed, where it opens; what was meant to be a string.
    assert_eq!(
        msg("deps = [\"a\",\nname = \"x\"\n"),
        "this `[` is never closed (no `]` after it) at line 1, column 8"
    );
    assert_eq!(
        msg("t = { a = 1"),
        "this `{` is never closed (no `}` after it) at line 1, column 5"
    );
    assert_eq!(
        msg("[package]\nname = demo\n"),
        "expected a value, found `demo` (a string is quoted: `\"demo\"`) at line 2, column 8"
    );
    assert_eq!(
        msg("version = 0.1.0\n"),
        "malformed float (a string is quoted: `\"0.1.0\"`) at line 1, column 11"
    );
    assert_eq!(
        msg("a\n"),
        "expected `=` after the key, found the end of the line at line 1, column 2"
    );
    // Keys that need quotes in a path.
    let d = Document::parse("[dependencies]\n\"my.crate\" = \"1\"\n").unwrap();
    assert_eq!(
        d.get_as::<&str>("dependencies.my.crate")
            .unwrap_err()
            .to_string(),
        "`dependencies.my.crate`: not set (for the key `my.crate`, quote it: `dependencies.\"my.crate\"`)"
    );
    assert_eq!(
        d.get_as::<&str>("dependencies.my crate")
            .unwrap_err()
            .to_string(),
        "`dependencies.my crate` isn't a path: a space can only be in a quoted key, as in `\"a b\"` at column 17"
    );
}

#[test]
fn select_finds_every_match_in_order() {
    let d = doc();
    let found: Vec<String> = d
        .select("target.*.dependencies.*")
        .map(|(p, _)| p.to_string())
        .collect();
    assert_eq!(
        found,
        [
            r#"target."cfg(unix)".dependencies.libc"#,
            r#"target."cfg(windows)".dependencies.windows-sys"#,
        ]
    );
    let names: Vec<&str> = d
        .select("bin[*].name")
        .filter_map(|(_, v)| v.as_str())
        .collect();
    assert_eq!(names, ["a", "b"]);
    assert_eq!(d.select("dependencies.*").len(), 2);
    assert_eq!(d.select("package.name").len(), 1);
    assert_eq!(d.select("package.missing").len(), 0);
    // Wildcards over scalars match nothing.
    assert_eq!(d.select("package.name.*").len(), 0);
    let root: Vec<String> = d.select("*").map(|(p, _)| p.to_string()).collect();
    assert_eq!(root, ["package", "dependencies", "target", "bin"]);
    assert_eq!(d.select("a..b").len(), 0);
}

#[test]
fn values_read_as_scalars() {
    let d =
        Document::parse("i = 3\nn = -3\nf = 1.5\nb = true\ns = \"x\"\nt = 1979-05-27\n").unwrap();
    let get = |k: &str| d.get(k).unwrap();
    assert_eq!(get("i").as_i64(), Some(3));
    assert_eq!(get("i").as_u64(), Some(3));
    assert_eq!(get("n").as_u64(), None);
    assert_eq!(get("i").as_f64(), Some(3.0));
    assert_eq!(get("f").as_f64(), Some(1.5));
    assert_eq!(get("f").as_i64(), None);
    assert_eq!(get("b").as_bool(), Some(true));
    assert_eq!(get("s").as_str(), Some("x"));
    assert_eq!(
        get("t").as_datetime().map(|d| d.to_string()).as_deref(),
        Some("1979-05-27")
    );
    assert_eq!(get("t").type_name(), "datetime");
    assert_eq!(get("s").to_string(), "\"x\"");
    let arr = Document::parse("a = [1, { b = 2 }]\n").unwrap();
    assert_eq!(arr.get("a").unwrap().to_string(), "[1, { b = 2 }]");
}

// ---------------------------------------------------------------------
// Writing
// ---------------------------------------------------------------------

#[test]
fn set_insert_and_remove_take_string_paths() {
    let mut d = doc();
    d.set("package.version", "0.2.0").unwrap();
    d.set("bin[1].name", "c").unwrap();
    assert!(d.insert("package.edition", "2024").unwrap());
    // `insert` never overwrites.
    assert!(!d.insert("package.edition", "2021").unwrap());
    assert!(d.remove("dependencies.anyhow").unwrap());
    assert!(!d.remove("dependencies.anyhow").unwrap());
    assert_eq!(d.get_as::<&str>("package.version").unwrap(), "0.2.0");
    assert_eq!(d.get_as::<&str>("package.edition").unwrap(), "2024");
    assert_eq!(d.get_as::<&str>("bin[1].name").unwrap(), "c");
    let text = d.to_string();
    assert!(text.contains("version = \"0.2.0\"\nrust-version"), "{text}");
    assert!(!text.contains("anyhow"));
}

#[test]
fn wildcard_writes_change_every_match() {
    let mut d = doc();
    d.set("bin[*].test", false).unwrap();
    assert_eq!(d.select("bin[*].test").len(), 2);
    assert!(d.remove("bin[*].test").unwrap());
    assert_eq!(d.select("bin[*].test").len(), 0);
    assert_eq!(d.to_string(), MANIFEST);

    let mut lock = Document::parse(
        "[[package]]\nname = \"a\"\ndependencies = [\"b 1.0.0\"]\n\n[[package]]\nname = \"b\"\n\n[[package]]\nname = \"c\"\ndependencies = [\"b 1.0.0\", \"a\"]\n",
    )
    .unwrap();
    let changed = lock
        .edit_array("package[*].dependencies", |deps| {
            for d in deps.iter_mut() {
                if d.as_str() == Some("b 1.0.0") {
                    *d = Item::from("b 2.0.0");
                }
            }
        })
        .unwrap();
    assert!(changed);
    assert_eq!(
        lock.select("package[*].dependencies[*]")
            .filter(|(_, v)| v.as_str() == Some("b 2.0.0"))
            .count(),
        2
    );
    // The package without dependencies got none.
    assert!(lock.get("package[1].dependencies").is_none());
}

#[test]
fn wildcard_writes_are_all_or_nothing() {
    let mut d = doc();
    let before = d.to_string();
    // `serde` is an inline table, `anyhow` a string: setting a key under
    // both fails on `anyhow`, and changes neither.
    let err = d.set("dependencies.*.optional", true).unwrap_err();
    assert_eq!(err.kind(), ErrorKind::Type);
    assert_eq!(d.to_string(), before);
    assert!(d.get("dependencies.serde.optional").is_none());

    // The same with the string first: the inline table is edited before
    // the string fails, and the edit is undone.
    let text = "[dependencies]\nanyhow = \"1\"\nserde = { version = \"1\" }\n";
    let mut d = Document::parse(text).unwrap();
    let err = d.set("dependencies.*.optional", true).unwrap_err();
    assert_eq!(err.kind(), ErrorKind::Type);
    assert_eq!(d.to_string(), text);
    assert!(d.get("dependencies.serde.optional").is_none());
}

#[test]
fn edit_errors_have_kinds_and_paths() {
    let mut d = doc();
    let e = d.set("package.name.inner", 1).unwrap_err();
    assert_eq!(e.kind(), ErrorKind::Type);
    assert_eq!(e.path().unwrap().to_string(), "package.name");
    let e = d.set("", 1).unwrap_err();
    assert_eq!(e.kind(), ErrorKind::Path);
    let e = d.edit_array("package.name", |_| {}).unwrap_err();
    assert_eq!(e.kind(), ErrorKind::Type);
    // An array of tables only grows at the end.
    assert!(!d.edit_array("bin", |_| {}).unwrap());
    let e = d.edit_array("bin", |b| b.clear()).unwrap_err();
    assert_eq!(e.kind(), ErrorKind::Unsupported);
    let e = d.set("a..b", 1).unwrap_err();
    assert_eq!(e.kind(), ErrorKind::Path);
    assert_eq!(d.to_string(), MANIFEST);
}

#[test]
fn items_read_toml_values() {
    assert_eq!("42".parse::<Item>().unwrap(), Item::Integer(42));
    assert_eq!("\"x\"".parse::<Item>().unwrap(), Item::from("x"));
    assert_eq!(
        "{ a = 1, b = [true] }".parse::<Item>().unwrap(),
        Item::table([("a", Item::from(1)), ("b", Item::array([Item::from(true)]))])
    );
    for bad in ["x", "1 2", "1\ny = 2", ""] {
        assert!(bad.parse::<Item>().is_err(), "{bad:?}");
    }
    let item = Item::from(vec!["a", "b"]);
    assert_eq!(item.as_array().map(|a| a.len()), Some(2));
    assert_eq!(item.to_string(), r#"["a", "b"]"#);
    let t = Item::table([("k", Item::from(1.5))]);
    assert_eq!(t.get("k").and_then(Item::as_f64), Some(1.5));
    assert_eq!(t.type_name(), "table");
}

#[test]
fn datetimes_read_from_text() {
    let d: Datetime = "1979-05-27T07:32:00Z".parse().unwrap();
    assert_eq!(d.to_string(), "1979-05-27T07:32:00Z");
    assert_eq!("07:32".parse::<Datetime>().unwrap().to_string(), "07:32:00");
    let e = "1979-13-01".parse::<Datetime>().unwrap_err();
    assert_eq!(e.kind(), ErrorKind::Datetime);
    assert!("1979-05-27 x".parse::<Datetime>().is_err());
}

#[test]
fn documents_parse_with_from_str() {
    let d: Document = "a = 1\n".parse().unwrap();
    assert_eq!(d.get_as::<i64>("a").unwrap(), 1);
    let e = "a = \n".parse::<Document>().unwrap_err();
    assert_eq!(e.kind(), ErrorKind::Syntax);
    assert_eq!((e.line(), e.column()), (Some(1), Some(5)));
}

// ---------------------------------------------------------------------
// Files
// ---------------------------------------------------------------------

fn scratch(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("forgo-toml-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn read_remembers_the_file_for_errors() {
    let dir = scratch("read");
    let path = dir.join("Cargo.toml");
    std::fs::write(&path, "[package]\nversion = 1\n").unwrap();
    let doc = Document::read(&path).unwrap();
    let e = doc.get_as::<&str>("package.version").unwrap_err();
    assert_eq!(e.file(), Some(path.as_path()));
    assert_eq!(
        e.to_string(),
        format!(
            "{}:2:11: `package.version`: expected a string, found an integer",
            path.display()
        )
    );

    std::fs::write(&path, "a = 1\na = 2\n").unwrap();
    let e = Document::read(&path).unwrap_err();
    assert_eq!(e.kind(), ErrorKind::Duplicate);
    assert_eq!(
        e.to_string(),
        format!(
            "{}:2:1: the key `a` is defined twice (first on line 1)",
            path.display()
        )
    );

    let e = Document::read(dir.join("missing.toml")).unwrap_err();
    assert_eq!(e.kind(), ErrorKind::Io);
    assert!(std::error::Error::source(&e).is_some());
    assert!(
        e.to_string()
            .starts_with(&dir.join("missing.toml").display().to_string())
    );

    let opts = ParseOptions::default().for_editing();
    std::fs::write(&path, "a = 1\n").unwrap();
    assert!(Document::read_with(&path, &opts).is_ok());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn edit_file_in_place_replaces_the_file_atomically() {
    let dir = scratch("edit");
    let path = dir.join("Cargo.toml");
    std::fs::write(&path, MANIFEST).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o640)).unwrap();
    }
    let changed = edit_file_in_place(&path, |doc| doc.set("package.version", "0.3.0")).unwrap();
    assert!(changed);
    let text = std::fs::read_to_string(&path).unwrap();
    assert_eq!(text, MANIFEST.replace("0.1.0", "0.3.0"));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o640);
    }
    // Nothing to change: the file isn't written.
    let changed = edit_file_in_place(&path, |doc| doc.set("package.version", "0.3.0")).unwrap();
    assert!(!changed);
    // A failing edit leaves the file as it was, and says which file.
    let e = edit_file_in_place(&path, |doc| doc.set("package.version.x", 1)).unwrap_err();
    assert_eq!(e.file(), Some(path.as_path()));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), text);
    // No temporary files are left behind.
    let names: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, ["Cargo.toml"]);
    let _ = std::fs::remove_dir_all(dir);
}

#[cfg(unix)]
#[test]
fn edit_file_in_place_follows_a_symbolic_link() {
    let dir = scratch("symlink");
    std::fs::create_dir_all(dir.join("real")).unwrap();
    let target = dir.join("real/Cargo.toml");
    let link = dir.join("Cargo.toml");
    std::fs::write(&target, MANIFEST).unwrap();
    std::os::unix::fs::symlink("real/Cargo.toml", &link).unwrap();
    assert!(edit_file_in_place(&link, |doc| doc.set("package.version", "0.3.0")).unwrap());
    // The file it points to is edited, and the link stays a link.
    assert_eq!(
        std::fs::read_to_string(&target).unwrap(),
        MANIFEST.replace("0.1.0", "0.3.0")
    );
    assert!(
        std::fs::symlink_metadata(&link)
            .unwrap()
            .file_type()
            .is_symlink()
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn errors_are_send_sync_and_clone() {
    fn check<T: Send + Sync + Clone + std::error::Error + 'static>() {}
    check::<forgo_lib_toml::Error>();
    fn shared<T: Send + Sync>() {}
    shared::<Document>();
    shared::<Value<'static>>();
    shared::<Path<'static>>();
    shared::<Item>();
}
