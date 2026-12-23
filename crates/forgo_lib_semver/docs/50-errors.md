# Errors

An [`Error`](https://docs.rs/forgo_lib_semver/latest/forgo_lib_semver/struct.Error.html) says what is wrong, in which part, and at which byte.

```rust
use forgo_lib_semver::{ErrorKind, Part, Version};

let err = Version::parse("1.2.3-01").unwrap_err();
assert_eq!(err.kind(), ErrorKind::LeadingZero(Part::Pre));
assert_eq!(err.to_string(), "leading zero in a numeric pre-release identifier at byte 6");
```

| Kinds | When |
|---|---|
| `Empty`, `UnexpectedEnd`, `UnexpectedChar`, `UnexpectedCharAfter`, `LeadingZero`, `EmptyIdentifier` | parsing a version or a requirement |
| `UnexpectedAfterWildcard` (`1.*.3`), `WildcardNotTheOnlyComparator`, `ExpectedComma` | Cargo's syntax |
| `InvalidNpm` | npm's syntax |
| `InvalidArgument` (a bump that doesn't apply) | bumping |

The `npm` functions return `None` or `false` where node-semver returns
`null` or `false`.
