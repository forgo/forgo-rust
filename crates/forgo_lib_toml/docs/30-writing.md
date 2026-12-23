# Writing

An [`Item`] is an owned value to build in code and encode:

```rust
use forgo_lib_toml::Item;

let manifest = Item::table([
    ("package", Item::table([
        ("name", Item::from("demo")),
        ("version", Item::from("0.1.0")),
    ])),
    ("features", Item::table([
        ("default", Item::array([Item::from("std")])),
    ])),
]);
assert_eq!(manifest.to_toml_string()?, "\
[package]
name = \"demo\"
version = \"0.1.0\"

[features]
default = [\"std\"]
");
# Ok::<(), forgo_lib_toml::Error>(())
```

The output uses TOML 1.0's syntax, so any TOML parser reads it.
`Document::to_item` and `Value::to_item` copy parsed values into items.
To build a file you'll go on editing, start from `Document::new()` and
`set` its values: new tables become `[sections]`.

[`Item`]: https://docs.rs/forgo_lib_toml/latest/forgo_lib_toml/enum.Item.html
