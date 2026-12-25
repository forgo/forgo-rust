//! The path syntax: every form, what each string means, the errors, and
//! that printing a path reads back as the same path for any keys.

use forgo_lib_data::{IntoPath, Path, Seg};
use forgo_lib_rand::{Rng, Xoshiro256};

#[test]
fn every_form() {
    let p = Path::parse(r#"a."b.c".'d e'[0][12].*.f"#).unwrap();
    assert_eq!(
        p.segments(),
        [
            Seg::key("a"),
            Seg::key("b.c"),
            Seg::key("d e"),
            Seg::Index(0),
            Seg::Index(12),
            Seg::Wildcard,
            Seg::key("f")
        ]
    );
    assert!(p.has_wildcard());
    assert_eq!(Path::parse("").unwrap(), Path::root());
    assert_eq!(
        Path::parse("  a . b  ").unwrap().segments(),
        [Seg::key("a"), Seg::key("b")]
    );
    assert_eq!(
        Path::parse("[0].name").unwrap().segments(),
        [Seg::Index(0), Seg::key("name")]
    );
    assert_eq!(
        Path::parse("list[*]").unwrap().segments(),
        [Seg::key("list"), Seg::Wildcard]
    );
    let p = Path::parse(r#""tab\there"."\u00e9"."\x41"."\U0001F600"'C:\path'"#);
    assert!(p.is_err(), "two keys need a dot between them");
    let p = Path::parse(r#""tab\there"."\u00e9"."\x41"."\U0001F600".'C:\path'"#).unwrap();
    assert_eq!(
        p.segments(),
        [
            Seg::key("tab\there"),
            Seg::key("é"),
            Seg::key("A"),
            Seg::key("😀"),
            Seg::key(r"C:\path")
        ]
    );
}

#[test]
fn errors_say_where() {
    for (text, column) in [
        ("a..b", 3),
        ("a.", 3),
        (".a", 1),
        ("a[x]", 3),
        ("a[0", 4),
        ("\"open", 1),
        ("a b", 3),
        (r#""\q""#, 2),
        (r#""\uD800""#, 2),
    ] {
        let err = Path::parse(text).unwrap_err();
        assert!(
            err.message().ends_with(&format!("at column {column}")),
            "{text}: {err}"
        );
        assert!(
            err.to_string()
                .starts_with(&format!("`{text}` isn't a path: ")),
            "{text}: {err}"
        );
    }
    assert!("a..b".parse::<Path<'static>>().is_err());
}

#[test]
fn everything_a_method_takes() {
    let want = Path::from(vec![Seg::key("a"), Seg::key("b")]);
    let owned = String::from("a.b");
    let keys = vec!["a", "b"];
    let strings = vec![String::from("a"), String::from("b")];
    let segs = vec![Seg::key("a"), Seg::key("b")];
    assert_eq!("a.b".into_path().unwrap(), want);
    assert_eq!((&owned).into_path().unwrap(), want);
    assert_eq!(owned.clone().into_path().unwrap(), want);
    assert_eq!(keys.as_slice().into_path().unwrap(), want);
    assert_eq!((&keys).into_path().unwrap(), want);
    assert_eq!(strings.as_slice().into_path().unwrap(), want);
    assert_eq!((&strings).into_path().unwrap(), want);
    assert_eq!(["a", "b"].into_path().unwrap(), want);
    assert_eq!(segs.as_slice().into_path().unwrap(), want);
    assert_eq!(segs.into_path().unwrap(), want);
    assert_eq!((&want).into_path().unwrap(), want);
    assert_eq!(3.into_path().unwrap().segments(), [Seg::Index(3)]);
    assert_eq!(
        Seg::Wildcard.into_path().unwrap().segments(),
        [Seg::Wildcard]
    );
    // Keys as they are: dots are part of the key.
    assert_eq!(["a.b"].into_path().unwrap().segments(), [Seg::key("a.b")]);
    assert!("a..b".into_path().is_err());
}

#[test]
fn building_and_taking_apart() {
    let mut p = Path::root().join("deps").join(0).join(Seg::Wildcard);
    assert_eq!(p.to_string(), "deps[0].*");
    assert_eq!(p.len(), 3);
    assert_eq!(p.pop(), Some(Seg::Wildcard));
    assert_eq!(p.parent().unwrap().to_string(), "deps");
    assert_eq!(Path::root().parent(), None);
    assert_eq!(p.last_key(), None);
    let owned: Path<'static> = Path::parse("a.b").unwrap().into_owned();
    assert_eq!(
        owned.into_iter().collect::<Vec<_>>(),
        [Seg::key("a"), Seg::key("b")]
    );
}

/// A key of characters chosen to be awkward: quotes, backslashes, dots,
/// spaces, controls, non-ASCII, nothing at all.
fn key(r: &mut Xoshiro256) -> String {
    const PIECES: &[&str] = &[
        "a", "Z", "0", "_", "-", ".", " ", "\"", "'", "\\", "\n", "\t", "\u{7f}", "\u{1}", "é",
        "😀", "[", "]", "*", "\u{b}",
    ];
    let len = r.below(6) as usize;
    (0..len)
        .map(|_| PIECES[r.below(PIECES.len() as u64) as usize])
        .collect()
}

#[test]
fn printing_reads_back() {
    let mut r = Xoshiro256::seed(5);
    for _ in 0..20_000 {
        let mut p = Path::root();
        for _ in 0..r.below(5) {
            match r.below(4) {
                0 => p.push(r.below(1000) as usize),
                1 => p.push(Seg::Wildcard),
                _ => p.push(key(&mut r)),
            }
        }
        let text = p.to_string();
        assert_eq!(
            Path::parse(&text).unwrap_or_else(|e| panic!("{text:?}: {e}")),
            p,
            "{text:?}"
        );
    }
    // Bare where it can be.
    assert_eq!(Path::from(vec![Seg::key("a-b_9")]).to_string(), "a-b_9");
    assert_eq!(
        Path::from(vec![Seg::key("a b"), Seg::key("")]).to_string(),
        r#""a b"."""#
    );
    assert_eq!(
        Path::from(vec![Seg::key("\u{1}")]).to_string(),
        r#""\u0001""#
    );
}
