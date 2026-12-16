//! The built-in grammars' patterns compiled ahead (G1d), in
//! `grammars/programs/`: a grammar's patterns are read from there, not
//! parsed and compiled, the first time a scanner wants them.
//!
//! A grammar's file holds, for each pattern its scanners can ask for
//! (each of its rules' patterns, as `Source` gives them, in each form `\A`
//! and `\G` take), the first half of its key ([`store::key`] of the source)
//! and where its program is, sorted by key; then, compressed
//! ([`store::compress`]), the character sets its programs share
//! ([`store::encode_sets`], after its length) and the programs: the second
//! half of each one's key, its length and its bytes ([`store::encode`]).
//! A file is only decompressed once a pattern is found in it. The test `write_stored_programs` writes the
//! files; `stored_programs_are_current` fails when one isn't what the
//! compiler now makes, as after a change to it.

#[cfg(test)]
use super::builtin_types::BuiltinGrammar;
#[cfg(test)]
use super::raw::RawGrammar;
#[cfg(test)]
use super::rule::Source;
use crate::regex::{CharSet, Regex, store};
use std::collections::HashMap;
use std::sync::OnceLock;

/// The bytes of a key and an offset in a file's table.
const ENTRY: usize = 12;

/// A grammar's file: its table of keys and where their programs are, its
/// compressed rest, and that read when first wanted.
struct File {
    table: &'static [u8],
    compressed: &'static [u8],
    read: OnceLock<Option<Read>>,
}

/// A file decompressed: its sets, and its bytes.
struct Read {
    sets: Vec<CharSet>,
    bytes: Vec<u8>,
}

impl File {
    /// Where the program of key `a` (the first half) is, if the file has
    /// one: the table is sorted by key.
    fn find(&self, a: u64) -> Option<usize> {
        let entries = self.table.len() / ENTRY;
        let key = |i: usize| {
            u64::from_le_bytes(
                self.table[i * ENTRY..i * ENTRY + 8]
                    .try_into()
                    .unwrap_or_default(),
            )
        };
        let (mut lo, mut hi) = (0, entries);
        while lo < hi {
            let mid = (lo + hi) / 2;
            if key(mid) < a {
                lo = mid + 1;
            } else {
                hi = mid;
            }
        }
        (lo < entries && key(lo) == a).then(|| {
            let at = lo * ENTRY + 8;
            u32::from_le_bytes(self.table[at..at + 4].try_into().unwrap_or_default()) as usize
        })
    }

    fn read(&self) -> Option<&Read> {
        self.read
            .get_or_init(|| {
                let bytes = store::decompress(self.compressed)?;
                let (sets, _) = split(&bytes)?;
                let sets = store::decode_sets(sets)?;
                Some(Read { sets, bytes })
            })
            .as_ref()
    }
}

/// Every built-in grammar's file, and which is whose.
struct Stored {
    files: Vec<File>,
    by_scope: HashMap<&'static str, usize>,
}

fn stored() -> &'static Stored {
    static STORED: OnceLock<Stored> = OnceLock::new();
    STORED.get_or_init(|| {
        let mut s = Stored {
            files: Vec::new(),
            by_scope: HashMap::new(),
        };
        for g in super::builtin_grammars() {
            let Some((entries, rest)) = number(g.programs) else {
                continue;
            };
            let Some(table) = rest.get(..entries * ENTRY) else {
                continue;
            };
            s.by_scope.insert(g.scope, s.files.len());
            s.files.push(File {
                table,
                compressed: &rest[entries * ENTRY..],
                read: OnceLock::new(),
            });
        }
        s
    })
}

/// A number from the start of `bytes`, and the rest.
fn number(mut bytes: &[u8]) -> Option<(usize, &[u8])> {
    let mut n = 0usize;
    for shift in (0..35).step_by(7) {
        let (&x, rest) = bytes.split_first()?;
        bytes = rest;
        n |= usize::from(x & 0x7F) << shift;
        if x & 0x80 == 0 {
            return Some((n, bytes));
        }
    }
    None
}

/// A file's sets and its programs.
fn split(bytes: &[u8]) -> Option<(&[u8], &[u8])> {
    let (len, rest) = number(bytes)?;
    Some((rest.get(..len)?, rest.get(len..)?))
}

/// The stored files of the grammars with these scopes (those that have
/// one), for [`regex`].
pub(crate) fn files<'a>(scopes: impl Iterator<Item = &'a str>) -> Vec<usize> {
    let s = stored();
    let mut out: Vec<usize> = scopes
        .filter_map(|scope| s.by_scope.get(scope).copied())
        .collect();
    out.sort_unstable();
    out.dedup();
    out
}

/// The pattern `source` compiled ahead, if one of `files` has it.
pub(crate) fn regex(files: &[usize], source: &str) -> Option<Regex> {
    let s = stored();
    let key = store::key(source);
    files.iter().find_map(|&i| {
        let file = &s.files[i];
        let at = file.find(key.0)?;
        let f = file.read()?;
        let record = f.bytes.get(at..)?;
        let b = u64::from_le_bytes(record.get(..8)?.try_into().ok()?);
        if b != key.1 {
            return None;
        }
        let (len, program) = number(&record[8..])?;
        Regex::stored(source, program.get(..len)?, &f.sets)
    })
}

/// The patterns a grammar's scanners can ask for, as they ask: each rule's
/// patterns, `\z` written out, in each form `\A` and `\G` take.
#[cfg(test)]
fn sources(g: &BuiltinGrammar) -> std::collections::BTreeSet<String> {
    let mut out = std::collections::BTreeSet::new();
    let Ok(raw) = RawGrammar::from_json(g.json) else {
        return out;
    };
    for r in &raw.rules {
        for s in [&r.match_, &r.begin, &r.end, &r.while_]
            .into_iter()
            .flatten()
        {
            let source = Source::new(s);
            for (a, g) in [(false, false), (false, true), (true, false), (true, true)] {
                out.insert(source.anchored(a, g));
            }
        }
    }
    out
}

/// A number as [`number`] reads it.
#[cfg(test)]
fn push_number(out: &mut Vec<u8>, mut n: usize) {
    loop {
        let byte = (n & 0x7F) as u8;
        n >>= 7;
        if n == 0 {
            out.push(byte);
            return;
        }
        out.push(byte | 0x80);
    }
}

/// A grammar's file, as the compiler now makes it.
#[cfg(test)]
fn file(g: &BuiltinGrammar) -> Vec<u8> {
    let regexes: Vec<(String, Regex)> = sources(g)
        .into_iter()
        .filter_map(|s| Some((s.clone(), Regex::new(&s).ok()?)))
        .collect();
    // The sets, each once, in the order first met.
    let mut table: Vec<&CharSet> = Vec::new();
    let mut places: HashMap<&[(u32, u32)], usize> = HashMap::new();
    for (_, re) in &regexes {
        for set in re.sets() {
            places.entry(set.ranges()).or_insert_with(|| {
                table.push(set);
                table.len() - 1
            });
        }
    }
    let sets = store::encode_sets(&table);
    let mut body = Vec::new();
    push_number(&mut body, sets.len());
    body.extend_from_slice(&sets);
    let mut keys = Vec::new();
    for (source, re) in &regexes {
        let (a, b) = store::key(source);
        keys.push((a, body.len() as u32));
        body.extend_from_slice(&b.to_le_bytes());
        let program = re.encoded(|set| places[set.ranges()]);
        push_number(&mut body, program.len());
        body.extend_from_slice(&program);
    }
    keys.sort_unstable();
    let mut out = Vec::new();
    push_number(&mut out, keys.len());
    for (a, at) in keys {
        out.extend_from_slice(&a.to_le_bytes());
        out.extend_from_slice(&at.to_le_bytes());
    }
    out.extend_from_slice(&store::compress(&body));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn path(g: &BuiltinGrammar) -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("grammars/programs")
            .join(format!("{}.bin", g.scope))
    }

    /// Writes `grammars/programs/`: run it (with `--ignored`) after
    /// changing the compiler or the grammars.
    #[test]
    #[ignore]
    fn write_stored_programs() {
        for g in super::super::builtin_grammars() {
            std::fs::write(path(&g), file(&g)).unwrap();
        }
    }

    #[test]
    fn stored_programs_are_current() {
        let stale: Vec<&str> = super::super::builtin_grammars()
            .iter()
            .filter(|g| file(g) != g.programs)
            .map(|g| g.scope)
            .collect();
        assert!(
            stale.is_empty(),
            "stored programs not what the compiler now makes, for {stale:?}: run \
             `cargo test -p forgo_lib_syntax_highlight --lib write_stored_programs -- --ignored`"
        );
    }

    /// What's stored reads back as what compiling gives, every pattern of
    /// every grammar: the same program, groups and names.
    #[test]
    fn stored_programs_read_back() {
        let mut n = 0;
        for g in super::super::builtin_grammars() {
            for source in sources(&g) {
                let Ok(compiled) = Regex::new(&source) else {
                    continue;
                };
                let files = files(std::iter::once(g.scope));
                let stored =
                    regex(&files, &source).unwrap_or_else(|| panic!("not stored: {source}"));
                assert_eq!(stored.described(), compiled.described(), "{source}");
                n += 1;
            }
        }
        assert!(
            super::super::builtin_grammars().is_empty() || n > 5000,
            "{n}"
        );
    }
}
