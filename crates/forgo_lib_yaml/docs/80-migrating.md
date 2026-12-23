# Coming from other crates

What you call today, and what to call here.

| With `serde_yaml` / `yaml-rust2` | With forgo_lib_yaml |
|---|---|
| `serde_yaml::from_str::<T>(s)` | `forgo_lib_yaml::from_str::<T>(s)` (`serde` feature) |
| `serde_yaml::Deserializer::from_str(s)`, each document | `forgo_lib_yaml::from_str_all::<T>(s)` |
| `serde_yaml::to_string(&value)` | `forgo_lib_yaml::to_string(&value)` |
| `let v: serde_yaml::Value = serde_yaml::from_str(s)?` | `let doc = Document::parse(s)?` |
| `v["spec"]["replicas"].as_u64()` | `doc.get("spec.replicas").and_then(\|v\| v.as_u64())` |
| `v.apply_merge()?` | nothing: merge keys apply when you read |
| `YamlLoader::load_from_str(s)?` (yaml-rust2) | `Stream::parse(s)?` |
| `YamlEmitter::new(&mut out).dump(&doc)?` | `doc.to_string()` (keeps every comment and blank line) |
