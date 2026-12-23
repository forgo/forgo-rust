# Writing

Build YAML in code, or write back a document you read or edited.

```rust
use forgo_lib_yaml::{Document, Elem, Mapping};

let mut root = Mapping::new();
root.set("name", "demo");
root.set("ports", Elem::from_iter([80, 443]));
root.set("motd", Elem::from("Hello,\nworld!\n").with_trailing_comment("shown at login"));
assert_eq!(Document::new(root).to_string(), "\
name: demo
ports:
  - 80
  - 443
motd: | # shown at login
  Hello,
  world!
");
```

The emitter quotes a string only when it has to (`"true"`, `"1.10"`),
picks a block scalar for multi-line text, and writes floats so they read
back as the same float (`1.0`, `.inf`). `with_style`, `prefer_flow` and
`prefer_quoted` ask for a specific style; `with_anchor`, `with_tag` and
the comment builders add the rest.

| Part of the document | Written as |
|---|---|
| untouched document | its source text, byte for byte |
| unchanged entry | its source text, with comments and blank lines |
| changed scalar | new text in place; the rest of the line stays |
| new or rewritten entry | in the file's indentation style |
| emptied block list or mapping | `[]` or `{}` in its place |
| built in code, or `reformat()` | the emitter's layout |

The emitter indents by two spaces, writes `- key: value` items compactly
and keeps each node's comments, quoting, block style, anchors, tags and
spellings (`~`, `True`, `0x1F`). Every edit is checked: the output must
read back as the edited document, or the whole document is rendered
instead. A value replaced in place is checked on its own, so changing
values costs no second parse; other edits parse the edited document
again (only it, in a stream). `to_string_preserving` returns an error
instead of rendering, for tools that must never reformat a file.
