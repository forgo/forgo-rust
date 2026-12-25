//! Every parser and writer against std's, bit for bit and byte for byte,
//! on random and edge inputs.

use forgo_lib_num::{
    integer, parse_f64, parse_json_f64, write_f64, write_f64_bytes, write_i64, write_i128,
    write_u64, write_u64_bytes, write_u128,
};
use forgo_lib_rand::{Rng, Xoshiro256};

/// `parse_f64` must give exactly what std gives, and reject exactly what
/// std rejects (on text without the letters of `inf` and `nan`).
fn same_as_std(text: &str) {
    let ours = parse_f64(text).map(f64::to_bits);
    let std = text.parse::<f64>().ok().map(f64::to_bits);
    assert_eq!(ours, std, "{text:?}");
}

#[test]
fn edge_forms() {
    for text in [
        "",
        "+",
        "-",
        ".",
        "+.",
        "-.",
        "e",
        "e5",
        ".e5",
        "1e",
        "1e+",
        "1e-",
        "1e+-1",
        "1.e",
        "1..2",
        "1.2.3",
        "--1",
        "+-1",
        " 1",
        "1 ",
        "1_0",
        "0x10",
        "1e1.5",
        "1E5",
        "1.",
        ".5",
        "+1.",
        "-.5",
        "+0",
        "-0",
        "-0.0",
        "0e0",
        "00",
        "007",
        "0.000",
        "1e-400",
        "1e400",
        "-1e400",
        "1e308",
        "1.7976931348623157e308",
        "1.7976931348623159e308",
        "5e-324",
        "2.4703282292062327e-324",
        "2.4703282292062328e-324",
        "2.2250738585072011e-308",
        "2.2250738585072014e-308",
        "9007199254740993",
        "9007199254740992.5",
        "1e23",
        "8.988465674311580536566680e307",
        "1e99999999999999999999",
        "1e-99999999999999999999",
        "0e99999999999999999999",
        "123456789012345678901234567890",
        "0.000000000000000000000000000001234567890123456789012345",
        "1.00000000000000011102230246251565404236316680908203125",
        "1.00000000000000011102230246251565404236316680908203124",
        "1.00000000000000011102230246251565404236316680908203126",
        "4.9406564584124654e-324",
        "2.225073858507201136057409796709131975934819546351645e-308",
    ] {
        same_as_std(text);
    }
}

#[test]
fn random_text_from_the_number_alphabet() {
    // Mostly not numbers: every way of getting the grammar wrong.
    const ALPHABET: &[u8] = b"0123456789000111999+-..eE_ x";
    let mut rng = Xoshiro256::seed(1);
    let mut text = String::new();
    for _ in 0..400_000 {
        text.clear();
        for _ in 0..rng.below(12) {
            text.push(char::from(ALPHABET[rng.index(ALPHABET.len())]));
        }
        same_as_std(&text);
    }
}

/// A random number in the grammar: digits of every length (to past what
/// `u64` holds), with and without a point, exponents of every size.
fn random_number(rng: &mut Xoshiro256, out: &mut String) {
    out.clear();
    match rng.below(3) {
        0 => out.push('-'),
        1 => out.push('+'),
        _ => {}
    }
    let digits = |rng: &mut Xoshiro256, out: &mut String, n: u64| {
        for _ in 0..n {
            out.push(char::from(b'0' + rng.below(10) as u8));
        }
    };
    let whole = [0, 1, 1, 3, 8, 16, 19, 20, 40][rng.index(9)];
    digits(rng, out, whole);
    let point = rng.bit() || whole == 0;
    if point {
        out.push('.');
        let fraction = [1, 1, 2, 5, 12, 19, 25, 60][rng.index(8)];
        digits(rng, out, fraction);
    }
    if rng.bit() {
        out.push(if rng.bit() { 'e' } else { 'E' });
        match rng.below(3) {
            0 => out.push('-'),
            1 => out.push('+'),
            _ => {}
        }
        let exponent = [1, 1, 2, 3, 3, 4, 25][rng.index(7)];
        digits(rng, out, exponent);
    }
}

#[test]
fn random_numbers() {
    let mut rng = Xoshiro256::seed(2);
    let mut text = String::new();
    for _ in 0..300_000 {
        random_number(&mut rng, &mut text);
        same_as_std(&text);
    }
}

#[test]
fn every_float_reads_back() {
    let mut rng = Xoshiro256::seed(3);
    for _ in 0..200_000 {
        let x = f64::from_bits(rng.next_u64());
        if !x.is_finite() {
            continue;
        }
        for text in [format!("{x:?}"), format!("{x:e}"), format!("{x:.30e}")] {
            same_as_std(&text);
            // The JSON parser, on what JSON allows.
            if !text.contains('+') && !text.starts_with('.') {
                assert_eq!(parse_json_f64(&text).to_bits(), x_of(&text), "{text:?}");
            }
        }
    }
}

fn x_of(text: &str) -> u64 {
    text.parse::<f64>().unwrap().to_bits()
}

#[test]
fn shortest_is_debug() {
    let mut rng = Xoshiro256::seed(4);
    let (mut text, mut bytes) = (String::new(), Vec::new());
    let check = |x: f64, text: &mut String, bytes: &mut Vec<u8>| {
        text.clear();
        bytes.clear();
        write_f64(x, text);
        write_f64_bytes(x, bytes);
        let want = format!("{x:?}");
        assert_eq!(*text, want);
        assert_eq!(bytes.as_slice(), want.as_bytes());
    };
    for x in [
        0.0,
        -0.0,
        1.0,
        0.1,
        1e15,
        1e16,
        1e-4,
        1e-5,
        f64::MAX,
        f64::MIN_POSITIVE,
        5e-324,
        f64::EPSILON,
    ] {
        check(x, &mut text, &mut bytes);
        check(-x, &mut text, &mut bytes);
    }
    for _ in 0..500_000 {
        let x = f64::from_bits(rng.next_u64());
        if x.is_finite() {
            check(x, &mut text, &mut bytes);
        }
        // Short decimals and whole numbers, where the formatting rules are.
        let short = rng.below(100_000) as f64 / [1.0, 10.0, 1e3, 1e7][rng.index(4)];
        check(short, &mut text, &mut bytes);
    }
}

#[test]
fn integers_are_to_string() {
    let mut rng = Xoshiro256::seed(5);
    let mut out = String::new();
    let mut bytes = Vec::new();
    let mut edges: Vec<u128> = vec![0, 9, 10, 99, 100, u64::MAX as u128, u128::MAX];
    for k in 0..39 {
        let p = 10u128.pow(k);
        edges.extend([p - 1, p, p + 1]);
    }
    for i in 0..edges.len() + 300_000 {
        let n: u128 = match edges.get(i) {
            Some(&n) => n,
            // Every length, not just the 39-digit ones.
            None => u128::from(rng.next_u64()) << 64 | u128::from(rng.next_u64()),
        } >> if i < edges.len() { 0 } else { rng.below(128) };
        out.clear();
        write_u128(n, &mut out);
        assert_eq!(out, n.to_string());
        let signed = n as i128;
        out.clear();
        write_i128(signed, &mut out);
        assert_eq!(out, signed.to_string());
        let small = n as u64;
        out.clear();
        write_u64(small, &mut out);
        assert_eq!(out, small.to_string());
        bytes.clear();
        write_u64_bytes(small, &mut bytes);
        assert_eq!(bytes, small.to_string().as_bytes());
        out.clear();
        write_i64(small as i64, &mut out);
        assert_eq!(out, (small as i64).to_string());
    }
    out.clear();
    write_i128(i128::MIN, &mut out);
    write_i64(i64::MIN, &mut out);
    assert_eq!(out, format!("{}{}", i128::MIN, i64::MIN));
}

#[test]
fn integers_read_as_std_reads_them() {
    const ALPHABET: &[u8] = b"0123456789999-+.";
    let mut rng = Xoshiro256::seed(6);
    let mut text = String::new();
    for _ in 0..300_000 {
        text.clear();
        for _ in 0..rng.below(23) {
            text.push(char::from(ALPHABET[rng.index(ALPHABET.len())]));
        }
        // std's grammar with no `+`: `-?[0-9]+`, magnitude within `u64`.
        let digits = text.strip_prefix('-').unwrap_or(&text);
        let want = if digits.starts_with('+') {
            None
        } else {
            digits
                .parse::<u64>()
                .ok()
                .map(|n| (text.starts_with('-'), n))
        };
        assert_eq!(integer(text.as_bytes()), want, "{text:?}");
    }
    assert_eq!(integer(b"18446744073709551615"), Some((false, u64::MAX)));
    assert_eq!(integer(b"18446744073709551616"), None);
    assert_eq!(integer(b"-00000000000000000001"), Some((true, 1)));
}
