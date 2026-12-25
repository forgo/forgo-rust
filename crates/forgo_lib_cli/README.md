# forgo_lib_cli

Command-line programs from one spec. The parser, `--help`, man pages,
shell completions and forgo's plugin manifest all come from the same
`Command`, so the docs can't drift from what the program does. Around it:
the config file, forgo's directories, colour, secrets piped in on standard
input, progress bars, and prompts written as state machines. No
dependencies but forgo's own (TOML, state machines), no `unsafe`.

It's what forgo and its plugins (`forgo-pngcrypt`, …) are built with, and
it works as well for any other program.

- **One spec.** `Command` and `Arg` builders: flags, options, positionals,
  subcommands and aliases; defaults, choices, environment variables and
  config keys; help text and examples. Globals carry into subcommands.
- **A parser that explains itself.** `--long=value`, short clusters
  (`-vvo out.png`), `--`, negative numbers as values. A typo gets a
  suggestion (`unknown option '--froce' (did you mean '--force'?)`), and a
  bad value says where it came from (`(from $DEMO_FORCE)`, `(from config
  key 'plugins.demo.level')`).
- **Values in a fixed order:** the command line, then the environment,
  then the config file, then the default. `Matches::source` says which.
- **Everything generated:** help (wrapped to the terminal), man pages
  (one per command), completion scripts for bash, zsh, fish and
  PowerShell, and the manifest forgo reads from a plugin.
- **Whole programs.** `App::run` answers `--help`, `--version` and forgo's
  protocol, loads the config, prints errors with the usage, and returns
  the exit code: 0, 1 for an error, 2 for a usage mistake. `App::run_with`
  does the same in memory, for tests.
- **Prompts as state machines** ([forgo_lib_state](../forgo_lib_state)):
  a prompt is a machine whose effects are "say" and "ask", so it can be
  tested with scripted answers, no terminal needed.

## Install

```sh
cargo add forgo_lib_cli
```

## Quick start

```rust
use forgo_lib_cli::{Arg, Command, Parsed, Source, parse};

let cli = Command::new("forgo-greet")
    .about("Says hello")
    .arg(Arg::flag("loud").short('l').help("Shout it").global())
    .arg(Arg::option("name").short('n').help("Who to greet").default("world"))
    .command(Command::new("wave").about("Wave instead").arg(Arg::positional("at").required()))
    .command(Command::new("bow").about("Bow instead"));

let Parsed::Run(m) = parse(&cli, &["--name=you", "wave", "-l", "the crowd"]).unwrap() else { panic!() };
assert_eq!(m.command(), Some("wave"));
assert!(m.flag("loud"));
assert_eq!(m.value("at"), Some("the crowd"));
assert_eq!(m.value("name"), Some("you"));
assert_eq!(m.source("name"), Some(&Source::CommandLine));

let Parsed::Run(m) = parse(&cli, &["bow"]).unwrap() else { panic!() };
assert_eq!((m.value("name"), m.source("name")), (Some("world"), Some(&Source::Default)));

assert_eq!(parse(&cli, &["wave"]).unwrap_err().to_string(), "<AT> is required");
assert_eq!(parse::<&str>(&cli, &[]).unwrap_err().to_string(), "a command is needed: wave, bow");
assert_eq!(parse(&cli, &["wvae"]).unwrap_err().to_string(), "unknown command 'wvae' (did you mean 'wave'?)");
```

## A whole program

`App` runs a program on this process's arguments. In a test, `run_with`
takes the arguments, the environment and the output streams instead:

```rust
use forgo_lib_cli::{App, Arg, Command, Failure, Io};

let cli = Command::new("forgo-greet")
    .about("Says hello")
    .arg(Arg::option("name").default("world").config("name"));
let app = || App::new(cli.clone(), "1.0.0");
let main = |mut cx: forgo_lib_cli::Context<'_>| {
    let name = cx.matches.value("name").unwrap().to_string();
    if name.is_empty() {
        return Err(Failure::Usage("a name can't be empty".into()));
    }
    cx.print(&format!("hello, {name}\n"))
};

// The environment: FORGO_GREET_NAME is the `name` config key's variable.
let env = |k: &str| (k == "FORGO_GREET_NAME").then(|| "you".to_string());
let (mut out, mut err) = (Vec::new(), Vec::new());
let mut io = Io { env: &env, out: &mut out, err: &mut err, out_is_terminal: false };
assert_eq!(app().run_with(&[], &mut io, main), 0);
assert_eq!(out, b"hello, you\n");

let (mut out, mut err) = (Vec::new(), Vec::new());
let mut io = Io { env: &env, out: &mut out, err: &mut err, out_is_terminal: false };
assert_eq!(app().run_with(&["--name=".into()], &mut io, main), 2);
assert!(String::from_utf8(err).unwrap().starts_with("forgo-greet: a name can't be empty\n\nUsage: forgo-greet"));
```

In `main.rs` that's `fn main() -> ExitCode { App::new(cli, version).run(main) }`.

A program named `forgo-<name>` is a forgo plugin. forgo runs it with
`FORGO_INVOKED_AS="forgo <name>"`, so its messages say `forgo <name>`, and
asks it, as its first argument:

| Argument | Answer |
|---|---|
| `--forgo-manifest` | the manifest, in TOML: name, version, protocol, the forgo versions it needs, its commands |
| `--forgo-man DIR` | its man pages, written to `DIR` |
| `--forgo-completions SHELL` | its completion script for `bash`, `zsh`, `fish` or `powershell` |
| `--forgo-complete SHELL -- WORDS` | the completions for a partial command line, in that shell's format |

Its settings live in forgo's `config.toml`, under `[plugins.<name>]`, and
its environment variables are `FORGO_<NAME>_<KEY>`.

## Generated docs

```rust
use forgo_lib_cli::{Arg, Command, help, man, complete::{self, Shell}};

let cli = Command::new("forgo-greet")
    .about("Says hello")
    .arg(Arg::option("name").short('n').value_name("WHO").help("Who to greet").default("world"))
    .example("--name you", "Greet you");

assert_eq!(help::help(&cli, &[], "forgo greet", 80), "\
Says hello

Usage: forgo greet [OPTIONS]

Options:
  -n, --name <WHO>  Who to greet [default: world]
  -h, --help        Show this help
  -V, --version     Show the version

Examples:
  forgo greet --name you
      Greet you
");

let pages = man::pages(&cli, "1.0.0");
assert_eq!(pages[0].name, "forgo-greet.1");
assert!(pages[0].text.starts_with(".TH FORGO\\-GREET 1"));

let bash = complete::script(Shell::Bash, "forgo-greet");
assert!(bash.contains("complete -o default -F _forgo_greet_complete 'forgo-greet'"));
```

## Secrets, progress and prompts

```rust
use forgo_lib_cli::flow::{Script, confirm};
use forgo_lib_cli::{progress::Progress, secret};

// A key is piped in, never typed: a terminal on stdin is refused.
let key = secret::read(&b"hunter2\n"[..], false, "the key").unwrap();
assert_eq!(key.expose(), b"hunter2");
assert_eq!(format!("{key:?}"), "Secret(..)"); // and zeroed when dropped
assert!(secret::read(&b"hunter2\n"[..], true, "the key").is_err());

// Progress on standard error (here a buffer), only on a terminal.
let mut out = Vec::new();
let mut bar = Progress::new(&mut out, "Encoding", Some(4), true);
bar.set(1);
drop(bar);
assert!(String::from_utf8(out).unwrap().contains("Encoding [#####...............]  25% 1/4"));

// A prompt, answered by a script instead of a person.
let mut term = Script::new(["maybe", "y"]);
assert!(confirm(&mut term, "Overwrite out.png?", false).unwrap());
assert_eq!(term.transcript, "Overwrite out.png? [y/N] maybe\nPlease answer y or n.\nOverwrite out.png? [y/N] y\n");
```

`flow::run` drives any machine whose effects are `flow::Io` (say, ask,
done) against a `Terminal`: `Tty` (the user's terminal, even with
standard input and output redirected) or `Script`.

## Where things go

`dirs::Dirs::of("forgo")` gives forgo's config, data and cache
directories: the XDG ones on Linux (`~/.config/forgo`, …), the same on
macOS but with the cache in `~/Library/Caches`, and `%APPDATA%` and
`%LOCALAPPDATA%` on Windows. `FORGO_HOME` puts all three in one place.
`FORGO_CONFIG_FILE` names the config file directly.

`config::Config` reads and edits it, keeping its comments and layout, and
saves through a temporary file so a reader never sees half of it.

Colour follows `FORGO_COLOR` (`always`, `never`), then `NO_COLOR`,
`CLICOLOR_FORCE` and `TERM=dumb`, then whether output is a terminal.

## Not yet

- Option groups and conflicts between options (`--a` needs `--b`).
- Values other than UTF-8 (`OsString` arguments are refused, with a
  message).
- Colour in help.

## MSRV and license

Rust 1.88 or newer. MIT license.
