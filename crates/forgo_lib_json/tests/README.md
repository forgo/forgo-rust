# Tests

```bash
scripts/fetch-json-test-suite.sh    # once
cargo test -p forgo_lib_json
```

| Target | Inputs | Checks |
|---|---|---|
| `json_test_suite` | JSONTestSuite at a pinned commit (fetched): its 318 parsing cases | `y_` accepted, with the same values as forgo_lib_yaml reads and a compact output that reads back equal; `n_` rejected; `i_` as COMPLIANCE.md lists |
| `json_robustness` | 440,000 truncations and one-character edits of every suite case and a few documents of our own, parsed as JSON and as JSONC | no panic or hang; errors point into the text; everything that parses round-trips; deep nesting is an error |
| `jsonc` | | comments everywhere whitespace goes, trailing commas, what stays an error, a `tsconfig.json` edited |
| `editing` | package.json, tsconfig.json, documents in each style (2 and 4 spaces, tabs, CRLF, compact, inline) | the exact text after each edit; failed edits change nothing; files |
| `lines` | JSON Lines texts, and one made of every `y_` case, truncated and edited 20,916 ways | one value per line; line breaks, blank lines, byte order mark; errors name the line; many threads, one thread and the line reader agree exactly; reading after bad lines and I/O errors; files |
| `many` | concatenated values, pretty and compact, 20,000 small ones | `Document::parse_many`: values one after another and what may separate them; nothing is no values; errors (the parse's and later reads') placed in the whole text; JSONC comments between values; each document's text, together the whole text, parsing alone to the same values |
| `serde` (feature `serde`) | derived types; every JSONTestSuite case and 26,158 mutations | round trips through text, documents and items; enums in every form; borrowing; errors with paths and positions; `from_str` (building and skipping) accepts and rejects exactly what the parser does, with its errors; depth on an ordinary thread stack |
| `edit_robustness` | every path of every `y_` case, written three ways (as is, pretty, JSONC) | 12,400 edits: each made and checked, or refused cleanly; chains of edits match the same edits to an `Item` |
| `api` | | error kinds, messages and positions; strings, numbers, repeated keys, large objects (hash index), equality, output, depth, encodings, threads |
| `paths` | a package.json | the path syntax, `get`, `get_as` into Rust types, `select`, the views, errors with paths and positions, files |
| unit (`src/`) | | the string scanner, the SWAR helpers (and that every library's copy is identical), number reads (1.2 million floats checked against std's parser, bit for bit; integers at every edge), output escaping and layouts, floats as JSON numbers, item equality, record sizes |
| examples | | `read_package`, `explain_errors`, `edit_configs`, `filter_logs` and `serde_config` (feature `serde`) check their own output |
| doctests | README and API docs | the examples |

**`json_test_suite`** needs `tests/json-test-suite-data/`, made by
`scripts/fetch-json-test-suite.sh` (not committed). Without it the tests
are skipped, and **`json_robustness`** and **`edit_robustness`** use
only our own documents,
unless `JSON_TEST_SUITE_REQUIRED=1` (as in CI), when they fail. The
script downloads the suite's archive at the pinned commit, checks the
number of cases of each kind, and keeps only `test_parsing/` and the
license. The suite is MIT-licensed.

`json_test_suite` reads the documents a second time with forgo_lib_yaml
(JSON is YAML 1.2), a dev-dependency.
