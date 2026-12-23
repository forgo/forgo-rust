# JSON Lines

[`Lines`] reads JSON Lines (JSONL, NDJSON): one JSON value per line, as
logs and data sets are written. The values are read in place, and every
error names its line.

```rust
use forgo_lib_json::{Lines, ParseOptions};

let log = r#"{"level": "info", "msg": "started"}
{"level": "error", "msg": "disk full", "code": 28}
{"level": "info", "msg": "stopped"}
"#;
let lines = Lines::parse_with(log, &ParseOptions::default().with_threads(0))?;
let errors: Vec<&str> = lines
    .iter()
    .filter(|l| l.get("level").and_then(|v| v.as_str()) == Some("error"))
    .filter_map(|l| l.get("msg").and_then(|v| v.as_str()))
    .collect();
assert_eq!(errors, ["disk full"]);
assert_eq!(lines.text(1), Some(r#"{"level": "error", "msg": "disk full", "code": 28}"#));

// Line by line, from any `BufRead`: a file of any size, a socket, stdin.
let mut codes = 0;
for line in Lines::reader(log.as_bytes()) {
    codes += line?.get_as::<Option<u32>>("code")?.unwrap_or(0);
}
assert_eq!(codes, 28);
# Ok::<(), forgo_lib_json::Error>(())
```

- **Every core.** With `ParseOptions::with_threads`, a large text is
  cut at line breaks and its pieces parsed at once. The values and errors
  are exactly those of one thread.
- **Streaming.** `Lines::reader` parses one line at a time into a
  [`Document`] whose errors give the line and column in the whole
  stream. A bad line is an error, and reading goes on.
- **Lines** may end with `\r\n`; blank lines are skipped; the last line
  break is optional; a byte order mark may start the text. A value must
  be on one line.
- **Writing**: compact JSON (`to_string()` of a value or [`Item`]) is
  always one line; add a line break. `Lines::text` gives a line as
  written, to copy it through unchanged.

## Values over several lines

Values written one after another over any number of lines (concatenated
JSON, as `jq` writes it) are read with `Document::parse_many`: a
document for each, with errors placed in the whole text.

```rust
use forgo_lib_json::Document;

let docs = Document::parse_many("{\n  \"name\": \"a\"\n}\n{\n  \"name\": \"b\"\n}\n")?;
let names = docs.iter().map(|d| d.get_as("name")).collect::<Result<Vec<&str>, _>>()?;
assert_eq!(names, ["a", "b"]);
# Ok::<(), forgo_lib_json::Error>(())
```

[`Item`]: https://docs.rs/forgo_lib_json/latest/forgo_lib_json/enum.Item.html
[`Lines`]: https://docs.rs/forgo_lib_json/latest/forgo_lib_json/struct.Lines.html
[`Document`]: https://docs.rs/forgo_lib_json/latest/forgo_lib_json/struct.Document.html
