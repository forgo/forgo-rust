# Tests

```bash
scripts/fetch-json-test-suite.sh    # once
cargo test -p forgo_lib_json
```

| Target | Inputs | Checks |
|---|---|---|
| `json_test_suite` | JSONTestSuite at a pinned commit (fetched): its 318 parsing cases | `y_` accepted, with the same values as forgo_lib_yaml reads and a compact output that reads back equal; `n_` rejected; `i_` as COMPLIANCE.md lists |
| `json_robustness` | 200,000 truncations and one-character edits of every suite case and a few documents of our own | no panic or hang; errors point into the text; everything that parses round-trips; deep nesting is an error |
| `api` | | error kinds, messages and positions; strings, numbers, repeated keys, large objects (hash index), equality, output, depth, encodings, threads |
| `paths` | a package.json | the path syntax, `get`, `get_as` into Rust types, `select`, the views, errors with paths and positions, files |
| unit (`src/`) | | the string scanner, the SWAR helpers (and that every library's copy is identical), output escaping, record sizes |
| examples | | `read_package` and `explain_errors` check their own output |
| doctests | README and API docs | the examples |

**`json_test_suite`** needs `tests/json-test-suite-data/`, made by
`scripts/fetch-json-test-suite.sh` (not committed). Without it the tests
are skipped, and **`json_robustness`** uses only our own documents,
unless `JSON_TEST_SUITE_REQUIRED=1` (as in CI), when they fail. The
script downloads the suite's archive at the pinned commit, checks the
number of cases of each kind, and keeps only `test_parsing/` and the
license. The suite is MIT-licensed.

`json_test_suite` reads the documents a second time with forgo_lib_yaml
(JSON is YAML 1.2), a dev-dependency.
