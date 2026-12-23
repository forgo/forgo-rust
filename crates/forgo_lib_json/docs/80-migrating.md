# Coming from other crates

What you call today, and what to call here.

| With `serde_json` / `jsonc-parser` | With forgo_lib_json |
|---|---|
| `serde_json::from_str::<T>(s)` | `forgo_lib_json::from_str::<T>(s)` (`serde` feature) |
| `serde_json::to_string(&value)`, `to_string_pretty` | the same names |
| `serde_json::from_str::<Value>(s)?` | `Document::parse(s)?` |
| `v["scripts"]["test"].as_str()` | `doc.get("scripts.test").and_then(\|v\| v.as_str())` |
| `v.pointer("/items/0/name")` | `doc.get("items[0].name")` |
| `v["version"] = json!("1.0")` | `doc.set("version", "1.0")?` (the layout stays) |
| `json!({"name": "demo"})` | `Item::object([("name", Item::from("demo"))])` |
| `Deserializer::from_str(s).into_iter::<Value>()` | `Document::parse_many(s)?`, or [`Lines`] for one value a line |
| `jsonc_parser::parse_to_serde_value(...)` | `forgo_lib_json::from_str_with::<T>(s, &ParseOptions::jsonc())` |
| `jsonc_parser::cst::CstRootNode::parse(...)` | `Document::parse_jsonc(s)?` (one type reads and edits) |

Object members always keep the order they are written in, and numbers their
digits: `serde_json` needs its `preserve_order` and `arbitrary_precision`
features for that.

[`Lines`]: https://docs.rs/forgo_lib_json/latest/forgo_lib_json/struct.Lines.html
