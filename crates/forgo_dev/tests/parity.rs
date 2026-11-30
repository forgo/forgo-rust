//! forgo_lib_toml and forgo_lib_yaml share one API: the same data in each
//! format must give the same matches, values, paths, errors and edits.
//! Collections keep each format's words (TOML's tables and arrays are
//! YAML's mappings and sequences); everything else is identical.

const TOML: &str = r#"
name = "demo"
version = "0.1.0"
ports = [80, 443]
keywords = ["yaml", "toml"]

[deps.serde]
version = "1"
features = ["derive"]

[deps.anyhow]
version = "1"

[[bin]]
name = "a"

[[bin]]
name = "b"
"#;

const YAML: &str = r#"
name: demo
version: 0.1.0
ports: [80, 443]
keywords: [yaml, toml]
deps:
  serde:
    version: "1"
    features: [derive]
  anyhow:
    version: "1"
bin:
  - name: a
  - name: b
"#;

fn docs() -> (forgo_lib_toml::Document, forgo_lib_yaml::Document) {
    (
        forgo_lib_toml::Document::parse(TOML).unwrap(),
        forgo_lib_yaml::Document::parse(YAML).unwrap(),
    )
}

/// TOML's words for collections, as YAML says them.
fn yaml_words(s: &str) -> String {
    s.replace("an array", "a sequence")
        .replace("a table", "a mapping")
}

const PATHS: &[&str] = &[
    "name",
    "ports[1]",
    "deps.serde.features[0]",
    "deps.*.version",
    "bin[*].name",
    "*",
    "deps.*",
    "keywords[*]",
    "bin[5].name",
    "deps.missing",
    "name.first",
    r#"deps."serde".version"#,
];

#[test]
fn the_same_paths_select_the_same_values() {
    let (t, y) = docs();
    for path in PATHS {
        let tm: Vec<(String, Option<String>)> = t
            .select(*path)
            .map(|(p, v)| {
                (
                    p.to_string(),
                    v.as_str()
                        .map(str::to_string)
                        .or(v.as_i64().map(|i| i.to_string())),
                )
            })
            .collect();
        let ym: Vec<(String, Option<String>)> = y
            .select(*path)
            .map(|(p, v)| {
                (
                    p.to_string(),
                    v.as_str()
                        .map(str::to_string)
                        .or(v.as_i64().map(|i| i.to_string())),
                )
            })
            .collect();
        assert_eq!(tm, ym, "{path}");
        assert_eq!(t.contains(*path), y.contains(*path), "{path}");
        assert_eq!(
            t.get(*path).map(|v| v
                .type_name()
                .replace("array", "sequence")
                .replace("table", "mapping")),
            y.get(*path).map(|v| v.type_name().to_string()),
            "{path}"
        );
    }
}

#[test]
fn typed_reads_give_the_same_values_and_errors() {
    let (t, y) = docs();
    assert_eq!(
        t.get_as::<String>("version").unwrap(),
        y.get_as::<String>("version").unwrap()
    );
    assert_eq!(
        t.get_as::<Vec<u16>>("ports").unwrap(),
        y.get_as::<Vec<u16>>("ports").unwrap()
    );
    assert_eq!(
        t.get_as::<Vec<String>>("keywords").unwrap(),
        y.get_as::<Vec<String>>("keywords").unwrap()
    );
    assert_eq!(
        t.get_as::<Option<bool>>("debug").unwrap(),
        y.get_as::<Option<bool>>("debug").unwrap()
    );
    for path in [
        "name",
        "ports",
        "ports[2]",
        "keywords[0]",
        "deps.serde",
        "name.first",
        "bin[0].name.x",
        "a..b",
        "bin[9]",
    ] {
        let te = t.get_as::<u8>(path).unwrap_err();
        let ye = y.get_as::<u8>(path).unwrap_err();
        same_error(&te, &ye, path);
    }
    let te = t.get_as::<Vec<u8>>("keywords").unwrap_err();
    let ye = y.get_as::<Vec<u8>>("keywords").unwrap_err();
    same_error(&te, &ye, "keywords");
    let te = t.get_as::<u8>("ports[1]").unwrap_err();
    let ye = y.get_as::<u8>("ports[1]").unwrap_err();
    same_error(&te, &ye, "ports[1]");
}

/// The same kind, message and path; a position in both or neither (the
/// columns differ with the syntax).
fn same_error(te: &forgo_lib_toml::Error, ye: &forgo_lib_yaml::Error, what: &str) {
    assert_eq!(
        format!("{:?}", te.kind()),
        format!("{:?}", ye.kind()),
        "{what}"
    );
    assert_eq!(yaml_words(te.message()), ye.message(), "{what}");
    assert_eq!(
        te.path().map(ToString::to_string),
        ye.path().map(ToString::to_string),
        "{what}"
    );
    assert_eq!(te.line().is_some(), ye.line().is_some(), "{what}");
}

#[test]
fn paths_parse_and_display_alike() {
    for text in [
        "a.b",
        r#"a."b.c"[0].*"#,
        "'x y'.z",
        "[3]",
        "",
        "a..b",
        "a[x]",
        r#""open"#,
        "a b",
    ] {
        let t = forgo_lib_toml::Path::parse(text);
        let y = forgo_lib_yaml::Path::parse(text);
        match (t, y) {
            (Ok(t), Ok(y)) => assert_eq!(t.to_string(), y.to_string(), "{text}"),
            (Err(t), Err(y)) => assert_eq!(t.to_string(), y.to_string(), "{text}"),
            (t, y) => panic!("{text}: {t:?} vs {y:?}"),
        }
    }
}

#[test]
fn the_same_edits_change_the_same_values() {
    let (mut t, mut y) = docs();
    t.set("deps.*.version", "2").unwrap();
    y.set("deps.*.version", "2").unwrap();
    assert_eq!(
        t.insert("deps.serde.optional", true).unwrap(),
        y.insert("deps.serde.optional", true).unwrap()
    );
    assert_eq!(
        t.insert("name", "other").unwrap(),
        y.insert("name", "other").unwrap()
    );
    assert_eq!(t.remove("bin[0]").unwrap(), y.remove("bin[0]").unwrap());
    assert_eq!(
        t.remove("deps.nothing").unwrap(),
        y.remove("deps.nothing").unwrap()
    );
    assert_eq!(
        t.edit_string_set("keywords", |k| k.push("json".into()))
            .unwrap(),
        y.edit_string_set("keywords", |k| k.push("json".into()))
            .unwrap()
    );
    let te = t.set("name.first", 1).unwrap_err();
    let ye = y.set("name.first", 1).unwrap_err();
    same_error(&te, &ye, "name.first");
    for path in [
        "deps.*.version",
        "deps.serde.optional",
        "bin[*].name",
        "keywords[*]",
        "name",
    ] {
        let tm: Vec<String> = t
            .select(path)
            .map(|(p, v)| {
                format!(
                    "{p}={:?}",
                    v.as_str()
                        .map(str::to_string)
                        .or(v.as_bool().map(|b| b.to_string()))
                )
            })
            .collect();
        let ym: Vec<String> = y
            .select(path)
            .map(|(p, v)| {
                format!(
                    "{p}={:?}",
                    v.as_str()
                        .map(str::to_string)
                        .or(v.as_bool().map(|b| b.to_string()))
                )
            })
            .collect();
        assert_eq!(tm, ym, "{path}");
    }
}
