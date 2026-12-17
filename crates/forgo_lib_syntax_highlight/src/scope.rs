//! [`Scope`]: a TextMate scope name, interned.

use std::cmp::Ordering;
use std::collections::HashMap;
use std::fmt;
use std::hash::{Hash, Hasher};
use std::sync::{OnceLock, PoisonError, RwLock};

/// A TextMate scope name, such as `keyword.control.rust` or
/// `string.quoted.double.json`: what a piece of code is, as grammars name
/// it and themes colour it.
///
/// A name is made of atoms separated by dots, from the general to the
/// specific. A theme's rule for `keyword` colours `keyword.control.rust`
/// too, unless a rule for a longer prefix (`keyword.control`) says
/// otherwise.
///
/// Scopes are interned: each name is stored once for the life of the
/// program, so a `Scope` is a pointer, copied, compared and hashed in a
/// single step. The names a program sees come from its grammars and
/// themes, so there are a few thousand at most.
///
/// ```
/// use forgo_lib_syntax_highlight::Scope;
///
/// let keyword = Scope::new("keyword");
/// let control = Scope::new("keyword.control.rust");
/// assert!(keyword.is_prefix_of(control));
/// assert!(!Scope::new("key").is_prefix_of(control));
/// assert_eq!(control.atoms().collect::<Vec<_>>(), ["keyword", "control", "rust"]);
/// assert_eq!(control, Scope::new("keyword.control.rust"));
/// assert_eq!(control.as_str(), "keyword.control.rust");
/// ```
#[derive(Clone, Copy)]
pub struct Scope(&'static Interned);

struct Interned {
    name: &'static str,
    id: u32,
}

type Table = HashMap<&'static str, &'static Interned>;

fn table() -> &'static RwLock<Table> {
    static TABLE: OnceLock<RwLock<Table>> = OnceLock::new();
    TABLE.get_or_init(Default::default)
}

impl Scope {
    /// The scope with this name. Every call with the same name gives the
    /// same scope.
    pub fn new(name: &str) -> Scope {
        // A panic elsewhere can't leave the table half-written: inserting
        // is the last step, so a poisoned lock is still usable.
        if let Some(&i) = table()
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .get(name)
        {
            return Scope(i);
        }
        let mut t = table().write().unwrap_or_else(PoisonError::into_inner);
        if let Some(&i) = t.get(name) {
            return Scope(i);
        }
        let name: &'static str = Box::leak(name.into());
        let interned: &'static Interned = Box::leak(Box::new(Interned {
            name,
            id: t.len() as u32,
        }));
        t.insert(name, interned);
        Scope(interned)
    }

    /// The scope's number, from 0 in the order scopes were made: small,
    /// for tables of scopes.
    #[inline]
    pub(crate) fn id(self) -> u32 {
        self.0.id
    }

    /// The scope's name.
    #[inline]
    pub fn as_str(self) -> &'static str {
        self.0.name
    }

    /// The name's atoms, the parts between dots.
    pub fn atoms(self) -> std::str::Split<'static, char> {
        self.0.name.split('.')
    }

    /// Whether `other` is this scope or more specific than it, as a theme
    /// matches scopes: `keyword` is a prefix of `keyword` and of
    /// `keyword.control`, but not of `keywords`.
    pub fn is_prefix_of(self, other: Scope) -> bool {
        prefix_of(self.as_str(), other.as_str())
    }
}

/// Whether `pattern` matches `name` as a theme rule does: equal, or
/// followed by a dot.
#[inline]
pub(crate) fn prefix_of(pattern: &str, name: &str) -> bool {
    match name.strip_prefix(pattern) {
        Some(rest) => rest.is_empty() || rest.starts_with('.'),
        None => false,
    }
}

impl PartialEq for Scope {
    #[inline]
    fn eq(&self, other: &Scope) -> bool {
        std::ptr::eq(self.0, other.0)
    }
}

impl Eq for Scope {}

impl Hash for Scope {
    #[inline]
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.0.id.hash(state);
    }
}

/// By name.
impl Ord for Scope {
    fn cmp(&self, other: &Scope) -> Ordering {
        self.as_str().cmp(other.as_str())
    }
}

impl PartialOrd for Scope {
    fn partial_cmp(&self, other: &Scope) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl fmt::Debug for Scope {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Scope({:?})", self.as_str())
    }
}

impl fmt::Display for Scope {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl From<&str> for Scope {
    fn from(name: &str) -> Scope {
        Scope::new(name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interned() {
        let a = Scope::new("a.b");
        let b = Scope::new(&String::from("a.b"));
        assert_eq!(a, b);
        assert!(std::ptr::eq(a.as_str(), b.as_str()));
        assert_ne!(a, Scope::new("a.c"));
        assert!(Scope::new("a") < Scope::new("a.b"));
        assert_eq!(format!("{a} {a:?}"), "a.b Scope(\"a.b\")");
    }

    #[test]
    fn prefixes() {
        assert!(prefix_of("a", "a"));
        assert!(prefix_of("a", "a.b"));
        assert!(!prefix_of("a", "ab"));
        assert!(!prefix_of("a.b", "a"));
        assert!(prefix_of("", ".x"));
        assert!(!prefix_of("", "x"));
    }

    #[test]
    fn threads() {
        let names: Vec<String> = (0..200).map(|i| format!("t.{i}")).collect();
        let found: Vec<Vec<Scope>> = std::thread::scope(|s| {
            let handles: Vec<_> = (0..4)
                .map(|_| s.spawn(|| names.iter().map(|n| Scope::new(n)).collect::<Vec<_>>()))
                .collect();
            handles.into_iter().map(|h| h.join().unwrap()).collect()
        });
        for f in &found[1..] {
            assert_eq!(f, &found[0]);
        }
    }
}
