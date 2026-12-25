//! Bits and bytes, fast: searching text eight bytes at a time, sets of
//! bytes, and variable-length numbers.
//!
//! ```
//! use forgo_lib_bits::{ByteSet, swar, varint};
//!
//! // The first quote or backslash, eight bytes at a time.
//! let x = swar::word(b"say \"hi\"", 0).unwrap();
//! assert_eq!(swar::first(swar::eq(x, b'"') | swar::eq(x, b'\\')), 4);
//!
//! // Sets of bytes, built at compile time.
//! const DIGITS: ByteSet = ByteSet::range(b'0', b'9');
//! assert!(DIGITS.contains(b'7') && !DIGITS.contains(b'x'));
//!
//! // LEB128 numbers.
//! let mut out = Vec::new();
//! varint::push(&mut out, 300);
//! assert_eq!(out, [0xac, 0x02]);
//! assert_eq!(varint::read(&out), Some((300, 2)));
//! ```
//!
//! - [`swar`]: SIMD within a register. Flags the bytes of a `u64` that
//!   equal a byte, are below a bound, are control characters, non-ASCII or
//!   UTF-8 continuations, with plain integer arithmetic; and forward and
//!   backward byte search built on them.
//! - [`ByteSet`]: a set of the 256 byte values in 32 bytes, `const`
//!   built, with set operations and iteration.
//! - [`varint`]: unsigned LEB128, read with overflow and truncation
//!   rejected.
//!
//! No dependencies, no `unsafe`, `no_std` (with `alloc`).

#![no_std]
#![forbid(unsafe_code)]
#![warn(missing_docs)]
#![cfg_attr(docsrs, feature(doc_cfg))]

extern crate alloc;

/// The README's examples, compiled and run as doctests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
pub struct ReadmeDoctests;

mod byteset;
pub mod swar;
pub mod varint;

pub use byteset::ByteSet;
