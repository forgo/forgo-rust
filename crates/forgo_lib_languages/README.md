# forgo_lib_languages

The languages code is written in, as VS Code knows them: 72 languages
with their names, file extensions and first lines, the 83 TextMate
grammars that colour them, and the configurations that say how to edit
them (comments, brackets, pairs, indentation, folding). VS Code 1.150.0's
own data, in safe Rust, with no dependencies outside this repository.

- **Found as VS Code finds them.** A file's language comes from its whole
  name, then a name pattern, then its longest extension (`.d.ts` over
  `.ts`). A first line works too (`#!/bin/bash`, `<?xml`). So do an id,
  an alias, or the names Markdown code blocks use (```` ```sh ````).
- **Edited as VS Code edits them.** Each language's
  `language-configuration.json` is read, the first time it's wanted, into
  a `Configuration`, in the shapes VS Code reads.
- **Only what you use.** Each language is a feature (`lang-rust`), and
  brings the grammars it includes or has injected into it. `languages`,
  the default, turns them all on. Grammars are embedded as their JSON
  (4.9 MB for all), for an engine to run.

## Use

```rust
# #[cfg(feature = "languages")] {
use forgo_lib_languages as languages;

let ts = languages::for_path("src/types.d.ts").unwrap();
assert_eq!(ts.id(), "typescript");
assert_eq!(ts.scope(), "source.ts");

let sh = languages::for_first_line("#!/usr/bin/env bash").unwrap();
assert_eq!(sh.id(), "shellscript");
assert_eq!(languages::find("sh").map(|l| l.id()), Some("shellscript"));

// How to edit it.
let c = languages::find("rust").unwrap().configuration().unwrap();
assert_eq!(c.line_comment(), Some("//"));
assert!(c.brackets().contains(&("{".to_string(), "}".to_string())));

// Its grammar, for a TextMate engine.
let grammar = languages::grammar("source.rust").unwrap();
assert!(grammar.json.contains("\"scopeName\":\"source.rust\""));
# }
```

[forgo_lib_syntax_highlight](../forgo_lib_syntax_highlight) runs these
grammars as VS Code runs them.

## Data

`scripts/fetch-vscode.sh` fetches VS Code's extensions at a pinned commit,
each file checked against its SHA-256, and `scripts/grammars.py` writes
`grammars/`, `src/builtin.rs` and the features from them. Each grammar's
upstream project and licence are listed in
[grammars/NOTICES.md](grammars/NOTICES.md). All are permissive: MIT, BSD,
Apache-2.0, and TextMate's bundle licence. See
[COMPLIANCE.md](COMPLIANCE.md).

## Install

Not yet on crates.io: use it from this repository.

```toml
[dependencies]
forgo_lib_languages = { git = "https://github.com/forgo/forgo-rust" }
```

## Licence

MIT. The grammars and configurations: see [THIRD-PARTY.md](THIRD-PARTY.md).
