//! Hashing for forgo's libraries: fast hashers for the program's own keys,
//! a keyed hash for keys from input, and the open-addressing index the
//! formats keep over their objects and tables.
//!
//! **Which hash:**
//! - **Keys from input** (a document's keys, a file's names, labels):
//!   [`Seed`], keyed at random once per process, so input can't be made
//!   to collide. [`SeededHashMap`] for maps; [`Seed::hash`] for indexes.
//!   std's `RandomState` (SipHash) where speed doesn't matter.
//! - **The program's own keys** (ids, pointers, interned names, sets of
//!   states): [`Fx`]. Counters and ids: [`Spread`]. Keys already random:
//!   [`Identity`].
//! - **Hashes that are stored or shared:** [`fnv1a`], the same in every
//!   process and on every machine.
//!
//! No dependencies, no `unsafe`, `no_std` with `alloc` (the `std`
//! feature, on by default, adds the random seed and the map types).

#![cfg_attr(not(feature = "std"), no_std)]
#![forbid(unsafe_code)]
#![warn(missing_docs)]
#![cfg_attr(docsrs, feature(doc_cfg))]

extern crate alloc;

/// The README's examples, compiled and run as doctests.
#[cfg(all(doctest, feature = "std"))]
#[doc = include_str!("../README.md")]
pub struct ReadmeDoctests;

mod hashers;

/// The last 0 to 7 bytes of a key as one word, without a copy of a
/// length known only when running: two overlapping loads, as the fastest
/// hashers read it. The same bytes always give the same word; different
/// lengths may not differ, so hashes fold the length in (or `Hash` adds
/// it).
#[inline(always)]
pub(crate) fn tail(rest: &[u8]) -> u64 {
    let n = rest.len();
    if n >= 4 {
        let lo = u32::from_le_bytes([rest[0], rest[1], rest[2], rest[3]]);
        let hi = u32::from_le_bytes([rest[n - 4], rest[n - 3], rest[n - 2], rest[n - 1]]);
        u64::from(lo) | (u64::from(hi) << 32)
    } else if n > 0 {
        u64::from(rest[0]) | (u64::from(rest[n / 2]) << 8) | (u64::from(rest[n - 1]) << 16)
    } else {
        0
    }
}
pub mod index;
mod seeded;

pub use hashers::{
    Fnv1a, Fnv1aBuild, Fx, FxBuild, Identity, IdentityBuild, Spread, SpreadBuild, fnv1a, splitmix64,
};
#[cfg(feature = "std")]
pub use hashers::{FxHashMap, FxHashSet};
pub use index::KeyIndex;
pub use seeded::{Keyed, Seed};
#[cfg(feature = "std")]
pub use seeded::{SeededHashMap, SeededHashSet};
