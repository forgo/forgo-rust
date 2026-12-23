# serde

With the `serde` feature, [`from_str`] deserializes straight from the
text, with no tree in between, and lends strings without escapes to the
result. [`to_string`] and [`to_string_pretty`] write JSON, and
[`to_item`] builds an [`Item`] to put into a document.

```rust
# #[cfg(feature = "serde")] {
use serde::{Deserialize, Serialize};

#[derive(Debug, Deserialize, Serialize)]
struct Package<'a> {
    name: &'a str,
    version: String,
    #[serde(default)]
    keywords: Vec<String>,
    license: Option<String>,
}

let p: Package = forgo_lib_json::from_str(r#"{"name": "demo", "version": "0.1.0", "license": null}"#)?;
assert_eq!((p.name, p.version.as_str(), p.license.as_deref()), ("demo", "0.1.0", None));
assert_eq!(
    forgo_lib_json::to_string(&p)?,
    r#"{"name":"demo","version":"0.1.0","keywords":[],"license":null}"#
);

// A value that doesn't fit says its path and where it is.
let err = forgo_lib_json::from_str::<Package>(r#"{"name": "demo", "version": 1}"#).unwrap_err();
assert_eq!(err.to_string(), "`version`: invalid type: integer `1`, expected a string at line 1, column 29");
# }
# Ok::<(), forgo_lib_json::Error>(())
```

- **Errors.** For text that isn't JSON, `from_str` gives the same error
  as `Document::parse`, hints and all. For a value that doesn't fit, it
  gives the value's path and position, found after the fact, so reading
  pays nothing for it.
- **Documents.** `from_document` and `from_value` read what is already
  parsed (a value of a `Lines`, for example), and can lend any string.
  `from_str_with` reads JSONC.
- **Exact numbers.** `Item` and `NumberBuf` keep numbers as written
  (`1.50`, integers past 64 bits) when read through this crate.
- **The crate's types.** `Document`, `Value`, `Item` and `NumberBuf`
  implement `Serialize`; `Item` and `NumberBuf` implement `Deserialize`.

[`Item`]: https://docs.rs/forgo_lib_json/latest/forgo_lib_json/enum.Item.html
[`from_str`]: https://docs.rs/forgo_lib_json/latest/forgo_lib_json/fn.from_str.html
[`to_string`]: https://docs.rs/forgo_lib_json/latest/forgo_lib_json/fn.to_string.html
[`to_string_pretty`]: https://docs.rs/forgo_lib_json/latest/forgo_lib_json/fn.to_string_pretty.html
[`to_item`]: https://docs.rs/forgo_lib_json/latest/forgo_lib_json/fn.to_item.html
