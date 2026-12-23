# Front matter

With `ParseOptions::front_matter`, YAML between `---` lines (or `---`
and `...`) or TOML between `+++` lines at the very start is front
matter: the document's first block, left out of the HTML. With the
`yaml` or `toml` feature, it parses into a forgo_lib_yaml or
forgo_lib_toml document, whose edits keep its comments and layout:

```rust
# #[cfg(feature = "yaml")]
# fn main() -> Result<(), forgo_lib_yaml::Error> {
use forgo_lib_markdown::{Document, ParseOptions};

let text = "---\ntitle: Notes  # shown in the page title\ndraft: true\n---\n# Notes\n";
let doc = Document::parse_with(text, &ParseOptions::gfm().with_front_matter(true));
let front = doc.front_matter().unwrap();
assert_eq!(doc.to_html(), "<h1>Notes</h1>\n");

let mut yaml = front.yaml()?;
assert_eq!(yaml.get_as::<String>("title")?, "Notes");

// Publish: change one value, and write it back where it was.
yaml.set("draft", false)?;
let mut published = text.to_string();
published.replace_range(front.text_span(), &yaml.to_string());
assert_eq!(published, "---\ntitle: Notes  # shown in the page title\ndraft: false\n---\n# Notes\n");
# Ok(())
# }
# #[cfg(not(feature = "yaml"))]
# fn main() {}
```

Errors from `yaml()` and `toml()` give their line and column in the
Markdown file. Without a closing fence there is no front matter, and
the text is Markdown (`---` a thematic break).
