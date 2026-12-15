# forgo

![GitHub contributors](https://img.shields.io/github/contributors/forgo/forgo-rust)

The forgo libraries on the command line.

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

Exit codes: 0 on success, 1 for a file, language or theme that can't be
used, 2 for a mistake on the command line.
