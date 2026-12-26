# forgo

![GitHub contributors](https://img.shields.io/github/contributors/forgo/forgo-rust)

The forgo libraries on the command line, and their plugins.

## Highlighting

```sh
forgo highlight src/main.rs                 # in colour, in a terminal
forgo highlight src/main.rs > main.html     # HTML with inline styles otherwise
forgo highlight -f classes --page main.rs > page.html   # with its stylesheet
cat config.json | forgo highlight -l json   # standard input: name the language
forgo highlight -f tokens main.rs           # each token and its scopes
forgo highlight -f css -t github-light-default > light.css
forgo highlight --list                      # languages and themes
```

Code is coloured as VS Code colours it
([forgo_lib_syntax_highlight](../forgo_lib_syntax_highlight)). The
language comes from `--lang`, the file's name, or its first line (`#!`);
`--theme` takes a built-in theme or a VS Code theme file. ANSI uses
24-bit colour where `COLORTERM` says the terminal has it, the 256-colour
palette otherwise (`--colors` decides), and none with `NO_COLOR` set.

## Markdown

```sh
forgo markdown render README.md > README.html   # CommonMark and GitHub's extensions
forgo markdown render --safe comment.md         # raw HTML and unsafe links left out
forgo markdown render --highlight README.md     # code blocks coloured (inline styles)
forgo markdown render --classes --page -t github-light-default README.md > page.html
```

`--theme` can also be set once, as `theme` in forgo's `config.toml`
(`[forgo]` section), or as `FORGO_THEME`.

## Plugins

Any program named `forgo-<name>` is a plugin, run as `forgo <name>`:

```sh
forgo pngcrypt encrypt notes.txt cat.png out.png < key.hex   # runs forgo-pngcrypt
forgo help pngcrypt          # its help
forgo plugin list            # each plugin, its version and what it does
forgo plugin list --paths    # and where it is
forgo plugin info pngcrypt   # its commands, and any problems
forgo plugin doctor          # every plugin checked; exits 1 if one has a problem
```

forgo looks for plugins in its own `bin` directory first: `bin` in its
data directory, `$FORGO_HOME/data/bin` if `FORGO_HOME` is set, else
`~/.local/share/forgo/bin` (`%LOCALAPPDATA%\forgo\bin` on Windows).
Then it looks on `PATH`. The first program of a name is the one that
runs. `forgo plugin doctor` reports any that it hides.

A plugin runs with `FORGO_INVOKED_AS="forgo <name>"`, so its messages and
help say `forgo <name>`. On Unix it replaces forgo's process, so its exit
code and signals are its own. forgo's own commands (`highlight`,
`markdown`, `plugin`, `help`) can't be replaced by a plugin.

`forgo --help` lists the plugins with forgo's own commands, and shell
completion (`forgo` is built with [forgo_lib_cli](../forgo_lib_cli))
completes a plugin's name and then asks the plugin for the rest.

`info` and `doctor` ask each plugin for its manifest (`forgo-<name>
--forgo-manifest`), giving it 5 seconds to answer. They check four things:
- that the plugin speaks this forgo's protocol;
- that its manifest names it as its file does;
- that it accepts this forgo's version;
- that no other program of the same name is hidden by it.

Plugins are written with [forgo_lib_cli](../forgo_lib_cli), which answers
the protocol for them; [forgo-pngcrypt](../forgo_pngcrypt) is one.

### Installing plugins

```sh
forgo plugin install pngcrypt                  # forgo's own, at forgo's commit
forgo plugin install mine --git URL [--branch B | --tag T | --rev C]
forgo plugin install mine --path ./forgo-mine [--locked]
forgo plugin upgrade [NAME...]                 # build them again, from where they came from
forgo plugin remove mine
```

`install` builds `forgo-<name>` with `cargo install` (so it needs Rust)
and puts it in forgo's `bin` directory, replacing one forgo installed
before. Without `--git` or `--path`, the name is one of the plugins in
this repository, built from it at the commit this forgo was built from
(or at its release tag `forgo@VERSION`), with its `Cargo.lock`. `CARGO`
names the cargo to run. Nothing is published to a registry yet; that
will be another source.

forgo records each install in `data/plugins/installed.toml`, so
`upgrade` builds it the same way: forgo's own plugins at forgo's
commit (only when forgo has moved), a branch or a directory again, a
pinned commit or tag never. `remove` removes only what forgo
installed. `info` says where an installed plugin came from.

Each change is journaled step by step in `data/plugins/journal.toml`:
build into a staging directory, swap the new program in and the old
one aside, record it, clean up. If one stops part way (a crash, Ctrl-C),
the next `install`, `upgrade` or `remove` finishes it, or undoes it if
it stopped while building, before anything installed had changed.
`doctor` reports one waiting. Run one change at a time.

## Exit codes

0 on success. 1 for a file, language, theme or plugin that can't be
used, or a plugin with a problem (`doctor`). 2 for a mistake on the
command line. A plugin's command exits as the plugin does.
