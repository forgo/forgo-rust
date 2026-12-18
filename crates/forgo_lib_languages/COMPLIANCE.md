# Compliance

forgo_lib_languages holds VS Code 1.150.0's languages, grammars and
language configurations, and finds a file's language as VS Code does.

| Check | Inputs | Result |
|---|---|---|
| Languages, against VS Code | VS Code's 109 colorize fixtures, each with the tokens VS Code records for it | each fixture's language, found by `for_path` from its file name or else by `for_first_line`, has the scope of every token VS Code gives it, in all 109 |
| Configurations | every built-in `language-configuration.json`; configurations in each of VS Code's shapes | each reads, and every pattern in it compiles; what VS Code's shapes say is read, what isn't understood is left out |
| Grammars, through an engine | the same fixtures, through forgo_lib_syntax_highlight with these grammars ([its COMPLIANCE.md](../forgo_lib_syntax_highlight/COMPLIANCE.md)) | every token's text and scopes as VS Code records them, in all 109 |

## The data

`scripts/grammars.py` makes it from VS Code 1.150.0's extensions, fetched
by `scripts/fetch-vscode.sh` and checked against `scripts/vscode.sha256`:

- **Grammars:** every grammar an extension contributes, minified into
  `grammars/<scope>.json`. Property lists are turned into JSON and the
  `information_for_contributors`, `version` and `$schema` fields are
  dropped; nothing else changes. Each grammar keeps the scopes it is
  injected into. VS Code's `source.c.platform` grammar, which no grammar
  includes, is left out.
- **Languages:** every language with a grammar, with the ids, aliases,
  extensions, file names, file name patterns and first-line patterns its
  extensions contribute. Each is a feature, `lang-<id>`, which also turns
  on the grammars it needs that have no language of their own: those it
  includes, and those injected into it.
- **Configurations:** each language's `language-configuration.json`,
  minified into `grammars/configurations/` (comments and trailing commas
  dropped, nothing else changed), for the 68 languages with one. They
  cover comments, brackets, auto-closing and surrounding pairs,
  indentation, on-enter and folding rules, and the word pattern. These
  files are VS Code's own, MIT.
- **Licences:** each grammar's upstream project and licence, from VS
  Code's `cgmanifest.json` files, with those projects' notices from its
  `ThirdPartyNotices.txt`, are in `grammars/NOTICES.md`. All are
  permissive: MIT, BSD, Apache-2.0, and TextMate's bundle licence.

## Lookups

- `for_path` guesses a language from a file as VS Code does: by its whole
  name, then a name pattern (`*` and `?`), then its longest extension,
  ignoring case.
- `for_first_line` tries the languages' first-line patterns, each with
  Oniguruma's meaning ([forgo_lib_regex](../forgo_lib_regex)).
- `find` takes an id, then an alias, then an extension without its dot.
  The aliases include the names VS Code's Markdown grammar knows code
  blocks by (```` ```shell ````), each name going to the first language
  that has it.

## Configurations

`Configuration::from_json` reads a configuration in the shapes VS Code's
files use:

- a line comment as a string or as `{ "comment", "noIndent" }`;
- patterns as a string or as `{ "pattern", "flags" }`;
- auto-closing pairs as pairs or as `{ "open", "close", "notIn" }`;
- `onEnterRules` with their actions (`indent`, `appendText`,
  `removeText`);
- `folding`'s `offSide` and `markers`.

Anything it doesn't understand is left out, as VS Code leaves it. Patterns
are JavaScript's and are compiled with Oniguruma's meaning. Inside a
character class the two read some things differently: a `-` next to a
class escape (`[\w-.]`), a `[`, `[^]` and `[]`. Those are rewritten to
mean what JavaScript means.
