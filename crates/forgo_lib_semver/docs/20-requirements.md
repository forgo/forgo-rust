# Requirements

```rust
use forgo_lib_semver::{Req, Version};

let v = |s| Version::parse(s).unwrap();

// Cargo: a bare version means `^`, comparators are separated by commas.
let cargo = Req::cargo("1.4, <1.8")?;
assert!(cargo.matches(&v("1.7.2")) && !cargo.matches(&v("1.8.0")));
assert_eq!(cargo.to_string(), "^1.4, <1.8");

// npm: a bare version means `=`, plus `||`, hyphen ranges and x-ranges.
let npm = Req::npm("1.4 - 1.7 || ^2.1.0")?;
assert!(npm.matches(&v("2.9.0")));
assert_eq!(npm.to_string(), ">=1.4.0 <1.8.0-0||>=2.1.0 <3.0.0-0");

// In both, a pre-release matches only when a comparator names its
// major.minor.patch with a pre-release of its own.
let rc = Req::npm(">=2.0.0-rc.1")?;
assert!(rc.matches(&v("2.0.0-rc.2")) && !rc.matches(&v("2.1.0-rc.1")));

// The best of a list.
let published = [v("1.4.0"), v("1.7.3"), v("1.8.0")];
assert_eq!(cargo.max_satisfying(&published), Some(&published[1]));
# Ok::<(), forgo_lib_semver::Error>(())
```

| | Cargo ([`Req::cargo`]) | npm ([`Req::npm`]) |
|---|---|---|
| `1.2.3` | `^1.2.3` | `=1.2.3` |
| all must match | `>=1.2, <1.5` | `>=1.2 <1.5` |
| alternatives | (none) | `1.x \|\| >=2.5` |
| ranges | (none) | `1.2.3 - 2.3.4` |
| wildcards | `*`, `1.*`, `1.2.x` | `*`, `1.x`, `1.2.*`, `""` |
| `v` prefix, spaces after operators | no | yes |
| limits | none (the `semver` crate: `u64`, 32 comparators) | none (node-semver: 2^53 − 1, 256 characters) |

[`Req::cargo`]: https://docs.rs/forgo_lib_semver/latest/forgo_lib_semver/struct.Req.html#method.cargo
[`Req::npm`]: https://docs.rs/forgo_lib_semver/latest/forgo_lib_semver/struct.Req.html#method.npm
