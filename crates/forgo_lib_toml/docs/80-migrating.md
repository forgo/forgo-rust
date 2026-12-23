# Coming from other crates

What you call today, and what to call here.

| With `toml` / `toml_edit` | With forgo_lib_toml |
|---|---|
| `toml::from_str::<T>(s)` | `forgo_lib_toml::from_str::<T>(s)` (`serde` feature) |
| `toml::to_string(&value)` | `forgo_lib_toml::to_string(&value)` |
| `s.parse::<toml::Table>()?` | `Document::parse(s)?` |
| `table["package"]["version"].as_str()` | `doc.get("package.version").and_then(\|v\| v.as_str())` |
| `s.parse::<toml_edit::DocumentMut>()?` | `Document::parse(s)?` (one type reads and edits) |
| `doc["package"]["version"] = value("1.0")` | `doc.set("package.version", "1.0")?` |
| `doc["dependencies"].as_table_like_mut().unwrap().remove("x")` | `doc.remove("dependencies.x")?` |
| `doc.to_string()` | `doc.to_string()` (keeps every comment and blank line) |
