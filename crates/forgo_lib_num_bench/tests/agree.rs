//! forgo_lib_num against ryu, zmij, lexical-core and itoa: the same
//! digits, the same bits, the same text.

use forgo_lib_num::{integer, parse_f64, write_f64, write_u64};
use forgo_lib_num_bench::{floats, integers};

/// The significant digits of a float's text, without sign, point,
/// exponent or the zeros around them.
fn digits(text: &str) -> String {
    let mantissa = text.split(['e', 'E']).next().unwrap_or(text);
    let d: String = mantissa.chars().filter(char::is_ascii_digit).collect();
    d.trim_start_matches('0').trim_end_matches('0').to_string()
}

/// Whether `a` and `b`, two texts of the same length, are the two
/// candidates of an exact tie: equally far from `x`. (Their last digits
/// differ by one; std's `{:?}`, which forgo_lib_num matches, rounds a tie
/// up, ryu and zmij to even.)
fn tie(a: &str, b: &str, x: f64) -> bool {
    // Exactly: x is a multiple of a power of two; the candidates are
    // decimals. Compare at a scale where all three are integers.
    let exact = |t: &str| -> (i128, i32) {
        let (m, e) = t.split_once(['e', 'E']).unwrap_or((t, "0"));
        let e: i32 = e.parse().unwrap();
        let (whole, frac) = m.split_once('.').unwrap_or((m, ""));
        let d: i128 = format!("{whole}{frac}").parse().unwrap();
        (d, e - frac.len() as i32)
    };
    let ((da, ea), (db, eb)) = (
        exact(a.trim_start_matches('-')),
        exact(b.trim_start_matches('-')),
    );
    // Halfway between the two, written with one digit more.
    if ea != eb || (da - db).abs() != 1 {
        return false;
    }
    let mid = format!("{}5e{}", da.min(db), ea - 1);
    mid.parse::<f64>().unwrap() == x.abs()
}

#[test]
fn shortest_digits_are_ryus_and_zmijs() {
    let mut ryu = ryu::Buffer::new();
    let mut zmij = zmij::Buffer::new();
    let mut ours = String::new();
    let mut ties = 0;
    for x in floats(300_000, 1) {
        ours.clear();
        write_f64(x, &mut ours);
        assert_eq!(ours.parse::<f64>().unwrap().to_bits(), x.to_bits(), "{x:?}");
        for theirs in [
            ryu.format_finite(x).to_string(),
            zmij.format_finite(x).to_string(),
        ] {
            assert_eq!(
                theirs.parse::<f64>().unwrap().to_bits(),
                x.to_bits(),
                "{theirs}"
            );
            let (a, b) = (digits(&ours), digits(&theirs));
            if a != b {
                assert_eq!(a.len(), b.len(), "{x:?}: {ours} against {theirs}");
                assert!(
                    tie(&ours, &theirs, x),
                    "{x:?}: {ours} against {theirs}, not a tie"
                );
                ties += 1;
            }
        }
    }
    // Ties happen only for floats with a fraction of an exact .5 at the
    // 17th digit: rare.
    println!("{ties} exact ties of 600,000 comparisons");
    assert!(ties < 300, "{ties} ties");
}

#[test]
fn parsing_gives_lexical_cores_bits() {
    let mut buf = [0u8; lexical_core::BUFFER_SIZE];
    for x in floats(300_000, 2) {
        for text in [format!("{x:?}"), format!("{x:e}"), format!("{x:.25e}")] {
            let theirs = lexical_core::parse::<f64>(text.as_bytes()).unwrap();
            assert_eq!(
                parse_f64(&text).map(f64::to_bits),
                Some(theirs.to_bits()),
                "{text}"
            );
        }
        // lexical-core's own spelling reads back too.
        let written = lexical_core::write(x, &mut buf);
        let text = std::str::from_utf8(written).unwrap();
        assert_eq!(
            parse_f64(text).map(f64::to_bits),
            Some(x.to_bits()),
            "{text}"
        );
    }
}

#[test]
fn integers_are_itoas() {
    let mut itoa = itoa::Buffer::new();
    let mut ours = String::new();
    for n in integers(300_000, 3) {
        ours.clear();
        write_u64(n, &mut ours);
        assert_eq!(ours, itoa.format(n));
        assert_eq!(integer(ours.as_bytes()), Some((false, n)));
        assert_eq!(lexical_core::parse::<u64>(ours.as_bytes()).unwrap(), n);
    }
}
