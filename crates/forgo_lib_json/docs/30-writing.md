# Writing

A document writes its own text (`to_string()`), with any edits. A value
writes compact JSON (`to_string()`) or pretty JSON (`{:#}`): numbers as
written, strings escaped as JSON requires. [`Item`] builds JSON in code,
and writes the same way.

```rust
use forgo_lib_json::{Document, Item};

let doc = Document::parse("{\n  \"a\": [1, 2.50],\n  \"b\": \"tab\\there\"\n}")?;
assert_eq!(doc.to_string(), "{\n  \"a\": [1, 2.50],\n  \"b\": \"tab\\there\"\n}");
assert_eq!(doc.root().to_string(), r#"{"a":[1,2.50],"b":"tab\there"}"#);
assert_eq!(format!("{:#}", doc.get("a").unwrap()), "[\n  1,\n  2.50\n]");

let item = Item::object([
    ("name", Item::from("demo")),
    ("keywords", Item::array(["json", "jsonc"])),
    ("license", Item::from(None::<&str>)),
]);
assert_eq!(item.to_string(), r#"{"name":"demo","keywords":["json","jsonc"],"license":null}"#);
assert_eq!(doc.get("a").unwrap().to_item(), Item::array([1.0, 2.5]));
# Ok::<(), forgo_lib_json::Error>(())
```

[`Item`]: https://docs.rs/forgo_lib_json/latest/forgo_lib_json/enum.Item.html
