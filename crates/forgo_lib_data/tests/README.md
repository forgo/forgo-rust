# forgo_lib_data tests

What each test file covers. None needs any data.

| File | Covers | Needs |
|---|---|---|
| `path.rs` | every form of the syntax, errors and their columns, every `IntoPath`, building and taking paths apart, and 20,000 random paths printed and read back | nothing |
| `error.rs` | line and column at every offset of random text against a character-by-character count, what errors print, shifted positions, nested paths, conversions, serde's messages (with `serde`) | nothing |
| `fs.rs` | replacing and creating files, directories made, nothing left behind on failure; on Unix, permissions and links kept | a temporary directory |

The formats' own suites check that adopting it changed nothing.
