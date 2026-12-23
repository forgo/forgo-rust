# forgo_lib_semver

[Semantic Versioning 2.0.0](https://semver.org) for Rust: versions, and
version requirements in Cargo's syntax and npm's. No dependencies, no
`unsafe`, `no_std` (with `alloc`).

- **Exact.** Accepts exactly the specification's grammar, with numbers of any
  size ([COMPLIANCE.md](COMPLIANCE.md)).
- **Both requirement syntaxes.** Cargo's, as the `semver` crate reads it, and
  npm's, with node-semver's results on all of about 448,000 cases recorded
  from its own tests.
- **Set operations.** Whether one requirement includes, meets or equals
  another, across both syntaxes, with the version that proves it.
- **Fast.** Parses versions as fast as the `semver` crate; sorting and
  requirements cost a little more ([comparison](docs/70-comparison.md)).

## Install

```sh
cargo add forgo_lib_semver
```

## Quick start

```rust
use forgo_lib_semver::{Bump, Req, Version};

let v = Version::parse("1.7.2")?;
assert_eq!(v.bump(Bump::Minor)?.to_string(), "1.8.0");
assert!(v > Version::parse("1.7.2-rc.1")?);

// Cargo's syntax, and npm's.
let cargo = Req::cargo("1.4, <1.8")?;
let npm = Req::npm("1.4 - 1.7 || ^2.1.0")?;
assert!(cargo.matches(&v) && npm.matches(&v));

// Every version the first matches, the second does too.
assert!(cargo.is_subset(&npm));
# Ok::<(), forgo_lib_semver::Error>(())
```

## Guides

| Guide | What it covers |
|---|---|
| [Versions](docs/10-versions.md) | parsing, precedence, bumping, lenient input |
| [Requirements](docs/20-requirements.md) | Cargo's syntax and npm's, side by side |
| [Set operations](docs/30-sets.md) | overlap, inclusion, equivalence, simplifying |
| [npm's own API](docs/40-npm.md) | node-semver's functions, with its results |
| [Errors](docs/50-errors.md) | every kind, and when |
| [How it compares](docs/70-comparison.md) | compliance and speed against the other crates |
| [Coming from other crates](docs/80-migrating.md) | `semver` and node-semver, call by call |

## MSRV and license

Rust 1.88 or newer. MIT license.
