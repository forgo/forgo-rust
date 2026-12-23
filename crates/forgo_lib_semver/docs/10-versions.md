# Versions

```rust
use forgo_lib_semver::{Bump, Release, Version};

let v = Version::parse("1.0.0-rc.1+build.5")?;
assert_eq!((v.major.to_u64(), v.pre.as_str(), v.build.as_str()), (Some(1), "rc.1", "build.5"));

// Precedence (SemVer §11) ignores build metadata; `Ord` breaks the tie
// with it, so sorting is deterministic and agrees with `==`.
let (a, b) = (Version::parse("1.0.0+a")?, Version::parse("1.0.0+b")?);
assert!(a.precedence_eq(&b) && a != b && a < b);

// Bumping follows SemVer §7–8 and npm's `inc`.
assert_eq!(v.bump(Bump::Release)?.to_string(), "1.0.0");
assert_eq!(Version::parse("1.2.3")?.bump(Bump::Preminor(Some("beta")))?.to_string(), "1.3.0-beta.0");
assert_eq!(v.diff(&Version::parse("1.0.0")?), Some(Release::Major));

// No size limit.
let big = Version::parse("18446744073709551616.0.0")?;
assert!(big > Version::new(u64::MAX, 0, 0));
# Ok::<(), forgo_lib_semver::Error>(())
```

`Version::parse` is strict: `v1.2.3`, `1.2` and `01.2.3` are errors, with
the reason and the byte where it went wrong. [`Version::parse_lenient`]
accepts what npm's loose mode does (`v1.2.3`, `=1.2.3`, `1.2.3beta`), and
[`Version::coerce`] finds a version in free text (`"rust 1.88"` gives
`1.88.0`).

[`Version::parse_lenient`]: https://docs.rs/forgo_lib_semver/latest/forgo_lib_semver/struct.Version.html#method.parse_lenient
[`Version::coerce`]: https://docs.rs/forgo_lib_semver/latest/forgo_lib_semver/struct.Version.html#method.coerce
