# forgo_lib_rand

Fast, reproducible pseudo-random numbers for Rust. The same seed gives the
same numbers on every machine and in every version: the streams are pinned
by tests. For tests, simulations, sampling and shuffling, not for secrets
(use [forgo_lib_crypto](../forgo_lib_crypto) for those). No dependencies,
no `unsafe`, `no_std`.

- **One trait, one required method.** Implement `Rng::next_u64` for any
  source of 64 random bits and get the rest: `below`, `index` and `range`
  (unbiased: Lemire's method, rejecting the few draws that would favour
  some values), `unit` (a float in [0, 1) from 53 bits), `chance`, `bit`,
  `byte`, `fill`, `shuffle` (Fisher–Yates), `choose`, and `normal`
  (Box–Muller, with the `std` feature, on by default). `dyn Rng` works.
- **Generators.** `Xoshiro256` (xoshiro256\*\*, the one to choose: fast,
  2²⁵⁶ − 1 period, `jump` for 2¹²⁸ independent streams), `SplitMix64`
  (also the seeder), and the classic small ones, `XorShift64`,
  `XorShift64Star` and Knuth's `Mmix` LCG, kept exact so that anything
  seeded with them reproduces.
- **`Permutation`.** A keyed permutation of `0..n`, computed one index at
  a time in O(1) memory (a Feistel network with cycle walking), for
  visiting a huge range in random order without shuffling it.

## Install

```sh
cargo add forgo_lib_rand
```

## Quick start

```rust
use forgo_lib_rand::{Permutation, Rng, Xoshiro256};

let mut rng = Xoshiro256::seed(42);

let die = rng.below(6) + 1;
assert!((1..=6).contains(&die));
let x = rng.unit();
assert!((0.0..1.0).contains(&x));

let mut cards: Vec<u32> = (0..52).collect();
rng.shuffle(&mut cards);

let mut key = [0u8; 16];
rng.fill(&mut key);

// A million indexes in random order, without a million-entry table.
let order = Permutation::new(1_000_000, &mut rng);
let first: Vec<u64> = order.iter().take(3).collect();
assert!(first.iter().all(|&i| i < 1_000_000));

// The same seed, the same numbers.
assert_eq!(Xoshiro256::seed(7).next_u64(), Xoshiro256::seed(7).next_u64());
```

## Speed

[forgo_lib_rand_bench](../forgo_lib_rand_bench) checks the generators give
rand_xoshiro's numbers, and times draws against rand, fastrand and
oorandom. `Xoshiro256` draws as fast as rand_xoshiro's. fastrand is faster:
it is wyrand, a smaller generator with weaker statistical guarantees. For
ranges near 2⁶³, rand's default method is faster than `below` because it
accepts a tiny bias; `below` is exactly uniform.

## Not yet

- 32-bit generators (xoshiro128) and `f32`.
- Weighted choice and sampling without replacement beyond `Permutation`.

## MSRV and license

Rust 1.88 or newer. MIT license.
