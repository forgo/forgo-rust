# forgo tests

What each test file covers. None needs any data.

| File | Covers | Needs |
|---|---|---|
| `cli.rs` | `forgo highlight` and `forgo markdown render` run as a program: every format, themes by name, file, config and environment, languages, NO_COLOR, help, versions and exit codes | nothing |
| `plugins.rs` | plugins run as `forgo <name>` (exit codes, `FORGO_INVOKED_AS`), the search order and hidden programs, `list`, `info` and `doctor`, help and completion handed to plugins, forgo's own commands kept, names that aren't plugins'; on Unix, scripts with a wrong protocol, a forgo requirement not met, a broken manifest, files that can't run, and one that never answers | a temporary directory |
| `install.rs` (Unix) | `forgo plugin install`, `upgrade` and `remove` with a stand-in for cargo: forgo's own plugins built at forgo's commit, `--git` and `--path` sources and what `upgrade` builds again, a failed build changing nothing, removing only what forgo installed, wrong requests, and an interrupted install reported by `doctor` and finished by the next change | a temporary directory |

The install steps themselves (the state machine checked with
forgo_lib_state's `Graph`, and a crash after every step of an install, a
replacement and a remove, then recovery) are unit tests in
`src/install.rs`, run on every system.

The plugins are copies of the forgo program itself, which answers the
protocol on every system.
