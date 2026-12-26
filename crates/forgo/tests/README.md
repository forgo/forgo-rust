# forgo tests

What each test file covers. None needs any data.

| File | Covers | Needs |
|---|---|---|
| `cli.rs` | `forgo highlight` and `forgo markdown render` run as a program: every format, themes by name, file, config and environment, languages, NO_COLOR, help, versions and exit codes | nothing |
| `plugins.rs` | plugins run as `forgo <name>` (exit codes, `FORGO_INVOKED_AS`), the search order and hidden programs, `list`, `info` and `doctor`, help and completion handed to plugins, forgo's own commands kept, names that aren't plugins'; on Unix, scripts with a wrong protocol, a forgo requirement not met, a broken manifest, files that can't run, and one that never answers | a temporary directory |

The plugins are copies of the forgo program itself, which answers the
protocol on every system.
