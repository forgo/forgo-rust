# Tests

```bash
cargo test -p forgo_lib_deflate
```

| Target | Inputs | Checks |
|---|---|---|
| `zlib` | 88 streams zlib 1.2.12 wrote (`zlib-data/`), 7 inputs × levels, strategies, memory levels and window sizes | each decodes to its input; our sizes against zlib's at levels 1, 6 and 9; zlib (Python's) decodes all 330 streams we write |
| `errors` | streams built bit by bit, every zlib stream damaged | each error kind where it should be; no panic on 200,000 random inputs, every prefix, and flipped bits |
| `roundtrip` | the same inputs and the format's edges | every level and format round trips; checksums against bitwise definitions |
| unit (`src/huffman.rs`, `src/tables.rs`) | | length-limited codes are complete; decoding tables find every code; the length and distance tables |
| doctests | README and API docs | 10 examples |

**`zlib-data/`** is committed (about 420 KB). `scripts/gen-zlib-vectors.py`
remakes it: it builds each input from a recipe that `common/mod.rs` repeats
exactly, so only zlib's output is stored, and `inputs_match_the_script`
checks that the two recipes agree.

**`zlib_reads_our_streams`** needs Python 3 with its `zlib` module. Without
it the test is skipped, unless `ZLIB_ORACLE_REQUIRED=1` (as in CI), when it
fails.
