//! Open addressing over a list kept elsewhere: the index holds only
//! entry numbers (as `u32`s), and the caller says what an entry's key is.
//! Formats index large objects and tables this way, keeping their
//! entries in order in their own arrays.
//!
//! A table is a power of two long, a slot holds an entry's number plus
//! one (0 is empty), and probing is linear. Keep a table at most half
//! full.

use alloc::vec;
use alloc::vec::Vec;

/// The slot of the entry `is` accepts, probing from `hash`; `None` at
/// the first empty slot. `slots` must be a power of two long, with an
/// empty slot.
///
/// ```
/// use forgo_lib_hash::index;
///
/// let keys = ["a", "b", "c"];
/// let mut slots = vec![0u32; 8];
/// for (n, k) in keys.iter().enumerate() {
///     index::place(&mut slots, forgo_lib_hash::fnv1a(k.as_bytes()), n as u32);
/// }
/// let find = |k: &str| index::find(&slots, forgo_lib_hash::fnv1a(k.as_bytes()), |n| keys[n as usize] == k);
/// assert_eq!(find("b"), Some(1));
/// assert_eq!(find("z"), None);
/// ```
#[inline]
pub fn find(slots: &[u32], hash: u64, mut is: impl FnMut(u32) -> bool) -> Option<u32> {
    debug_assert!(slots.len().is_power_of_two());
    let mask = slots.len() - 1;
    let mut i = hash as usize & mask;
    loop {
        match slots[i] {
            0 => return None,
            n if is(n - 1) => return Some(n - 1),
            _ => i = (i + 1) & mask,
        }
    }
}

/// Put entry `entry` (whose key isn't there yet) in the first empty slot
/// from `hash`.
#[inline]
pub fn place(slots: &mut [u32], hash: u64, entry: u32) {
    debug_assert!(slots.len().is_power_of_two() && entry < u32::MAX);
    let mask = slots.len() - 1;
    let mut i = hash as usize & mask;
    while slots[i] != 0 {
        i = (i + 1) & mask;
    }
    slots[i] = entry + 1;
}

/// Put entry `entry` in the slot of the entry with the same key (as
/// `same` says), or the first empty one: later entries replace earlier
/// ones.
#[inline]
pub fn place_or_replace(
    slots: &mut [u32],
    hash: u64,
    entry: u32,
    mut same: impl FnMut(u32) -> bool,
) {
    debug_assert!(slots.len().is_power_of_two() && entry < u32::MAX);
    let mask = slots.len() - 1;
    let mut i = hash as usize & mask;
    loop {
        match slots[i] {
            0 => break,
            n if same(n - 1) => break,
            _ => i = (i + 1) & mask,
        }
    }
    slots[i] = entry + 1;
}

/// A table that grows itself: at most half full, doubled when it would
/// be more (rehashing what it holds through the caller's hash).
///
/// ```
/// use forgo_lib_hash::{KeyIndex, Seed};
///
/// let seed = Seed::new(7);
/// let mut names: Vec<String> = Vec::new();
/// let mut index = KeyIndex::new();
/// for name in ["ada", "grace", "edsger"] {
///     names.push(name.to_string());
///     let n = names.len() as u32 - 1;
///     index.insert(seed.hash(name.as_bytes()), n, |e| seed.hash(names[e as usize].as_bytes()));
/// }
/// let at = index.find(seed.hash(b"grace"), |e| names[e as usize] == "grace");
/// assert_eq!(at, Some(1));
/// ```
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct KeyIndex {
    slots: Vec<u32>,
    len: usize,
}

impl KeyIndex {
    /// An empty index (no allocation until the first insert).
    #[inline]
    pub const fn new() -> KeyIndex {
        KeyIndex {
            slots: Vec::new(),
            len: 0,
        }
    }

    /// How many entries it holds.
    #[inline]
    pub fn len(&self) -> usize {
        self.len
    }

    /// Whether it holds none.
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// The entry `is` accepts, probing from `hash`.
    #[inline]
    pub fn find(&self, hash: u64, is: impl FnMut(u32) -> bool) -> Option<u32> {
        if self.slots.is_empty() {
            return None;
        }
        find(&self.slots, hash, is)
    }

    /// Add entry `entry` (its key not there yet) at `hash`. When the
    /// table must grow, `rehash` gives the hash of each entry it holds.
    #[inline]
    pub fn insert(&mut self, hash: u64, entry: u32, rehash: impl FnMut(u32) -> u64) {
        if 2 * (self.len + 1) > self.slots.len() {
            self.grow(rehash);
        }
        place(&mut self.slots, hash, entry);
        self.len += 1;
    }

    #[cold]
    fn grow(&mut self, mut rehash: impl FnMut(u32) -> u64) {
        let len = (self.slots.len() * 2).max(16);
        let old = core::mem::replace(&mut self.slots, vec![0; len]);
        for n in old.into_iter().filter(|&n| n != 0) {
            place(&mut self.slots, rehash(n - 1), n - 1);
        }
    }

    /// Empty it, keeping its memory.
    #[inline]
    pub fn clear(&mut self) {
        self.slots.fill(0);
        self.len = 0;
    }
}
