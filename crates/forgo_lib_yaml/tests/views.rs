//! Reading through views: aliases resolve to the nodes they name, `<<`
//! merge keys add their mappings' entries, and edits never go through
//! either.

use forgo_lib_yaml::{Document, Elem, ErrorKind, Map, Node, Seq, Value};
use std::collections::BTreeMap;

const COMPOSE: &str = "\
x-defaults: &defaults
  restart: always
  image: app:1.0
  logging: &logging
    driver: json-file
x-limits: &limits
  memory: 512M
  restart: on-failure
services:
  web:
    <<: [*defaults, *limits]
    image: app:1.1
    ports: [80]
  worker:
    <<: *defaults
    logging: *logging
";

fn doc() -> Document {
    Document::parse(COMPOSE).unwrap()
}

fn keys(m: Map<'_>) -> Vec<String> {
    m.keys().map(ToString::to_string).collect()
}

#[test]
fn aliases_read_as_the_nodes_they_name() {
    let d = doc();
    assert_eq!(
        d.get("services.worker.logging.driver")
            .and_then(|v| v.as_str()),
        Some("json-file")
    );
    let logging = d.get("services.worker.logging").unwrap();
    assert_eq!(logging.type_name(), "mapping");
    assert_eq!(logging.elem().meta().anchor(), Some("logging"));
    // The latest anchor before the alias counts.
    let d = Document::parse("a: &x 1\nb: *x\nc: &x 2\nd: [*x]\n").unwrap();
    assert_eq!(d.get_as::<i64>("b").unwrap(), 1);
    assert_eq!(d.get_as::<Vec<i64>>("d").unwrap(), [2]);
    // An alias that names no anchor (only code builds one) stays an alias.
    let mut built = Document::new(Elem::map());
    built.set("a", Node::Alias("nowhere".into())).unwrap();
    assert_eq!(built.get("a").map(|v| v.type_name()), Some("alias"));
}

#[test]
fn merge_keys_add_entries_the_mapping_does_not_have() {
    let d = doc();
    let web = d.get("services.web").and_then(|v| v.as_map()).unwrap();
    // Its own keys win, wherever they are; then the first merged mapping.
    assert_eq!(web.get("image").and_then(|v| v.as_str()), Some("app:1.1"));
    assert_eq!(web.get("restart").and_then(|v| v.as_str()), Some("always"));
    assert_eq!(web.get("memory").and_then(|v| v.as_str()), Some("512M"));
    assert!(web.get("<<").is_none());
    // Merged entries come where the merge key is.
    assert_eq!(
        keys(web),
        ["restart", "logging", "memory", "image", "ports"]
    );
    assert_eq!(web.len(), 5);
    assert_eq!(web.mapping().len(), 3, "as written");
    // Paths and typed reads see them too.
    assert_eq!(
        d.get_as::<&str>("services.web.logging.driver").unwrap(),
        "json-file"
    );
    let worker: BTreeMap<String, Value<'_>> = d.get_as("services.worker").unwrap();
    assert_eq!(
        worker.keys().collect::<Vec<_>>(),
        ["image", "logging", "restart"]
    );
    assert_eq!(
        d.select("services.*.restart")
            .map(|(p, v)| format!("{p} = {v}"))
            .collect::<Vec<_>>(),
        [
            "services.web.restart = always",
            "services.worker.restart = always"
        ]
    );
}

#[test]
fn merges_nest_and_odd_merge_values_are_ordinary_keys() {
    let d = Document::parse(
        "\
base: &base {a: 1}
mid: &mid {<<: *base, b: 2}
top: {<<: *mid, c: 3}
odd: {<<: 5, d: 4}
quoted: {'<<': *base}
tagged: {!!merge <<: *base}
",
    )
    .unwrap();
    let top = d.get("top").and_then(|v| v.as_map()).unwrap();
    assert_eq!(keys(top), ["a", "b", "c"]);
    assert_eq!(d.get_as::<i64>("top.a").unwrap(), 1);
    let odd = d.get("odd").and_then(|v| v.as_map()).unwrap();
    assert_eq!(keys(odd), ["<<", "d"]);
    assert_eq!(d.get_as::<i64>(["odd", "<<"]).unwrap(), 5);
    // A quoted `<<` is a string key, not a merge.
    let quoted = d.get("quoted").and_then(|v| v.as_map()).unwrap();
    assert_eq!(keys(quoted), ["<<"]);
    assert_eq!(d.get_as::<i64>("tagged.a").unwrap(), 1);
}

#[test]
fn a_mapping_that_merges_itself_ends() {
    let d = Document::parse("a: &a {x: 1, <<: *a}\n").unwrap();
    assert_eq!(d.get_as::<i64>("a.x").unwrap(), 1);
    assert!(d.get("a.y").is_none());
    assert_eq!(keys(d.get("a").and_then(|v| v.as_map()).unwrap()), ["x"]);
}

#[test]
fn merges_that_repeat_a_mapping_do_the_work_once() {
    // Each level merges the one before twice: 2^30 merges if each counted.
    let mut text = String::from("m0: &m0 {x: 1}\n");
    for i in 1..=30 {
        text.push_str(&format!(
            "m{i}: &m{i} {{<<: [*m{p}, *m{p}], k{i}: {i}}}\n",
            p = i - 1
        ));
    }
    let d = Document::parse(&text).unwrap();
    let top = d.get("m30").and_then(|v| v.as_map()).unwrap();
    assert_eq!(top.len(), 31);
    assert_eq!(top.get("x").and_then(|v| v.as_i64()), Some(1));
    assert!(top.get("missing").is_none());
}

#[test]
fn copying_through_aliases_is_bounded() {
    // Each level names the one before ten times: 10^7 strings at `g`.
    let mut text = String::from("a: &a [x, x, x, x, x, x, x, x, x, x]\n");
    for (prev, name) in ["a", "b", "c", "d", "e", "f"]
        .iter()
        .zip(["b", "c", "d", "e", "f", "g"])
    {
        let items = vec![format!("*{prev}"); 10].join(", ");
        text.push_str(&format!("{name}: &{name} [{items}]\n"));
    }
    let d = Document::parse(&text).unwrap();
    // Reading lazily is fine...
    assert_eq!(
        d.get("g[9][9][9][9][9][9][9]").and_then(|v| v.as_str()),
        Some("x")
    );
    assert_eq!(d.get_as::<Seq<'_>>("g").unwrap().len(), 10);
    // ...copying everything is refused.
    let err = d
        .get_as::<Vec<Vec<Vec<Vec<Vec<Vec<Vec<String>>>>>>>>("g")
        .unwrap_err();
    assert_eq!(err.kind(), ErrorKind::Alias);
    assert_eq!(err.path().map(ToString::to_string).as_deref(), Some("g"));
    // A small copy is fine.
    let c: Vec<Vec<Vec<String>>> = d.get_as("c").unwrap();
    assert_eq!(c.len() * c[0].len() * c[0][0].len(), 1000);
    // An alias that names a node containing it never ends.
    let d = Document::parse("a: &a [x, *a]\n").unwrap();
    assert_eq!(d.get("a[1][1][1][0]").and_then(|v| v.as_str()), Some("x"));
    assert_eq!(d.get_as::<Seq<'_>>("a").unwrap().len(), 2);
    assert_eq!(
        d.get_as::<Vec<Value<'_>>>("a").unwrap_err().kind(),
        ErrorKind::Alias
    );
}

#[test]
fn edits_never_go_through_aliases_or_merges() {
    let mut d = doc();
    // Through an alias: an error (it would change every place using it).
    let err = d
        .set("services.worker.logging.driver", "syslog")
        .unwrap_err();
    assert_eq!(err.kind(), ErrorKind::Type);
    assert_eq!(
        err.to_string(),
        "`services.worker.logging`: expected a mapping (for the key `driver`), found an alias at line 16, column 14"
    );
    assert!(d.get_mut("services.worker.logging.driver").is_none());
    // A merged key: `set` adds the mapping's own entry, which wins.
    d.set("services.worker.restart", "never").unwrap();
    assert_eq!(
        d.get_as::<&str>("services.worker.restart").unwrap(),
        "never"
    );
    assert_eq!(d.get_as::<&str>("x-defaults.restart").unwrap(), "always");
    // `remove` takes out only what the mapping has itself; `insert` sees
    // merged entries as there.
    assert!(!d.remove("services.web.memory").unwrap());
    assert!(!d.insert("services.web.memory", "1G").unwrap());
    assert_eq!(d.get_as::<&str>("services.web.memory").unwrap(), "512M");
    assert!(
        d.to_string()
            .contains("  worker:\n    <<: *defaults\n    logging: *logging\n    restart: never\n")
    );
}

#[test]
fn edited_documents_resolve_their_new_aliases() {
    let mut d = Document::parse("a: &x 1\nb: 2\n").unwrap();
    assert_eq!(d.get_as::<i64>("b").unwrap(), 2);
    d.set("b", Node::Alias("x".into())).unwrap();
    assert_eq!(d.get_as::<i64>("b").unwrap(), 1);
    d.set("a", Elem::from(3).with_anchor("x")).unwrap();
    assert_eq!(d.get_as::<i64>("b").unwrap(), 3);
    assert_eq!(d.to_string(), "a: &x 3\nb: *x\n");
}

#[test]
fn values_maps_and_seqs_read_like_the_tree() {
    let d = doc();
    let web = d.get("services.web").unwrap();
    assert_eq!(web.get("ports[0]").and_then(|v| v.as_i64()), Some(80));
    assert_eq!(
        web.get("logging.driver").and_then(|v| v.as_str()),
        Some("json-file")
    );
    let ports = web.get("ports").and_then(|v| v.as_seq()).unwrap();
    assert_eq!(
        (ports.len(), ports.get(0).and_then(|v| v.as_u64())),
        (1, Some(80))
    );
    assert_eq!(ports.iter().filter_map(|v| v.as_f64()).sum::<f64>(), 80.0);
    assert_eq!(ports.items().len(), 1);
    assert_eq!(
        web.to_string(),
        "{<<: [*defaults, *limits], image: app:1.1, ports: [80]}"
    );
    assert!(web.span().is_some());
    let root = d.root();
    assert_eq!(root.as_map().map(|m| m.len()), Some(3));
    let map: Map<'_> = d.get_as("services").unwrap();
    assert!(map.contains_key("web") && !map.contains_key("db"));
    let err = d.get_as::<Seq<'_>>("services").unwrap_err();
    assert_eq!(
        err.to_string(),
        "`services`: expected a sequence, found a mapping at line 10, column 3"
    );
}
