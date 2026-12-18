#!/usr/bin/env python3
"""Generate the built-in languages and grammars from VS Code's (fetched by
scripts/fetch-vscode.sh):

- grammars/<scope>.json: each grammar, minified (property lists turned
  into JSON; `information_for_contributors`, `version` and `$schema`
  dropped);
- src/builtin.rs: the languages and grammars, each behind the features
  that need it;
- forgo_lib_syntax_highlight's src/textmate/builtin.rs: each grammar's
  patterns compiled ahead (its grammars/programs/<scope>.bin, written by
  its `write_stored_programs` test), behind the same features;
- grammars/languages.json: each language's id, aliases, extensions, file
  names, scope and configuration file, for loading grammars on demand;
- grammars/configurations/<file>.json: each language's configuration
  (VS Code's language-configuration.json: comments, brackets, indentation
  and folding rules), minified;
- grammars/NOTICES.md: where each grammar comes from, and the licences of
  their upstream projects (from VS Code's cgmanifest.json files and its
  ThirdPartyNotices.txt);
- the `[features]` lines for both crates' Cargo.toml, printed.

Usage:
  scripts/fetch-vscode.sh
  python3 -I scripts/grammars.py vscode-data
"""
import json
import os
import plistlib
import re
import sys

DATA = sys.argv[1]
CRATE = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
OUT_DIR = os.path.join(CRATE, "grammars")
HIGHLIGHTER = os.path.join(os.path.dirname(CRATE), "forgo_lib_syntax_highlight")
DROP = ("information_for_contributors", "version", "$schema")

commit = open(os.path.join(DATA, ".pinned-commit")).read().strip()

grammars = {}  # scope -> {path, ext, language, inject_to, json}
languages = {}  # id -> {aliases, extensions, filenames, patterns, first_line}
grammar_of = {}  # language id -> scope
manifests = {}  # extension -> cgmanifest registrations

ext_root = os.path.join(DATA, "extensions")
for ext in sorted(os.listdir(ext_root)):
    pkg = os.path.join(ext_root, ext, "package.json")
    if not os.path.exists(pkg):
        continue
    contributes = json.load(open(pkg)).get("contributes", {})
    for g in contributes.get("grammars", []):
        scope, rel = g.get("scopeName"), g.get("path")
        if not scope or not rel:
            continue
        path = os.path.normpath(os.path.join(ext_root, ext, rel))
        if not os.path.exists(path):
            continue
        if path.endswith(".json"):
            data = json.load(open(path, encoding="utf-8"))
        else:
            data = plistlib.load(open(path, "rb"))
        for k in DROP:
            data.pop(k, None)
        grammars[scope] = {
            "ext": ext,
            "file": os.path.relpath(path, DATA),
            "language": g.get("language"),
            "inject_to": g.get("injectTo", []),
            "data": data,
        }
        if g.get("language"):
            grammar_of[g["language"]] = scope
    for l in contributes.get("languages", []):
        lid = l.get("id")
        if not lid:
            continue
        info = languages.setdefault(lid, {"aliases": [], "extensions": [], "filenames": [], "patterns": [], "first_line": None})
        for k, dst in (("aliases", "aliases"), ("extensions", "extensions"), ("filenames", "filenames"), ("filenamePatterns", "patterns")):
            for v in l.get(k, []):
                if isinstance(v, str) and v not in info[dst]:
                    info[dst].append(v)
        if isinstance(l.get("firstLine"), str):
            info["first_line"] = l["firstLine"]
        if isinstance(l.get("configuration"), str):
            info["configuration"] = os.path.normpath(os.path.join(ext, l["configuration"]))
    cg = os.path.join(ext_root, ext, "cgmanifest.json")
    if os.path.exists(cg):
        manifests[ext] = json.load(open(cg)).get("registrations", [])


def includes(o, out):
    """External scopes a grammar includes."""
    if isinstance(o, dict):
        for k, v in o.items():
            if k == "include" and isinstance(v, str) and v and v[0] not in "#$":
                out.add(v.split("#", 1)[0])
            else:
                includes(v, out)
    elif isinstance(o, list):
        for v in o:
            includes(v, out)


deps = {s: set() for s in grammars}
for s, g in grammars.items():
    includes(g["data"], deps[s])

# The features that turn each grammar on: a language's own feature; a
# grammar without a language, the features of the languages that include
# it (through other such grammars) or that it's injected into.
features = {s: set() for s in grammars}
for s, g in grammars.items():
    if g["language"]:
        features[s].add("lang-" + g["language"])
for lid, scope in grammar_of.items():
    if scope not in grammars:
        continue
    feature = "lang-" + lid
    features[scope].add(feature)
    todo = list(deps[scope])
    seen = set()
    while todo:
        d = todo.pop()
        if d in seen or d not in grammars:
            continue
        seen.add(d)
        if grammars[d]["language"]:
            continue
        features[d].add(feature)
        todo.extend(deps[d])
for s, g in grammars.items():
    for target in g["inject_to"]:
        for lid, scope in grammar_of.items():
            if scope == target:
                features[s].add("lang-" + lid)
unused = [s for s, f in features.items() if not f]


def fence_names():
    """The names VS Code's Markdown grammar knows code blocks by (```sh),
    for each language: from its `fenced_code_block_*` rules, in the order
    it tries them, each mapped to a language by the extension's
    `embeddedLanguages`, else the rule's `meta.embedded.block.<id>`, else
    the grammar it includes."""
    md = grammars.get("text.html.markdown")
    if not md:
        return {}
    pkg = json.load(open(os.path.join(ext_root, md["ext"], "package.json")))
    embedded = {}
    for g in pkg["contributes"]["grammars"]:
        if g.get("scopeName") == "text.html.markdown":
            embedded = g.get("embeddedLanguages", {})
    lang_of_scope = {}
    for lid, scope in sorted(grammar_of.items()):
        lang_of_scope.setdefault(scope, lid)
    repo = md["data"]["repository"]
    out = {}
    for p in repo["fenced_code_block"]["patterns"]:
        rule = repo.get(p.get("include", "#")[1:], {})
        m = re.search(r"\(\?i:\(([^()]*)\)", rule.get("begin", ""))
        inner = rule.get("patterns", [{}])[0]
        content = inner.get("contentName", "").split(" ")[0]
        lid = embedded.get(content)
        if lid not in grammar_of:
            lid = content.removeprefix("meta.embedded.block.")
        if lid not in grammar_of:
            lid = next((lang_of_scope[i["include"]] for i in inner.get("patterns", []) if i.get("include") in lang_of_scope), None)
        if not m or lid not in grammar_of:
            continue
        for name in m.group(1).split("|"):
            name = name.replace("\\", "")
            if re.fullmatch(r"[A-Za-z0-9_.+#-]+", name):
                out.setdefault(lid, []).append(name)
    return out


# A fence name becomes an alias of its language, unless a language already
# has it as its id or an alias, or an earlier rule took it.
taken = {lid.lower() for lid in grammar_of}
for lid in grammar_of:
    taken.update(a.lower() for a in languages.get(lid, {}).get("aliases", []))
for lid, names in fence_names().items():
    info = languages.setdefault(lid, {"aliases": [], "extensions": [], "filenames": [], "patterns": [], "first_line": None})
    for name in names:
        if name.lower() not in taken:
            taken.add(name.lower())
            info["aliases"].append(name)

os.makedirs(OUT_DIR, exist_ok=True)
for name in os.listdir(OUT_DIR):
    if name.endswith(".json") and name != "languages.json":
        os.remove(os.path.join(OUT_DIR, name))
# Each grammar's patterns compiled ahead (G1d), written by the crate's
# `write_stored_programs` test: an empty file stands for none yet (its
# patterns are compiled when wanted), and a test fails until it's written.
PROGRAMS_DIR = os.path.join(HIGHLIGHTER, "grammars", "programs")
os.makedirs(PROGRAMS_DIR, exist_ok=True)


def jsonc(text):
    """JSON with comments and trailing commas, read: comments dropped
    (not inside strings), a comma before `}` or `]` dropped."""
    out = []
    comma = False
    i, n = 0, len(text)
    while i < n:
        c = text[i]
        if text.startswith("//", i):
            j = text.find("\n", i)
            i = n if j < 0 else j
            continue
        if text.startswith("/*", i):
            j = text.find("*/", i + 2)
            i = n if j < 0 else j + 2
            continue
        if c.isspace():
            i += 1
            continue
        if c == ",":
            comma = True
            i += 1
            continue
        if comma and c not in "}]":
            out.append(",")
        comma = False
        if c == '"':
            j = i + 1
            while j < n and text[j] != '"':
                j += 2 if text[j] == "\\" else 1
            out.append(text[i : j + 1])
            i = j + 1
            continue
        out.append(c)
        i += 1
    return json.loads("".join(out))


CONFIG_DIR = os.path.join(OUT_DIR, "configurations")
os.makedirs(CONFIG_DIR, exist_ok=True)
for name in os.listdir(CONFIG_DIR):
    os.remove(os.path.join(CONFIG_DIR, name))
config_file = {}  # the extension's path -> the file written


def configuration(info):
    """The language's configuration, written once, as a Rust expression."""
    path = info.get("configuration")
    if not path or not os.path.exists(os.path.join(DATA, "extensions", path)):
        return "None"
    if path not in config_file:
        name = path.replace("/", ".")
        data = jsonc(open(os.path.join(DATA, "extensions", path), encoding="utf-8").read())
        with open(os.path.join(CONFIG_DIR, name), "w", encoding="utf-8") as f:
            f.write(json.dumps(data, separators=(",", ":"), ensure_ascii=False))
        config_file[path] = name
    return 'Some(include_str!("../grammars/configurations/%s"))' % config_file[path]


def rust_str(s):
    out = []
    for c in s:
        if c in '"\\':
            out.append("\\" + c)
        elif 0x20 <= ord(c) < 0x7F:
            out.append(c)
        else:
            out.append("\\u{%x}" % ord(c))
    return '"%s"' % "".join(out)


def strs(v):
    return "&[" + ", ".join(rust_str(x) for x in v) + "]"


def cfg(fs):
    fs = sorted(fs)
    if len(fs) == 1:
        return '#[cfg(feature = "%s")]' % fs[0]
    return "#[cfg(any(%s))]" % ", ".join('feature = "%s"' % f for f in fs)


rs = []
rs.append("//! The built-in languages and grammars: VS Code's (release 1.150.0,")
rs.append("//! commit %s), in `grammars/`, each behind the features" % commit[:7])
rs.append("//! that use it. Generated by `scripts/grammars.py`; don't edit.")
rs.append("")
rs.append("use crate::{Grammar, Language};")
rs.append("")
rs.append("/// The grammars this build has, by scope.")
rs.append("#[rustfmt::skip]")
rs.append("pub(crate) static GRAMMARS: &[Grammar] = &[")
programs = []
programs.append("//! Each built-in grammar's patterns compiled ahead (`grammars/programs/`,")
programs.append("//! written by the `write_stored_programs` test), behind the features that")
programs.append("//! use it. Generated by forgo_lib_languages' `scripts/grammars.py`; don't")
programs.append("//! edit.")
programs.append("")
programs.append("/// The stored programs this build has: (grammar scope, bytes), by scope.")
programs.append("#[rustfmt::skip]")
programs.append("pub(crate) static PROGRAMS: &[(&str, &[u8])] = &[")
total = 0
for s in sorted(grammars):
    if not features[s]:
        continue
    g = grammars[s]
    text = json.dumps(g["data"], separators=(",", ":"), ensure_ascii=False)
    fname = s + ".json"
    with open(os.path.join(OUT_DIR, fname), "w", encoding="utf-8") as f:
        f.write(text)
    total += len(text.encode())
    rs.append("    " + cfg(features[s]))
    rs.append("    Grammar { scope: %s, json: include_str!(\"../grammars/%s\"), inject_to: %s }," % (rust_str(s), fname, strs(g["inject_to"])))
    prog = os.path.join(PROGRAMS_DIR, s + ".bin")
    if not os.path.exists(prog):
        open(prog, "wb").close()
    programs.append("    " + cfg(features[s]))
    programs.append("    (%s, include_bytes!(\"../../grammars/programs/%s.bin\"))," % (rust_str(s), s))
rs.append("];")
rs.append("")
built_in = [lid for lid in sorted(grammar_of) if grammar_of[lid] in grammars]
rs.append("/// How many languages this build has, plain text included.")
rs.append("#[rustfmt::skip]")
rs.append("const COUNT: usize = 1")
for lid in built_in:
    rs.append('    + cfg!(feature = "lang-%s") as usize' % lid)
rs.append("    ;")
rs.append("")
rs.append("/// The languages this build has: plain text, then VS Code's, by id.")
rs.append("#[rustfmt::skip]")
rs.append("pub(crate) static LANGUAGES: [Language; COUNT] = [")
rs.append("    crate::plain(),")
for lid in built_in:
    scope = grammar_of[lid]
    info = languages.get(lid, {"aliases": [], "extensions": [], "filenames": [], "patterns": [], "first_line": None})
    rs.append('    #[cfg(feature = "lang-%s")]' % lid)
    first = "Some(%s)" % rust_str(info["first_line"]) if info["first_line"] else "None"
    rs.append(
        "    Language::builtin(%s, %s, %s, %s, %s, %s, %s, %s),"
        % (rust_str(lid), strs(info["aliases"]), strs(info["extensions"]), strs(info["filenames"]), strs(info["patterns"]), first, rust_str(scope), configuration(info))
    )
rs.append("];")
open(os.path.join(CRATE, "src/builtin.rs"), "w").write("\n".join(rs) + "\n")
programs.append("];")
open(os.path.join(HIGHLIGHTER, "src/textmate/builtin.rs"), "w").write("\n".join(programs) + "\n")

# The languages, for loading their grammars on demand (the wasm package).
manifest = []
for lid in sorted(grammar_of):
    scope = grammar_of[lid]
    if scope not in grammars:
        continue
    info = languages.get(lid, {"aliases": [], "extensions": [], "filenames": []})
    manifest.append({
        "id": lid,
        "aliases": info["aliases"],
        "extensions": info["extensions"],
        "filenames": info["filenames"],
        "scope": scope,
        # Its language configuration, in configurations/ (or null).
        "configuration": config_file.get(info.get("configuration")),
    })
with open(os.path.join(OUT_DIR, "languages.json"), "w", encoding="utf-8") as f:
    json.dump(manifest, f, separators=(",", ":"), ensure_ascii=False)

# Notices.
tpn = open(os.path.join(DATA, "ThirdPartyNotices.txt"), encoding="utf-8").read()
sections = re.split(r"\n-{20,}\n", tpn)
by_url = {}
for sec in sections:
    lines = sec.strip("\n").split("\n")
    if len(lines) >= 2 and lines[1].startswith("http"):
        by_url[lines[1].strip().rstrip("/").lower().removesuffix(".git")] = sec.strip("\n")

md = []
md.append("# The built-in grammars' sources and licences")
md.append("")
md.append("The grammars in this directory are VS Code's built-in grammars, from")
md.append("microsoft/vscode at commit `%s` (release 1.150.0, MIT)," % commit)
md.append("minified by `scripts/grammars.py`. VS Code takes many of them from other")
md.append("projects; each is listed below with the project it comes from (VS Code's")
md.append("`cgmanifest.json`), and then those projects' licence notices, as VS Code's")
md.append("`ThirdPartyNotices.txt` gives them. Grammars without an upstream project")
md.append("are VS Code's own.")
md.append("")
md.append("`configurations/` holds the languages' `language-configuration.json`")
md.append("files from the same commit (VS Code's own, MIT), minified.")
md.append("")
md.append("| Grammar | VS Code extension | Upstream | Licence |")
md.append("|---|---|---|---|")
used_urls = []
for s in sorted(grammars):
    if not features[s]:
        continue
    g = grammars[s]
    regs = manifests.get(g["ext"], [])
    ups, lics = [], []
    for r in regs:
        git = r.get("component", {}).get("git") or {}
        url = git.get("repositoryUrl") or r.get("component", {}).get("other", {}).get("downloadUrl") or ""
        if not url:
            continue
        ups.append("%s (`%s`)" % (url, (git.get("commitHash") or "")[:7]) if git else url)
        lic = r.get("license")
        lics.append(lic if isinstance(lic, str) else (lic or {}).get("type", "") if isinstance(lic, dict) else "")
        key = url.rstrip("/").lower().removesuffix(".git")
        if key not in used_urls:
            used_urls.append(key)
    md.append("| `%s` | %s | %s | %s |" % (s, g["ext"], "<br>".join(ups) or "VS Code", ", ".join(l or "see notice" for l in lics) or "MIT (VS Code)"))
md.append("")
md.append("## Notices")
missing = []
for key in used_urls:
    sec = by_url.get(key)
    if not sec:
        missing.append(key)
        continue
    md.append("")
    md.append("```text")
    md.append(sec)
    md.append("```")
open(os.path.join(OUT_DIR, "NOTICES.md"), "w", encoding="utf-8").write("\n".join(md) + "\n")

# Cargo features.
lang_features = sorted({"lang-" + lid for lid, s in grammar_of.items() if s in grammars})
print("# features (%d grammars, %d bytes; unused grammars: %s; notices missing: %s)" % (sum(1 for s in grammars if features[s]), total, unused, missing), file=sys.stderr)
print("# forgo_lib_languages:")
print("languages = [")
for f in lang_features:
    print('    "%s",' % f)
print("]")
for f in lang_features:
    print('%s = []' % f)
print("# forgo_lib_syntax_highlight:")
for f in lang_features:
    print('%s = ["forgo_lib_languages/%s"]' % (f, f))
