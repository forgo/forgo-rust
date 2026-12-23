# npm's own API

[`npm`] mirrors node-semver's functions, with the same results:
`satisfies`, `valid_range`, `inc`, `coerce`, `min_version`,
`max_satisfying`, `gtr`, `subset`, `simplify_range` and the rest, with the
`loose` and `include_prerelease` options.

```rust
use forgo_lib_semver::npm::{self, IdentifierBase, NpmOptions};

let o = NpmOptions::default();
assert!(npm::satisfies("1.2.3-beta.4", ">=1.2.3-beta.1 <1.3", o));
assert_eq!(npm::inc("1.2.3", "prerelease", o, Some("beta"), IdentifierBase::One).as_deref(), Some("1.2.4-beta.1"));
assert_eq!(npm::valid_range(">=1.2 <2 || 3.x", o).as_deref(), Some(">=1.2.0 <2.0.0-0||>=3.0.0 <4.0.0-0"));
assert_eq!(npm::valid("v1.2.3", o).as_deref(), Some("1.2.3"));
```

node-semver computes `intersects` and `subset` with shortcuts; [`npm`]
gives the same answers, and [`Req`] the exact ones. For example,
`>=1 <3` is a subset of `>=1 <2 || >=2 <3`, but node-semver says it
isn't, because neither alternative covers it alone.

[`Req`]: https://docs.rs/forgo_lib_semver/latest/forgo_lib_semver/struct.Req.html
[`npm`]: https://docs.rs/forgo_lib_semver/latest/forgo_lib_semver/npm/index.html
