//! Numbers to and from decimal text, fast and exact: floats read correctly
//! rounded (Clinger's fast path, then Eisel–Lemire) and written as the
//! shortest text that reads back the same (Schubfach), and integers read
//! and written eight digits at a time. forgo's formats share it.
//!
//! ```
//! use forgo_lib_num::{parse_f64, write_f64, write_i64};
//!
//! assert_eq!(parse_f64("6.02214076e23"), Some(6.02214076e23));
//! let mut out = String::new();
//! write_f64(1e-7, &mut out);
//! out.push(' ');
//! write_i64(i64::MIN, &mut out);
//! assert_eq!(out, "1e-7 -9223372036854775808");
//! ```
//!
//! - [`parse_f64`]: any decimal number; [`parse_json_f64`] for text whose
//!   grammar is checked already; [`from_parts`] for a parser that read
//!   the digits itself.
//! - [`write_f64`] and [`write_f64_bytes`]: exactly the text of `{:?}`,
//!   several times faster.
//! - [`integer`], [`write_u64`], [`write_i64`], [`write_u128`],
//!   [`write_i128`], [`write_u64_bytes`]; the kernels under them:
//!   [`is_8digits`], [`parse_8digits`], [`read_digits`], [`eight`],
//!   [`PAIRS`].
//!
//! No dependencies outside this repository, no `unsafe`, `no_std` (with
//! `alloc`).

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]
#![warn(missing_docs)]
#![cfg_attr(docsrs, feature(doc_cfg))]

extern crate alloc;

/// The README's examples, compiled and run as doctests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
pub struct ReadmeDoctests;

mod float;
mod int;
mod pow10;
mod pow5;
mod shortest;

pub use float::{
    from_parts, integer, is_8digits, parse_8digits, parse_f64, parse_json_f64, read_digits,
    too_many_digits,
};
pub use int::{PAIRS, eight, write_i64, write_i128, write_u64, write_u64_bytes, write_u128};
pub use shortest::{write_f64, write_f64_bytes};
