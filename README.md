# forgo-rust

Small, exact, fast Rust libraries to build software on: the formats
software runs on, and text, languages, highlighting and editing. No
required third-party dependencies, no `unsafe`, each held to its
specification's official tests and measured against the best
alternatives. [ARCHITECTURE.md](ARCHITECTURE.md) maps how they fit.

## The libraries

| Crate | What it does | Checked against | Measured |
|---|---|---|---|
| [forgo_lib_yaml](crates/forgo_lib_yaml) | YAML 1.2.2: parse, emit, and edit keeping a file's layout | all 402 cases of the official yaml-test-suite | the fastest Rust YAML loader measured, with the fewest allocations |
| [forgo_lib_toml](crates/forgo_lib_toml) | TOML 1.1 and 1.0: parse, encode, and edit keeping a file's layout | every case of toml-test for both versions | reads zed's Cargo.lock at about 700 MB/s: nearly 4× `toml`, 8× `toml_edit` |
| [forgo_lib_json](crates/forgo_lib_json) | JSON, JSONC and JSON Lines: read, edit keeping layout and comments, parallel JSON Lines, serde | JSONTestSuite: every must-accept and must-reject case | [its benchmarks](crates/forgo_lib_json_bench) |
| [forgo_lib_markdown](crates/forgo_lib_markdown) | CommonMark and GFM: a tree that knows where everything is written, and HTML | all 652 CommonMark examples and all of GFM's, byte for byte | HTML 9–34% faster than pulldown-cmark on real documents |
| [forgo_lib_semver](crates/forgo_lib_semver) | Semantic Versioning 2.0.0: any size, bumping, Cargo and npm requirements | the BNF on 80,000 inputs; node-semver's tests; Cargo's | the fastest version parsing measured |
| [forgo_lib_deflate](crates/forgo_lib_deflate) | DEFLATE, zlib and gzip: compression at zlib's levels, decompression that never panics, output limits, CRC-32 and Adler-32 | 88 streams zlib wrote decode; zlib decodes all 330 of ours | zlib's sizes or smaller at every level |
| [forgo_lib_image](crates/forgo_lib_image) | Images in memory: gray, gray and alpha, RGB and RGBA at 8 or 16 bits, with exact conversions | PNG's scaling rules and BT.601, on every value | |
| [forgo_lib_png](crates/forgo_lib_png) | PNG: decodes every kind of image, encodes with adaptive filters, keeps a file's chunks where they were, limits for untrusted files | 1,800 files built byte by byte from the specification (every color type, depth, interlacing and filter) and every malformation it names; the same pixels as the `png` crate; all 176 PngSuite images (weekly audit) | encoding faster and smaller than `png`'s default; decoding 1.3–1.5× slower ([bench](crates/forgo_lib_png_bench)) |
| [forgo_lib_crypto](crates/forgo_lib_crypto) | Encryption from audited crates: XChaCha20-Poly1305, keys that clear themselves, subkeys, keyed random streams, the system's random numbers | identical to ChaCha20, Poly1305 and XChaCha20-Poly1305 written out from RFC 8439 and the XChaCha draft, at every length to 300 bytes; Wycheproof's 315 vectors (weekly audit) | RustCrypto's speed |
| [forgo_lib_stego](crates/forgo_lib_stego) | Steganography in image samples, made hard to detect: ±1 matrix embedding scattered by a key, with the classic detectors and cover checks | at 0.15 bits per pixel, RS, sample pair and chi-square analysis find nothing, while LSB replacement is found in every photo: 16 simulated camera photos, and the 24 Kodak photos (weekly audit) | |
| [forgo_lib_rand](crates/forgo_lib_rand) | Reproducible random numbers: xoshiro256\*\* and the classic small generators, unbiased ranges, floats, shuffles, and keyed permutations of huge ranges in O(1) memory | the reference generators' outputs; the same numbers as rand_xoshiro; Lemire's rejection forced by scripted draws; permutations checked at every size to 300 | as fast as rand_xoshiro ([bench](crates/forgo_lib_rand_bench)) |
| [forgo_lib_bits](crates/forgo_lib_bits) | Bits and bytes, fast: byte search eight bytes at a time, const-built sets of bytes, LEB128 numbers. The kernels forgo's parsers share | each test against its byte loop, on every byte value at every place and 200,000 random words where borrows happen | |
| [forgo_lib_state](crates/forgo_lib_state) | State machines in plain Rust: your own enums, one trait, pure steps that return their effects, statechart hierarchy, exploration drawn as Mermaid or Graphviz, trace replay and random walks | UML statechart order, against a reference on 3,000 random charts; the same machines in statig and rust-fsm agree | a flat step costs what a hand-written `match` does; hierarchical, within 4% of it and faster than statig ([bench](crates/forgo_lib_state_bench)) |
| [forgo_lib_cli](crates/forgo_lib_cli) | Command-line programs from one spec: the parser (with suggestions for typos), help, man pages, completions for bash, zsh, fish and PowerShell, and forgo's plugin protocol; config, directories, secrets on stdin, progress, prompts as state machines | POSIX and GNU argument syntax; XDG directories and NO_COLOR; every man page passes `mandoc -T lint`; the bash completion script run against a stand-in program | |
| [forgo_lib_data](crates/forgo_lib_data) | What the data formats share: paths to values (`bin[0].name`), errors that say where (line, column, path, file), files written atomically | 20,000 random paths print and read back as themselves; line and column at every offset against a character-by-character count | json, toml and yaml as fast as with their own copies |
| [forgo_lib_num](crates/forgo_lib_num) | Numbers to and from text, fast and exact: floats read correctly rounded and written as the shortest text that reads back (as `{:?}` writes it), integers eight digits at a time | bit for bit std's parser on 1.2 million numbers and every edge form, the same rejections on 400,000 random strings; byte for byte `{:?}` and `to_string`; ryu's and zmij's digits, lexical-core's values | parses floats faster than lexical-core and std; writes them twice as fast as std ([bench](crates/forgo_lib_num_bench)) |
| [forgo_lib_hash](crates/forgo_lib_hash) | Hashing: a keyed hash for keys from input (so a hostile file can't make its keys collide), Fx, multiply, identity and FNV-1a hashers for a program's own keys, and the formats' open-addressing key index | FNV-1a's published vectors; the same hashes as rustc-hash and fnv; chi-square spread like a random hash's; no key zeroes the hash under every seed; the index against `HashMap` with colliding hashes | the seeded hash 2.6× SipHash's speed; toml parsing 4–9% faster ([bench](crates/forgo_lib_hash_bench)) |
| [forgo_lib_regex](crates/forgo_lib_regex) | Regular expressions with Oniguruma's syntax and meaning: lookaround, back references, Unicode; lazy DFAs and pattern sets | the real Oniguruma on every pattern of VS Code's grammars (161,672 searches, identical); Oniguruma's own tests | what lets the highlighter tokenize ahead of tree-sitter |
| [forgo_lib_text](crates/forgo_lib_text) | Text being edited: lines kept with their breaks, edits that say which lines they replaced, columns in bytes or UTF-16 | 6,000 random edits against plain string replacement | |
| [forgo_lib_languages](crates/forgo_lib_languages) | VS Code's languages: 72 found by name, file or first line, their TextMate grammars and their editing rules, one feature each | the language VS Code colours each of its 109 colorize fixtures as | a first lookup in 7 µs |
| [forgo_lib_syntax_highlight](crates/forgo_lib_syntax_highlight) | Code coloured exactly as VS Code colours it: 72 languages, HTML or ANSI, line by line | VS Code's colorize tests: every token and scope, and 196,910 colours | a first screen in 0.18–1.1 ms; tree-sitter takes 6–18 ms ([benchmarks](crates/forgo_lib_syntax_highlight_bench/RESULTS.md)) |
| [forgo_lib_code](crates/forgo_lib_code) | A headless code editor core: a document kept highlighted as it's edited, many cursors, undo and VS Code's commands, brackets, folding, outlines | 391 of VS Code's own editor tests; documents edited at random | a keystroke repainted in a median of 15–31 µs; tree-sitter takes 0.2–6.5 ms ([benchmarks](crates/forgo_lib_syntax_highlight_bench/RESULTS.md)) |
| [forgo_lib_syntax_highlight_wasm](crates/forgo_lib_syntax_highlight_wasm) | The highlighter in the browser: HTML, or ranges for the CSS Custom Highlight API, grammars loaded on demand | the same, in headless Chrome | 1.15 MB, 372 KB gzipped |
| [forgo_lib_code_wasm](crates/forgo_lib_code_wasm) | The editor's engine in the browser: VS Code's commands by their IDs, at every cursor, and an editor surface with its keys and mouse | the same, in headless Chrome | 1.66 MB, 544 KB gzipped, highlighting included |

Each library has a README with examples that run as tests, a
COMPLIANCE.md (what is checked, against what, and the results), and a
benchmark crate (`crates/<library>_bench`) whose RESULTS.md compares it with
the alternatives, including where they win. Every public item is
documented, and the minimum supported Rust version (1.88) is checked in CI.

## Tools

- **[forgo](crates/forgo)**, the CLI: `forgo highlight` (code to HTML or a
  terminal) and `forgo markdown render`, and any `forgo-<name>` program
  as a plugin, run as `forgo <name>` (`forgo plugin install`, `upgrade`,
  `remove`, `list`, `info`, `doctor`).
- **[forgo-pngcrypt](crates/forgo_pngcrypt)**: files hidden in PNG photos,
  encrypted (XChaCha20-Poly1305) and hard to detect (±1 Hamming embedding
  scattered by the key; at the default rate the classic detectors find
  nothing). A forgo plugin, or a program of its own.
- **[forgo_dev](crates/forgo_dev)**, `cargo x`, the workspace's own tool. It
  is built on these libraries, and keeps every list of crates in step: the
  workspace, CI, releases and `Cargo.lock`. Each edit keeps comments and
  layout.

```bash
cargo x new lib forgo_lib_widgets           # a crate, listed everywhere crates are listed
cargo x version bump forgo_lib_toml minor   # requirements and Cargo.lock too
cargo x toml get Cargo.toml workspace.members
cargo x semver max '^1.2' 1.2.0 1.9.3 2.0.0
cargo x docs                                # every library's site, in target/docs
```

forgo and its plugins are built on [forgo_lib_cli](crates/forgo_lib_cli):
one spec for the parser, help, man pages, completions and the plugin
manifest.

## No required third-party dependencies

The libraries use only the standard library. Their `serde` feature is
optional, and adds serde_core (serde's traits) alone. CI fails on any
crate in `Cargo.lock` that isn't listed in
`.github/allowed-dependencies.txt` (`cargo x deps check`), so adding a
crate is a deliberate edit to it. There are three such exceptions:

- serde's crates, for that feature and its tests.
- wasm-bindgen, for `cargo x new wasm` crates.
- Cryptography, for [forgo_lib_crypto](crates/forgo_lib_crypto) alone:
  RustCrypto's chacha20poly1305, getrandom and zeroize. Writing one's own
  ciphers is the wrong kind of independence, so this repository writes
  none. The list marks these crates `only: forgo_lib_crypto`, and the check
  fails if any other workspace crate depends on one of them.

The benchmark crates are outside the workspace, with their own
lockfiles, so the crates they compare against never enter it (CI builds
them and runs their tests separately). A daily
security audit checks every lockfile, theirs included.

## Layout

```text
forgo-rust/
├── Cargo.toml                  # the workspace
├── Makefile.toml               # cargo-make tasks CI runs per crate
├── .cargo/config.toml          # the `cargo x` alias
├── .github/
│   ├── actions/setup-rust/     # toolchain, cache, cargo-make
│   ├── allowed-dependencies.txt
│   └── workflows/
│       ├── ci.yaml             # lint, MSRV, tests (Linux and Windows), bench crates, dependencies
│       ├── release.yaml        # check and publish a merged version (manual)
│       └── audit.yaml          # daily security audit of every lockfile
└── crates/
    ├── forgo_lib_yaml/                     # each library has a _bench crate beside it
    ├── forgo_lib_toml/
    ├── forgo_lib_json/
    ├── forgo_lib_data/                     # what the formats share
    ├── forgo_lib_num/                      # numbers to and from text
    ├── forgo_lib_hash/                     # hashers and the key index
    ├── forgo_lib_markdown/
    ├── forgo_lib_semver/
    ├── forgo_lib_regex/
    ├── forgo_lib_text/
    ├── forgo_lib_languages/
    ├── forgo_lib_syntax_highlight/
    ├── forgo_lib_code/
    ├── forgo_lib_syntax_highlight_wasm/    # and its JS
    ├── forgo_lib_code_wasm/                # and its JS, editor and demo
    ├── forgo_bench_harness/                # how the benchmark crates measure
    ├── forgo_dev/                          # cargo x
    ├── forgo_docs/                         # the documentation sites (cargo x docs)
    ├── forgo_lib_cli/
    ├── forgo_pngcrypt/                     # forgo-pngcrypt, the first plugin
    └── forgo/                              # the CLI
```

## Building and testing

Prerequisites: [rustup](https://rustup.rs/), and for the tasks CI runs,
[cargo-make](https://github.com/sagiegurari/cargo-make). Versions, TOML
edits and release checks need nothing else: `cargo x` does them. To audit a
lockfile locally as the daily Audit workflow does, use
[cargo-audit](https://github.com/RustSec/rustsec/tree/main/cargo-audit)
0.22 or later (older versions can't read the advisory database).

```bash
cargo build --workspace
cargo test --workspace
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo doc --workspace --no-deps
```

The compliance tests use the official suites, fetched once (they aren't
committed). Without them those tests are skipped:

```bash
crates/forgo_lib_yaml/scripts/fetch-yaml-test-suite.sh
crates/forgo_lib_toml/scripts/fetch-toml-test.sh
crates/forgo_lib_semver/scripts/fetch-node-semver.sh   # needs Node.js
crates/forgo_lib_json/scripts/fetch-json-test-suite.sh
crates/forgo_lib_markdown/scripts/fetch-commonmark-spec.sh
crates/forgo_lib_markdown/scripts/fetch-gfm-spec.sh
crates/forgo_lib_languages/scripts/fetch-vscode.sh
crates/forgo_lib_syntax_highlight/scripts/fetch-themes.sh
crates/forgo_lib_regex/scripts/fetch-oniguruma-tests.sh
crates/forgo_lib_regex/scripts/build-oniguruma.sh       # the oracle
```

CI runs each crate's checks with cargo-make: `cargo make test-project
<crate>`, `fmt-check-project`, `clippy-check-project`,
`doc-check-project`.

## Releasing

A crate's version changes by pull request (`cargo x version set`), and
the Release workflow checks and publishes a merged version; see
[forgo_dev's README](crates/forgo_dev/README.md#releasing). Before a
library's first release, go through [PUBLISHING.md](PUBLISHING.md).

## License

[MIT](LICENSE).
