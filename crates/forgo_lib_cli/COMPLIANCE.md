# Compliance

What forgo_lib_cli follows, and how each is checked.

| Convention | Followed | Checked by |
|---|---|---|
| POSIX utility syntax (Utility Conventions, XBD §12.2) and GNU long options | short flags clustered (`-vf`), a short option's value attached or next (`-oout`, `-o out`), `--long=value` or `--long value`, `--` ends options, a value starting with `-` written `--opt=-x`, negative numbers taken as values | `tests/parse.rs` |
| Exit status | 0 success, 1 failure, 2 a usage mistake (as `grep`, `diff` and BSD's sysexits-free tools) | `tests/app.rs` |
| `--help` and `--version` on standard output, errors on standard error; a closed pipe (`\| head`) isn't an error | | `tests/app.rs` |
| XDG Base Directory Specification 0.8 | `XDG_CONFIG_HOME`, `XDG_DATA_HOME`, `XDG_CACHE_HOME`, used only if absolute; `~/.config`, `~/.local/share`, `~/.cache` otherwise | `tests/support.rs` |
| Windows known folders | `%APPDATA%` (roaming) for config, `%LOCALAPPDATA%` for data and cache | `tests/support.rs` |
| macOS | `~/Library/Caches` for the cache; config and data in the XDG places, as most command-line tools keep them | `tests/support.rs` |
| [NO_COLOR](https://no-color.org) and CLICOLOR_FORCE | a non-empty `NO_COLOR` turns colour off; `CLICOLOR_FORCE` on; `TERM=dumb` off; `FORGO_COLOR` overrides them | `tests/support.rs` |
| man(7) | `.TH`, `NAME`, `SYNOPSIS`, `DESCRIPTION`, `OPTIONS`, …; `\`, `-` and lines starting with `.` or `'` escaped | `tests/generated.rs`, and `mandoc -T lint` (or `groff -ww`) on every page where either is installed |
| bash programmable completion | `complete -F`, the line up to the cursor (`COMP_LINE`, `COMP_POINT`), one candidate a line, only what follows `=` or `:` replaced (`COMP_WORDBREAKS`), files when there's nothing to offer | `tests/complete.rs` runs the script in bash with a stand-in program |
| zsh, fish and PowerShell completion | `_describe` with `value:description`; `complete -c … -a` with tab-separated descriptions; `Register-ArgumentCompleter -Native` | the answers in each format; zsh's and fish's scripts parsed by the shell where installed |
| TOML 1.0 for the config file and manifest | through [forgo_lib_toml](../forgo_lib_toml), editing in place | `tests/support.rs`, `tests/generated.rs` |

A secret read from standard input is refused from a terminal (so it isn't
typed where it's echoed or kept in history), loses one trailing newline
(`\n` or `\r\n`), and is zeroed when dropped. Zeroing is best effort:
copies the allocator or the program made elsewhere aren't reached.
