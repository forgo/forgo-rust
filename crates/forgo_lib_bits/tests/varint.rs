//! LEB128 against the definition: seven bits a byte, lowest first.

use forgo_lib_bits::varint;
use forgo_lib_rand::{Rng, Xoshiro256};

/// The encoding, written out from the definition.
fn reference(mut v: u64) -> Vec<u8> {
    let mut out = Vec::new();
    loop {
        let low = (v % 128) as u8;
        v /= 128;
        if v == 0 {
            out.push(low);
            return out;
        }
        out.push(low + 128);
    }
}

fn edges() -> Vec<u64> {
    let mut out = vec![0, 1, u64::MAX];
    for k in 1..64 {
        let p = 1u64 << k;
        out.extend([p - 1, p, p + 1]);
    }
    let mut rng = Xoshiro256::seed(4);
    out.extend((0..100_000).map(|_| rng.next_u64() >> rng.below(64)));
    out
}

#[test]
fn numbers_round_trip_as_the_definition_says() {
    for v in edges() {
        let mut out = vec![0xee];
        varint::push(&mut out, v);
        assert_eq!(out[1..], reference(v), "{v}");
        assert_eq!(varint::len(v), out.len() - 1, "{v}");
        assert_eq!(varint::read(&out[1..]), Some((v, out.len() - 1)), "{v}");
        out.push(0x55);
        assert_eq!(
            varint::read(&out[1..]),
            Some((v, out.len() - 2)),
            "{v} then more"
        );
    }
    assert_eq!(varint::len(u64::MAX), varint::MAX_LEN);
}

#[test]
fn bad_numbers_are_rejected() {
    assert_eq!(varint::read(&[]), None);
    assert_eq!(varint::read(&[0x80]), None);
    assert_eq!(varint::read(&[0xff; 9]), None);
    // Ten bytes: the last may only add bit 63.
    let mut max = vec![0xff; 9];
    max.push(0x01);
    assert_eq!(varint::read(&max), Some((u64::MAX, 10)));
    max[9] = 0x02;
    assert_eq!(varint::read(&max), None);
    max[9] = 0x81;
    assert_eq!(varint::read(&max), None);
    assert_eq!(varint::read(&[0xff; 11]), None);
    // A longer form of a number is read as that number.
    assert_eq!(varint::read(&[0x80, 0x00]), Some((0, 2)));
}
