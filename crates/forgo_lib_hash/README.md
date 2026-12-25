# forgo_lib_hash

Hashing for forgo's libraries:
- fast hashers for a program's own keys;
- a keyed hash for keys from input, so a hostile file can't make its keys
  collide;
- the open-addressing index the formats keep over their objects and
  tables.

[forgo_lib_json](../forgo_lib_json), [forgo_lib_toml](../forgo_lib_toml),
[forgo_lib_markdown](../forgo_lib_markdown),
[forgo_lib_regex](../forgo_lib_regex) and
[forgo_lib_syntax_highlight](../forgo_lib_syntax_highlight) use it. No
dependencies, no `unsafe`, `no_std` with `alloc`. The `std` feature, on by
default, adds the random seed and the map types.

## Which hash

| Keys | Use | Why |
|---|---|---|
| From input: a document's keys, names in a file, labels | `Seed` (`Seed::random()`, `SeededHashMap`) | Keyed at random once per process, so input can't be made to collide. |
| From input, where speed doesn't matter | std's `RandomState` | SipHash is the stronger hash. |
| The program's own: ids, pointers, interned names, sets of states | `Fx` (`FxHashMap`) | The fastest, but anyone can make keys that collide, and its low bits are weak for strings. |
| Counters | `Spread` | One multiply, which moves every bit to the top bits, where `HashMap` looks. |
| Already random (other hashes) | `Identity` | The key is its own hash. |
| Stored or shared: file formats, fingerprints | `fnv1a` | The same in every process and on every machine. |

`splitmix64` mixes a weak hash or a counter into a strong one.

## Install

```sh
cargo add forgo_lib_hash
```

## Quick start

```rust
use forgo_lib_hash::{FxHashMap, KeyIndex, Seed, SeededHashMap};

// Keys from a document: seeded.
let mut counts: SeededHashMap<String, u32> = SeededHashMap::default();
*counts.entry("name".to_string()).or_default() += 1;

// The program's own keys: Fx.
let mut by_id: FxHashMap<u32, &str> = FxHashMap::default();
by_id.insert(7, "seven");

// An index over entries kept in order elsewhere, as the formats keep
// theirs: it holds entry numbers, and the caller says what a key is.
let keys = ["version", "name", "edition"];
let seed = Seed::random();
let mut index = KeyIndex::new();
for (n, key) in keys.iter().enumerate() {
    index.insert(seed.hash(key.as_bytes()), n as u32, |e| seed.hash(keys[e as usize].as_bytes()));
}
let found = index.find(seed.hash(b"name"), |e| keys[e as usize] == "name");
assert_eq!(found, Some(1));
```

`index::find`, `index::place` and `index::place_or_replace` do the same
over a slice, for formats that keep many tables in one array.

## The seeded hash

The hash reads a key of up to 16 bytes as two words, which may overlap,
and combines them in one 128-bit multiply whose halves are xored. Longer
keys go 16 bytes per multiply. The length goes in with a last multiply.

The seed is in both factors of every multiply of key bytes. With a
constant in either factor, a key could zero it under every seed, and
all such keys would collide; `tests/hash.rs` checks that none do.

It resists collision floods from input that never sees a hash. It is not
a cryptographic hash and not a MAC.

## Speed

From [forgo_lib_hash_bench](../forgo_lib_hash_bench) (`cargo run
--release --bin quick`, one machine, a first look), in millions per
second:

| Task | forgo Seed | forgo Fx | rustc-hash 2 | foldhash | ahash | fnv | std SipHash |
|---|--:|--:|--:|--:|--:|--:|--:|
| hash a key (3–40 bytes) | 187 | 151 | 270 | 289 | 271 | 88 | 72 |
| hash a `u64` | 2,891 | 4,475 | 2,725 | 2,414 | 1,388 | 558 | 155 |
| `HashMap`: find a key | 68 | 56 | 80 | 83 | 79 | 54 | 47 |
| `HashMap`: find a counter | — | 753 | 523 | 407 | — | — | — |

The seeded hash is 2.6× std's speed on keys and about two-thirds of
foldhash's. Its mixing costs a second multiply that foldhash does without,
and in exchange its bits spread as random hashes' do (`tests/hash.rs`
checks this with chi-square). `KeyIndex` finds a key at 56 million a
second, with the keys kept elsewhere.

## Not yet

From the plan: the `room` buffer-growth rule and the other small shared
structures, in forgo_lib_collections.

## MSRV and license

Rust 1.88 or newer. MIT license.
