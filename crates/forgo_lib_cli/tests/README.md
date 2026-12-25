# forgo_lib_cli tests

What each test file covers. None needs any data; the shells and man-page
checkers are used where installed and skipped (with a note) where not.

| File | Covers | Needs |
|---|---|---|
| `parse.rs` | every form of argument, where values come from (command line, environment, config, default), help and version, every kind of mistake and its message, a parent's own options | nothing |
| `generated.rs` | help, exactly; man pages, and their validity; the manifest's round trip | `mandoc` or `groff`, optionally |
| `complete.rs` | completion candidates, each shell's answer format, splitting a command line, the bash script run, the zsh and fish scripts parsed | `bash`, `zsh`, `fish`, optionally |
| `app.rs` | whole programs in memory: output and exit codes, settings in order of precedence from a real config file, forgo's plugin protocol | a temporary directory |
| `support.rs` | directories on each system, config edits and saves, colour variables, secrets, progress, prompts | a temporary directory |

`common/mod.rs` is the spec they share: `forgo-demo`, shaped like
forgo-pngcrypt.
