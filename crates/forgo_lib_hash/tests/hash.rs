//! Each hasher against its definition written out, published vectors,
//! the spread of its bits, and the index against std's `HashMap`.

use forgo_lib_hash::{Fnv1a, Fx, Identity, KeyIndex, Seed, Spread, fnv1a, index, splitmix64};
use forgo_lib_rand::{Rng, SplitMix64, Xoshiro256};
use std::collections::HashMap;
use std::hash::{BuildHasher, Hasher};

fn random_bytes(rng: &mut Xoshiro256, max: u64) -> Vec<u8> {
    (0..rng.below(max)).map(|_| rng.byte()).collect()
}

#[test]
fn fnv1a_matches_the_published_vectors() {
    // From the FNV specification's test suite (draft-eastlake-fnv).
    for (input, want) in [
        (&b""[..], 0xcbf2_9ce4_8422_2325),
        (b"a", 0xaf63_dc4c_8601_ec8c),
        (b"foobar", 0x8594_4171_f739_67e8),
    ] {
        assert_eq!(fnv1a(input), want, "{input:?}");
        let mut h = Fnv1a::default();
        h.write(input);
        assert_eq!(h.finish(), want);
    }
    const AT_COMPILE_TIME: u64 = fnv1a(b"a");
    assert_eq!(AT_COMPILE_TIME, 0xaf63_dc4c_8601_ec8c);
}

#[test]
fn splitmix64_is_splitmix64s_output() {
    // The generator adds 2^64/φ, then finalizes.
    for seed in [0, 1, 42, u64::MAX] {
        let mut g = SplitMix64(seed);
        let mut state = seed;
        for _ in 0..1000 {
            state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
            assert_eq!(g.next_u64(), splitmix64(state));
        }
    }
}

/// The last 0 to 7 bytes as one word, as the definition says: 4 to 7
/// bytes as their first four and last four (overlapping), little-endian;
/// 1 to 3 as the first, middle and last byte.
fn tail_reference(rest: &[u8]) -> u64 {
    let n = rest.len();
    let le = |b: &[u8]| b.iter().rev().fold(0u64, |w, &x| w << 8 | u64::from(x));
    match n {
        0 => 0,
        1..=3 => le(&[rest[0], rest[n / 2], rest[n - 1]]),
        _ => le(&rest[..4]) | le(&rest[n - 4..]) << 32,
    }
}

/// Fx as its definition says: each eight bytes a word (little-endian),
/// then the rest as one word; each word rotated in, xored, multiplied.
fn fx_reference(bytes: &[u8]) -> u64 {
    let mut h = 0u64;
    let full = bytes.len() / 8 * 8;
    let mut words: Vec<u64> = bytes[..full]
        .chunks(8)
        .map(|c| u64::from_le_bytes(c.try_into().unwrap()))
        .collect();
    if full < bytes.len() {
        words.push(tail_reference(&bytes[full..]));
    }
    for w in words {
        h = (h.rotate_left(5) ^ w).wrapping_mul(0x517c_c1b7_2722_0a95);
    }
    h
}

/// The seeded hash as its definition says: a key of up to 16 bytes as
/// two words (its first and last eight, or its tail and zero); a longer
/// one 16 bytes a step, then its last 16; each pair folded (a 128-bit
/// product, its halves xored) with the state in both factors, then the
/// length folded in with a constant.
fn seeded_reference(seed: u64, bytes: &[u8]) -> u64 {
    let (k2, k3) = (0x6a09_e667_f3bc_c909u64, 0xbb67_ae85_84ca_a73bu64);
    let fold = |x: u64, k: u64| {
        let p = u128::from(x) * u128::from(k);
        (p as u64) ^ ((p >> 64) as u64)
    };
    let le = |b: &[u8]| u64::from_le_bytes(b.try_into().unwrap());
    let s = seed | 1;
    let n = bytes.len();
    let mut h = s;
    let (a, b) = match n {
        0..=7 => (tail_reference(bytes), 0),
        8..=16 => (le(&bytes[..8]), le(&bytes[n - 8..])),
        _ => {
            let mut i = 0;
            while n - i > 16 {
                h = fold(
                    le(&bytes[i..i + 8]) ^ h,
                    le(&bytes[i + 8..i + 16]) ^ h.rotate_left(32) ^ k2,
                );
                i += 16;
            }
            (le(&bytes[n - 16..n - 8]), le(&bytes[n - 8..]))
        }
    };
    fold(fold(a ^ h, b ^ h.rotate_left(32) ^ k2) ^ n as u64, k3)
}

#[test]
fn hashers_follow_their_definitions() {
    let mut rng = Xoshiro256::seed(1);
    for _ in 0..20_000 {
        let bytes = random_bytes(&mut rng, 70);
        let mut fx = Fx::default();
        fx.write(&bytes);
        assert_eq!(fx.finish(), fx_reference(&bytes), "{bytes:?}");

        let seed = rng.next_u64();
        let want = seeded_reference(seed, &bytes);
        assert_eq!(Seed::new(seed).hash(&bytes), want);
        // One write through the Hasher is the same hash.
        let mut keyed = Seed::new(seed).build_hasher();
        keyed.write(&bytes);
        assert_eq!(keyed.finish(), want);
    }
    // Integers are one word each.
    let n = rng.next_u64();
    let (mut a, mut b) = (Fx::default(), Fx::default());
    a.write_u64(n);
    b.write_u32(n as u32);
    assert_eq!(a.finish(), (n).wrapping_mul(0x517c_c1b7_2722_0a95));
    assert_eq!(
        b.finish(),
        u64::from(n as u32).wrapping_mul(0x517c_c1b7_2722_0a95)
    );
    let mut id = Identity::default();
    id.write_u64(n);
    assert_eq!(id.finish(), n);
    let mut spread = Spread::default();
    spread.write_u64(n);
    assert_eq!(spread.finish(), n.wrapping_mul(0x9e37_79b9_7f4a_7c15));
}

/// Keys into 2^bits buckets by the hash's low or top bits: chi-square
/// within 6 standard deviations of what random hashes give (its mean is
/// the number of buckets less one, its deviation the square root of
/// twice that).
fn spread_ok(hashes: &[u64], bits: u32, top: bool) -> bool {
    let mut buckets = vec![0u32; 1 << bits];
    for &h in hashes {
        let b = if top {
            h >> (64 - bits)
        } else {
            h & ((1 << bits) - 1)
        };
        buckets[b as usize] += 1;
    }
    let mean = hashes.len() as f64 / buckets.len() as f64;
    let chi: f64 = buckets
        .iter()
        .map(|&c| (f64::from(c) - mean).powi(2) / mean)
        .sum();
    let df = (buckets.len() - 1) as f64;
    println!("{bits} bits, top {top}: chi-square {chi:.0}, expected {df:.0}");
    chi < df + 6.0 * (2.0 * df).sqrt()
}

#[test]
fn keys_spread_across_buckets() {
    // Keys like real ones: names with counters, which differ in a byte.
    let keys: Vec<String> = (0..65_536).map(|i| format!("key-{i}")).collect();
    let seed = Seed::new(0x1234_5678);
    let seeded: Vec<u64> = keys.iter().map(|k| seed.hash(k.as_bytes())).collect();
    let fnv: Vec<u64> = keys.iter().map(|k| fnv1a(k.as_bytes())).collect();
    for bits in [8, 12] {
        assert!(spread_ok(&seeded, bits, false), "seeded, low {bits} bits");
        assert!(spread_ok(&seeded, bits, true), "seeded, top {bits} bits");
        assert!(spread_ok(&fnv, bits, false), "fnv, low {bits} bits");
    }
    // Counters through Spread, by HashMap's top bits.
    let counters: Vec<u64> = (0..65_536u64)
        .map(|n| {
            let mut h = Spread::default();
            h.write_u64(n);
            h.finish()
        })
        .collect();
    assert!(spread_ok(&counters, 12, true));
}

#[test]
fn no_key_word_zeroes_the_hash_for_every_seed() {
    // Keys that put the constants into either word, or zeros: under two
    // seeds, they must not collide together.
    let consts = [
        0u64,
        0x9e37_79b9_7f4a_7c15,
        0x6a09_e667_f3bc_c909,
        0xbb67_ae85_84ca_a73b,
    ];
    for &c in &consts {
        for second in [true, false] {
            let keys: Vec<[u8; 16]> = (0..4096u64)
                .map(|a| {
                    let mut k = [0u8; 16];
                    let (x, y) = if second { (a, c) } else { (c, a) };
                    k[..8].copy_from_slice(&x.to_le_bytes());
                    k[8..].copy_from_slice(&y.to_le_bytes());
                    k
                })
                .collect();
            for seed in [Seed::new(3), Seed::new(0x1234_5678_9abc)] {
                let mut hashes: Vec<u64> = keys.iter().map(|k| seed.hash(k)).collect();
                hashes.sort_unstable();
                hashes.dedup();
                assert_eq!(hashes.len(), keys.len(), "{c:#x}, second word {second}");
            }
        }
    }
}

#[test]
fn seeds_give_independent_buckets() {
    // Keys that share a bucket under one seed are spread under another.
    let a = Seed::new(1);
    let b = Seed::new(0xdead_beef);
    let keys: Vec<String> = (0..200_000).map(|i| format!("{i:x}")).collect();
    let bucket = |s: Seed, k: &String| s.hash(k.as_bytes()) & 1023;
    let together: Vec<&String> = keys.iter().filter(|k| bucket(a, k) == 0).collect();
    assert!(together.len() > 100);
    let hashes: Vec<u64> = together.iter().map(|k| b.hash(k.as_bytes())).collect();
    assert!(spread_ok(&hashes, 4, false));
}

#[test]
#[cfg(feature = "std")]
fn the_random_seed_is_the_same_all_process_long() {
    assert_eq!(Seed::random(), Seed::random());
    assert_eq!(Seed::random().key() & 1, 1);
    let mut map: forgo_lib_hash::SeededHashMap<&str, u32> = Default::default();
    map.insert("a", 1);
    assert_eq!(map.get("a"), Some(&1));
}

/// The index against `HashMap`, with good hashes and with hashes that
/// collide (every key in a few slots), so every probe path is taken.
#[test]
fn key_index_finds_what_a_hashmap_finds() {
    let mut rng = Xoshiro256::seed(2);
    for collide in [0u64, 4, 1] {
        let hash = |k: &[u8]| {
            let h = Seed::new(9).hash(k);
            if collide == 0 { h } else { h % collide }
        };
        let mut keys: Vec<Vec<u8>> = Vec::new();
        let mut index = KeyIndex::new();
        let mut want: HashMap<Vec<u8>, u32> = HashMap::new();
        for _ in 0..3000 {
            let key = random_bytes(&mut rng, 4);
            let found = index.find(hash(&key), |e| keys[e as usize] == key);
            assert_eq!(found, want.get(&key).copied(), "{key:?}");
            if found.is_none() {
                keys.push(key.clone());
                let n = keys.len() as u32 - 1;
                index.insert(hash(&key), n, |e| hash(&keys[e as usize]));
                want.insert(key, n);
            }
        }
        assert_eq!(index.len(), want.len());
        for (key, &n) in &want {
            assert_eq!(index.find(hash(key), |e| keys[e as usize] == *key), Some(n));
        }
        index.clear();
        assert!(index.is_empty());
        assert_eq!(index.find(hash(b"x"), |_| true), None);
    }
}

#[test]
fn later_entries_replace_earlier_ones() {
    // As a document with a key twice reads it: the last one wins.
    let keys = ["a", "b", "a", "c", "b"];
    let mut slots = vec![0u32; 16];
    for (n, k) in keys.iter().enumerate() {
        index::place_or_replace(&mut slots, fnv1a(k.as_bytes()) % 3, n as u32, |e| {
            keys[e as usize] == *k
        });
    }
    let find = |k: &str| index::find(&slots, fnv1a(k.as_bytes()) % 3, |e| keys[e as usize] == k);
    assert_eq!(find("a"), Some(2));
    assert_eq!(find("b"), Some(4));
    assert_eq!(find("c"), Some(3));
    assert_eq!(find("d"), None);
    assert_eq!(slots.iter().filter(|&&s| s != 0).count(), 3);
}
