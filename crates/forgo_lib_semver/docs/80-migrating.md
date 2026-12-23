# Coming from other crates

What you call today, and what to call here.

| With `semver` | With forgo_lib_semver |
|---|---|
| `Version::parse(s)?`, `Version::new(1, 2, 3)` | the same |
| `v.major` (a `u64`) | `v.major.to_u64()` (`None` above `u64`) |
| `v.cmp_precedence(&w)` | the same |
| `VersionReq::parse(s)?` | `Req::cargo(s)?` |
| `req.matches(&v)` | the same |

| With node-semver (JavaScript) | With forgo_lib_semver |
|---|---|
| `semver.satisfies(v, range)` | `npm::satisfies(v, range, options)`, or `Req::npm(range)?.matches(&v)` for many versions |
| `semver.valid(v)`, `semver.validRange(range)` | `npm::valid`, `npm::valid_range` |
| `semver.inc(v, 'minor')` | `npm::inc`, or `Version::bump` |
| `semver.coerce(s)` | `npm::coerce`, or `Version::coerce` |
| `semver.subset(a, b)` | `npm::subset` (the same answers), or `Req::is_subset` (exact) |
