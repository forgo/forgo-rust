# Set operations

Exact, over the versions each requirement matches, and across syntaxes:

```rust
use forgo_lib_semver::Req;

let cargo = Req::cargo("^1.2")?;
let npm = Req::npm(">=1.2.0 <2.0.0-0")?;
assert!(cargo.is_equivalent(&npm));

// Each answer comes with the version that proves it.
let a = Req::npm("^1.2.3-rc.1")?;
let b = Req::npm(">=1.2.3")?;
assert!(!a.is_subset(&b));
assert_eq!(a.min_difference(&b).unwrap().to_string(), "1.2.3-rc.1");
assert_eq!(a.min_intersection(&b).unwrap().to_string(), "1.2.3");

// Unsatisfiable requirements, and the lowest version that matches.
assert!(Req::npm(">2 <1")?.is_unsatisfiable());
assert_eq!(Req::cargo(">1.2.3")?.min_version().unwrap().to_string(), "1.2.4");

// Drop what doesn't change the set.
assert_eq!(Req::npm("1.2.x || 1.2.3 || ^1.0.0")?.simplify().to_string(), ">=1.0.0 <2.0.0-0");
# Ok::<(), forgo_lib_semver::Error>(())
```

How: the endpoints of every comparator cut the version line into
finitely many pieces. In each piece, a requirement matches all releases or
none, and all pre-releases of a given `major.minor.patch` or none. So
comparing the two requirements piece by piece decides each question.
Random requirements are checked against direct matching (`tests/sets.rs`).
