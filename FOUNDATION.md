# The foundation plan

The plan for forgo-rust's shared foundation, and for the port of
pngcrypt (a Deno proof of concept) into forgo-rust. It is kept here so
the work can stop and start again. [ARCHITECTURE.md](ARCHITECTURE.md)
maps the crates; this file says what's done, what's next and how each
step is made.

Status as of 2026-12-26. Main is at #161 (`forgo plugin install`).
Phases 1 to 7 of the port are merged, and steps 1 to 7 of the
foundation.

## Goals

1. **Shared crates** built from code the repository already has more than
   once. They must never cost performance, and an improvement to one
   reaches every library that uses it ("the ratchet").
2. **New general libraries** for fast work: trees and traversal, bit
   manipulation, numbers, collections, parallel maps.
3. **A state machine library** that's pleasant to use. Its first users are
   CLI flows and plugin installs.
4. **Bindings for other languages**, generated: Python, JavaScript and
   TypeScript, the JVM, .NET, Go, Swift, and C.
5. **The pngcrypt port:** hide files in PNG photos, encrypted and hard to
   detect, as `forgo-pngcrypt`, a forgo plugin.

## Standing decisions

**Code and dependencies:**
- std only, `forbid(unsafe_code)`, MSRV 1.88, Linux and Windows CI.
- Each library has a README, COMPLIANCE.md, CHANGELOG, tests/README and a
  bench crate.
- `cargo x deps check` and `.github/allowed-dependencies.txt` gate every
  dependency.
- The only hand-written `unsafe` will be in one audited FFI runtime crate.
  Generated `_ffi` crates may also use it. Libraries never do.

**How work is done:**
- Shared code moves into a crate only once it exists twice, or the next
  library needs it now. Every adoption carries A/B numbers showing no
  regression (method below). A slower result means a fast path, or no
  merge.
- CI gates only on data this repository builds itself. Third-party suites
  run in `.github/workflows/suites.yaml`, weekly and cached.

**The port:**
- pngcrypt writes only the new v2 format.
- Crypto comes only from providers bowline already vets (chacha20poly1305,
  getrandom, zeroize), pinned to its exact versions, behind
  `forgo_lib_crypto`.
- Stego must be hard to detect, not just encrypted.

**Plugins and publishing:**
- Plugins are standalone `forgo-<name>` programs.
- Nothing is published to crates.io yet. Plugin installs build from git.
  A registry source gets added to `install::Source` once the crates are
  published.
- Independence from VS Code is documented in ARCHITECTURE.md and on hold.

## Done

| Step | What | PR |
|---|---|---|
| Port 1 | `forgo_lib_deflate` and its bench (streaming deferred) | #144–#147 |
| Port 2 | `forgo_lib_image`, `forgo_lib_png` | #148 |
| Port 3 | `forgo_lib_crypto` | #149 |
| Port 4 | `forgo_lib_stego` | #150 |
| — | Self-sufficient tests for the port's crates; the weekly suites | #151 |
| Foundation 1 | `forgo_lib_rand`: the test PRNGs replaced | #152 |
| Foundation 2 | `forgo_lib_bits`: SWAR, ByteSet, varints; the `swar.rs` copies retired | #153 |
| Foundation 3 | `forgo_lib_state`: the state machine library | #154 |
| Port 5 | `forgo_lib_cli`: the CLI SDK and forgo's plugin protocol | #155 |
| Port 6 | `forgo_pngcrypt` (`forgo-pngcrypt`) | #156 |
| Foundation 5 | `forgo_lib_data`: paths, errors (the `or_at` panic fixed), atomic writes | #157 |
| Foundation 6 | `forgo_lib_num`: json's floats and integers for toml and yaml too | #158 |
| Foundation 6 | `forgo_lib_hash`: hashers, a keyed hash for untrusted keys (json's HashDoS fixed), the key index | #159 |
| Port 7 | forgo finds, runs, lists and checks plugins; forgo on `forgo_lib_cli` | #160 |
| Port 7 | `forgo plugin install`, `upgrade` and `remove`: a journaled state machine | #161 |

## Next, in order

Each step is one PR, measured where it touches a hot path.

1. **`forgo_lib_collections` and `forgo_lib_tree`.**
   - **Collections:**
     - `Stack<T, N>` (from toml) and the inline small string (from
       semver);
     - typed `u32` arenas and the packed `Text` span (json, toml,
       markdown);
     - the `room`/`grown` buffer growth (json, toml, markdown);
     - an interner (syntax_highlight's scopes);
     - bounded caches, clear-when-full and a small LRU (three copies).

     Bench against smallvec, arrayvec, typed-arena, lasso and lru.
   - **Tree:**
     - arena trees with traversal that never recurses;
     - tries, replacing syntax_highlight's four scope-stack tries;
     - a sum tree (a B-tree with running summaries), for text and code's
       line index;
     - an interval tree, a radix heap and a d-ary heap.

     Bench against ropey, slab, BTreeMap and interval-tree crates.
   - First adopter: syntax_highlight (its tries, caches and interner),
     with A/B numbers.
2. **`forgo_lib_ffi` and `cargo x bindings`.**
   - **The ABI:** one `macro_rules!` description per exposed library
     generates the C ABI and a `forgo_describe()` JSON manifest. A small
     ABI: numbers, byte slices in, owned buffers out (`forgo_free`), u64
     handle ids instead of pointers, error code plus message, and panics
     caught at the boundary. The type model matches WIT, so a WIT
     generator can come later.
   - **Wrappers**, from the manifest:
     - Python (ctypes);
     - JS/TS (the existing wasm path, with `.d.ts`);
     - the JVM (`java.lang.foreign`);
     - .NET (`LibraryImport`);
     - Go (cgo);
     - Swift (a module map);
     - C (a header).
   - **Tests:** smoke tests in each language, including a double free and
     a bad handle. CI runs Linux and Windows, plus macOS for Swift. Python
     and JS come first, then the rest.
   - **First libraries exposed:** syntax_highlight, json, yaml, png.
3. **`forgo_lib_parallel` and the bench harness.**
   - `forgo_lib_parallel`: the scoped work-stealing map from json lines
     and yaml streams, with ordered results and `PARALLEL_FROM` as a
     parameter. Bench against rayon.
   - The bench harness: move the shared `report.rs` helpers into
     `forgo_bench_harness`, and bring `forgo_lib_png_bench` onto it.
4. **Port 8: adaptive embedding** in `forgo_lib_stego` and pngcrypt.
5. **Port 9: migration.** Anything left in pngcrypt moves over. Then the
   pngcrypt repository is archived, only with the owner's OK.

## Follow-ups, not blocking

- **Deflate:**
  - streaming;
  - PNG decoding is 1.3–1.5× slower than the png crate, about 76% of it
    in inflate on photos full of literals, where fdeflate is faster;
  - deflate's bit I/O onto `forgo_lib_bits`, with its own A/B;
  - the self-sufficient bench inputs, replacing Silesia with the
    repository's own files and generated data. Strict benchmark runs wait
    for an idle machine.
- **Tests and audits:**
  - **Real self-sufficiency for the older libraries.** CI still gates on
    third-party data for yaml, toml, json, markdown, semver, regex,
    languages and syntax_highlight: the official suites, VS Code's
    grammars, tests and themes, Oniguruma's tests and the Oniguruma oracle.
    The benches gate on the Silesia files and the other bench inputs too.
    Since #163 these fetches are cached (`.github/actions/fetch-cached`),
    keyed on their pins, so CI reaches those hosts only when a pin changes.
    That stops the 503s, but it isn't self-sufficiency: a cold cache or a
    new pin still waits on a third party. The real fix comes one library at
    a time, as png, crypto and stego did in #151. Replace each suite in
    gating CI with tests built from the repository's own data:
    - specifications written out as tests;
    - reference implementations;
    - generated inputs.

    Then move the third-party suite to the weekly audit
    (`.github/workflows/suites.yaml`). When the last one has moved,
    `fetch-cached` goes;
  - a CLI bench crate (`forgo_lib_cli` against clap and lexopt).
- **Survey fixes still open:**
  - one Unicode generator and version (16) for regex, markdown and text,
    once regex can leave Unicode 14 without changing its Oniguruma
    results;
  - `MixHasher` (`highlight/tokenize.rs`) on the chunked mix;
  - `stego::jpeg_history` with a precomputed DCT basis;
  - png's encoder filtering per filter type.
- **Dependencies:**
  - `Cargo.lock` pins serde 1.0.229, which has been yanked. Update it.
  - Plugin changes aren't guarded against running two at once. Once the
    MSRV is 1.89 or later, `File::try_lock` can guard them.
- **Publishing:**
  - `forgo` is `publish = true`, but depends on unpublished path-only
    crates (markdown, syntax_highlight, semver). Publishing waits for
    those.
  - Release order: bits → data → num, hash → toml, state → cli; yaml
    after bits, data and num (see [PUBLISHING.md](PUBLISHING.md)).

## How each step is made

- **Making a crate:** `cargo x new lib`, which keeps the workspace, CI
  matrices and README rows in step. A new bench crate goes in:
  - the root `Cargo.toml`'s `exclude`;
  - ci.yaml's bench matrix;
  - audit.yaml's lockfile matrix.

  It has its own `[workspace]`, rust-toolchain 1.100.0, and the release
  profile copied.
- **Checks before a PR:**
  - `cargo fmt --all`;
  - clippy on stable and `+1.101.0`, with and without `--all-features`,
    plus `--no-default-features` for each changed crate (CI's lint does
    that);
  - `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps
    --all-features`;
  - `cargo x deps check`;
  - `cargo +1.88.0 build`;
  - `cargo test --workspace`, with and without `--all-features`;
  - `cargo metadata --locked` in each `crates/*_bench`.
- **A/B numbers:**
  1. Make a worktree of origin/main and copy the bench's `inputs/` into
     it.
  2. Build `measure` in both trees, the baseline with `CARGO_TARGET_DIR`
     set apart.
  3. Run `./target/release/ab BEFORE AFTER --rounds N 'section|crate|input'`.

  Under 3% is noise. An A/A copy measures the harness's own bias. The
  `release-lto` profile separates code layout from real cost.
- **CI flakes:** data fetches return 503 or 429, and wasm jobs get
  cancelled. Re-run the failed jobs. The lint matrix is fail-fast, so one
  real failure cancels the rest.
- **Merging:** squash only. CI runs only on PRs into main, so a stacked
  branch gets no CI until it's rebased onto main.
