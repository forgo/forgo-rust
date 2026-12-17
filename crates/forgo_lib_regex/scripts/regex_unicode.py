#!/usr/bin/env python3
"""Generate src/regex/unicode.rs: the Unicode data the regex engine needs,
as Oniguruma 6.9.8 (the version vscode-oniguruma bundles) defines it:
Unicode 14.0.0.

- Properties for `\\p{...}` and POSIX brackets: general categories (and
  their groups), scripts, blocks (`In_...`), the binary properties of
  PropList.txt and DerivedCoreProperties.txt, and the POSIX classes as
  Oniguruma's make_unicode_property_data.py builds them.
- Simple case folding (CaseFolding.txt, statuses C and S), and the groups
  of characters that fold together.

Usage:
  curl -fsSLO https://www.unicode.org/Public/14.0.0/ucd/UCD.zip && unzip UCD.zip -d ucd
  python3 -I scripts/regex_unicode.py ucd > src/regex/unicode.rs
"""
import collections
import hashlib
import os
import sys

UCD = sys.argv[1]
FILES = [
    "UnicodeData.txt",
    "PropList.txt",
    "DerivedCoreProperties.txt",
    "Scripts.txt",
    "Blocks.txt",
    "CaseFolding.txt",
    "PropertyValueAliases.txt",
    "PropertyAliases.txt",
    "emoji/emoji-data.txt",
]


def read(name):
    return open(os.path.join(UCD, name), encoding="utf-8").read()


def lines(name):
    for line in read(name).splitlines():
        line = line.split("#", 1)[0].strip()
        if line:
            yield [p.strip() for p in line.split(";")]


def cp_range(s):
    if ".." in s:
        a, b = s.split("..")
        return int(a, 16), int(b, 16)
    return int(s, 16), int(s, 16)


def normalize(ranges):
    ranges = sorted(ranges)
    out = []
    for a, b in ranges:
        if out and a <= out[-1][1] + 1:
            out[-1] = (out[-1][0], max(out[-1][1], b))
        else:
            out.append((a, b))
    return out


def invert(ranges):
    out = []
    prev = 0
    for a, b in normalize(ranges):
        if a > prev:
            out.append((prev, a - 1))
        prev = b + 1
    if prev <= 0x10FFFF:
        out.append((prev, 0x10FFFF))
    return out


def subtract(a, b):
    return intersect(a, invert(b))


def intersect(a, b):
    a, b = normalize(a), normalize(b)
    out = []
    i = j = 0
    while i < len(a) and j < len(b):
        lo = max(a[i][0], b[j][0])
        hi = min(a[i][1], b[j][1])
        if lo <= hi:
            out.append((lo, hi))
        if a[i][1] < b[j][1]:
            i += 1
        else:
            j += 1
    return out


props = collections.defaultdict(list)

# General categories, from UnicodeData.txt (ranges given as First/Last).
first = None
assigned = []
for f in lines("UnicodeData.txt"):
    cp, name, gc = int(f[0], 16), f[1], f[2]
    if name.endswith(", First>"):
        first = cp
        continue
    lo = first if name.endswith(", Last>") else cp
    first = None
    props[gc].append((lo, cp))
    assigned.append((lo, cp))
assigned = normalize(assigned)
props["Cn"] = invert(assigned)
for group, members in {
    "L": ["Lu", "Ll", "Lt", "Lm", "Lo"],
    "LC": ["Lu", "Ll", "Lt"],
    "M": ["Mn", "Mc", "Me"],
    "N": ["Nd", "Nl", "No"],
    "P": ["Pc", "Pd", "Ps", "Pe", "Pi", "Pf", "Po"],
    "S": ["Sm", "Sc", "Sk", "So"],
    "Z": ["Zs", "Zl", "Zp"],
    "C": ["Cc", "Cf", "Cs", "Co", "Cn"],
}.items():
    props[group] = [r for m in members for r in props[m]]

binary = []
for name in ["PropList.txt", "DerivedCoreProperties.txt", "emoji/emoji-data.txt"]:
    for f in lines(name):
        if len(f) != 2:  # InCB has a value: not a binary property
            continue
        props[f[1]].append(cp_range(f[0]))
        if f[1] not in binary:
            binary.append(f[1])

scripts = []
for f in lines("Scripts.txt"):
    props[f[1]].append(cp_range(f[0]))
    if f[1] not in scripts:
        scripts.append(f[1])

blocks = []
for f in lines("Blocks.txt"):
    name = "In_" + f[1].replace(" ", "_").replace("-", "_")
    props[name].append(cp_range(f[0]))
    blocks.append(name)
props["In_No_Block"] = invert([r for b in blocks for r in props[b]])
blocks.append("In_No_Block")

for k in list(props):
    props[k] = normalize(props[k])

# Oniguruma's primitive and POSIX properties (make_unicode_property_data.py).
props["Any"] = [(0, 0x10FFFF)]
props["Assigned"] = assigned
props["ASCII"] = [(0, 0x7F)]
props["NEWLINE"] = [(0x0A, 0x0A)]
props["Alpha"] = props["Alphabetic"]
props["Upper"] = props["Uppercase"]
props["Lower"] = props["Lowercase"]
# Punctuation only (6.9.9 added the symbols to `[[:punct:]]`).
props["Punct"] = props["P"]
props["Digit"] = props["Nd"]
props["XDigit"] = [(0x30, 0x39), (0x41, 0x46), (0x61, 0x66)]
props["Alnum"] = normalize(props["Alphabetic"] + props["Nd"])
props["Space"] = props["White_Space"]
props["Blank"] = normalize([(0x09, 0x09)] + props["Zs"])
props["Cntrl"] = props["Cc"]
props["Word"] = normalize(props["Alphabetic"] + props["M"] + props["Nd"] + props["Pc"])
graph = subtract([(0, 0x10FFFF)], props["White_Space"])
graph = subtract(graph, props["Cc"])
graph = subtract(graph, props["Cs"])
graph = subtract(graph, props["Cn"])
props["Graph"] = normalize(graph)
props["Print"] = normalize(graph + props["Zs"])

# Names: a property's own, and its aliases (general categories and scripts
# by long and short name, binary properties by short name).
names = {}


def key(name):
    return name.lower().replace(" ", "").replace("-", "").replace("_", "")


def name(alias, prop):
    k = key(alias)
    if k in names and names[k] != prop:
        # Two names for the same ranges (`cntrl`: Cntrl and Cc) are fine.
        if props[names[k]] != props[prop]:
            raise SystemExit("alias %s for %s and %s" % (alias, names[k], prop))
        return
    names[k] = prop


for p in props:
    name(p, p)
for f in lines("PropertyValueAliases.txt"):
    if f[0] == "gc" and f[1] in props:
        for alias in f[2:]:
            name(alias, f[1])
    if f[0] == "sc" and f[2] in props:
        for alias in [f[1]] + f[3:]:
            name(alias, f[2])
for f in lines("PropertyAliases.txt"):
    if f[1] in binary:
        name(f[0], f[1])

# Case folding: simple (C and S), and full (C and F) where it differs.
fold = {}
full = {}
for f in lines("CaseFolding.txt"):
    if f[1] in ("C", "S"):
        fold[int(f[0], 16)] = int(f[2], 16)
    if f[1] == "F":
        full[int(f[0], 16)] = [int(x, 16) for x in f[2].split()]
groups = collections.defaultdict(set)
for a, b in fold.items():
    groups[b].add(a)
    groups[b].add(b)

# Output.
digest = hashlib.sha256()
for f in FILES:
    digest.update(read(f).encode())

order = sorted(props)
index = {p: i for i, p in enumerate(order)}
offsets = []
flat = []
for p in order:
    offsets.append((len(flat), len(props[p])))
    flat.extend(props[p])

print("//! Unicode 14.0.0 data for the regex engine, as Oniguruma 6.9.8 defines")
print("//! it. Generated by `scripts/regex_unicode.py` from the UCD (sha256 of")
print("//! its files: %s); don't edit." % digest.hexdigest())
print()
print("/// Every property's ranges, one after another.")
print("#[rustfmt::skip]")
print("pub(crate) static RANGES: [(u32, u32); %d] = [" % len(flat))
for i in range(0, len(flat), 4):
    print("    " + " ".join("(0x%x, 0x%x)," % r for r in flat[i:i + 4]))
print("];")
print()
print("/// Each property's ranges in `RANGES`: (start, count).")
print("#[rustfmt::skip]")
print("pub(crate) static PROPERTIES: [(u32, u32); %d] = [" % len(order))
for p, (s, n) in zip(order, offsets):
    print("    (%d, %d), // %s" % (s, n, p))
print("];")
print()
print("/// Property names (lowercase, without spaces, `-` or `_`), sorted, with")
print("/// their index in `PROPERTIES`.")
print("#[rustfmt::skip]")
print("pub(crate) static NAMES: [(&str, u16); %d] = [" % len(names))
for k in sorted(names):
    print('    ("%s", %d),' % (k, index[names[k]]))
print("];")
print()
print("/// The properties the engine names itself.")
for p in ["Alnum", "Alpha", "Blank", "Cntrl", "Digit", "Graph", "Lower", "Print", "Punct",
          "Space", "Upper", "XDigit", "Word", "ASCII", "Any"]:
    print("pub(crate) const %s: usize = %d;" % (p.upper(), index[p]))
print()
print("/// Simple case folding: (character, what it folds to), sorted.")
print("#[rustfmt::skip]")
print("pub(crate) static FOLD: [(u32, u32); %d] = [" % len(fold))
items = sorted(fold.items())
for i in range(0, len(items), 4):
    print("    " + " ".join("(0x%x, 0x%x)," % r for r in items[i:i + 4]))
print("];")
print()
print("/// Full case folding where it differs from simple: (character, what")
print("/// it folds to, padded with 0), sorted.")
print("#[rustfmt::skip]")
print("pub(crate) static FOLD_FULL: [(u32, [u32; 3]); %d] = [" % len(full))
for c, seq in sorted(full.items()):
    seq = seq + [0] * (3 - len(seq))
    print("    (0x%x, [0x%x, 0x%x, 0x%x])," % (c, *seq))
print("];")
print()
members = []
group_index = []
for target in sorted(groups):
    group_index.append((target, len(members), len(groups[target])))
    members.extend(sorted(groups[target]))
print("/// The characters that fold to each folded character (itself included):")
print("/// (folded, start in `FOLD_MEMBERS`, count), sorted.")
print("#[rustfmt::skip]")
print("pub(crate) static FOLD_GROUPS: [(u32, u16, u8); %d] = [" % len(group_index))
for i in range(0, len(group_index), 4):
    print("    " + " ".join("(0x%x, %d, %d)," % g for g in group_index[i:i + 4]))
print("];")
print()
print("#[rustfmt::skip]")
print("pub(crate) static FOLD_MEMBERS: [u32; %d] = [" % len(members))
for i in range(0, len(members), 8):
    print("    " + " ".join("0x%x," % m for m in members[i:i + 8]))
print("];")
