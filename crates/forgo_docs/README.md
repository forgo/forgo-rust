# forgo_docs

`cargo x docs` makes a documentation site for each library, and one for the
workspace that links to them, from the Markdown the repository already has.
[forgo_lib_markdown](../forgo_lib_markdown) reads it and
[forgo_lib_syntax_highlight](../forgo_lib_syntax_highlight) colours the code.

```bash
cargo x docs                    # every site, in target/docs
cargo x docs forgo_lib_yaml     # one library's
cargo x docs --api              # with each library's API reference, from rustdoc
cargo x docs --check            # check every link; write nothing
```

Open `target/docs/index.html`: the pages need no server.

`cargo x docs --sites` makes what is deployed to `forgo.software`'s
subdomains instead, in `target/sites`: see [the public sites](../../sites).

## What becomes a page

Files are found by name, so a new crate or guide needs no list edited.

| File | Page |
|---|---|
| `README.md` | Overview |
| `docs/*.md` | Guides, in the order of their names (`10-editing.md` is `editing.html`) |
| `docs/design.md` or `DESIGN.md` | How it works |
| `COMPLIANCE.md` | Compliance |
| the `_bench` crate's `RESULTS.md` and `README.md` | Benchmarks, How it's measured |
| `tests/README.md` | Tests |
| `CHANGELOG.md`, `THIRD-PARTY.md` | Changelog, Third-party notices |

The workspace's own site has the root README, `ARCHITECTURE.md` and
`PUBLISHING.md`.

With `--api`, each library's site also has rustdoc's pages, every feature
on. The `_wasm` crates have none: their API is JavaScript's, in their
READMEs and `.d.ts` files.

## Search

`/` or Cmd+K searches a site: every word typed must be in a section, and
one in its heading counts for more. The index is `search.js`, made with the
pages and loaded at the first search.

## Links

Write links as they work on GitHub. One to a file with a page leads to that
page, in whichever site it is; one to any other file leads to it on GitHub.
A link to a file or heading that doesn't exist is an error with its file and
line, and the exit code is 1. This crate's tests check the whole
repository, so CI fails on one.

Links to other websites aren't followed, nor are links in raw HTML.

## Code

Lines rustdoc hides (`# use ...`) are hidden. A block in a language this
crate doesn't build in (its `Cargo.toml` lists them) is shown plain. TOML
uses INI's grammar, as VS Code has none for TOML.
