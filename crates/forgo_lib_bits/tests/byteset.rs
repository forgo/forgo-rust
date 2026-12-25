//! ByteSet against a `[bool; 256]` table doing the same thing.

use forgo_lib_bits::ByteSet;
use forgo_lib_rand::{Rng, Xoshiro256};

fn random(rng: &mut Xoshiro256) -> [bool; 256] {
    let p = rng.unit();
    core::array::from_fn(|_| rng.chance(p))
}

#[test]
fn operations_match_a_table() {
    let mut rng = Xoshiro256::seed(3);
    for _ in 0..2000 {
        let (a, b) = (random(&mut rng), random(&mut rng));
        let (x, y) = (ByteSet::from_table(&a), ByteSet::from_table(&b));
        assert_eq!(x.table(), a);
        assert_eq!(x.len(), a.iter().filter(|&&t| t).count());
        assert_eq!(x.is_empty(), !a.contains(&true));
        let each = |f: &dyn Fn(bool, bool) -> bool| -> [bool; 256] {
            core::array::from_fn(|i| f(a[i], b[i]))
        };
        assert_eq!((x | y).table(), each(&|p, q| p || q));
        assert_eq!((x & y).table(), each(&|p, q| p && q));
        assert_eq!((x - y).table(), each(&|p, q| p && !q));
        assert_eq!((!x).table(), each(&|p, _| !p));
        assert_eq!(x.is_subset(&y), (0..256).all(|i| !a[i] || b[i]));
        let listed: Vec<u8> = x.iter().collect();
        let want: Vec<u8> = (0..=255).filter(|&i| a[usize::from(i)]).collect();
        assert_eq!(listed, want);
        assert_eq!(x.iter().len(), want.len());
        assert_eq!(want.iter().copied().collect::<ByteSet>(), x);
        assert_eq!(ByteSet::from_fn(|i| a[usize::from(i)]), x);
        assert_eq!(ByteSet::from_words(x.words()), x);
        let c = rng.byte();
        let mut z = x;
        z.insert(c);
        assert!(z.contains(c) && z == x.with(c));
        z.remove(c);
        assert!(!z.contains(c) && z == x.without(c));
    }
}

#[test]
fn constants_and_constructors() {
    const DIGITS: ByteSet = ByteSet::range(b'0', b'9');
    const QUOTES: ByteSet = ByteSet::of(b"\"'`");
    assert_eq!(DIGITS.len(), 10);
    assert_eq!(QUOTES.iter().collect::<Vec<_>>(), [b'"', b'\'', b'`']);
    assert_eq!(ByteSet::range(b'z', b'a'), ByteSet::EMPTY);
    assert_eq!(ByteSet::range(0, 255), ByteSet::FULL);
    assert_eq!(ByteSet::range(0, 0x7f), ByteSet::ASCII);
    assert_eq!(ByteSet::FULL.len(), 256);
    assert!(ByteSet::EMPTY.is_empty() && ByteSet::default().is_empty());
    assert_eq!(ByteSet::of(&[255]).iter().collect::<Vec<_>>(), [255]);
    for b in 0..=255 {
        assert_eq!(ByteSet::ASCII.contains(b), b.is_ascii());
    }
}

#[test]
fn debug_shows_runs() {
    let s = ByteSet::range(b'0', b'9')
        .with(b'_')
        .with(0)
        .union(ByteSet::range(0x80, 0xff));
    assert_eq!(format!("{s:?}"), "{0x00, '0'-'9', '_', 0x80-0xff}");
    assert_eq!(format!("{:?}", ByteSet::EMPTY), "{}");
    assert_eq!(format!("{:?}", ByteSet::FULL), "{0x00-0xff}");
}
