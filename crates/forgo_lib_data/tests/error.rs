//! Errors: positions (never a panic, whatever the offset), what they print,
//! and how they combine with paths and files.

use forgo_lib_data::{Error, Kind, Path, line_column};
use forgo_lib_rand::{Rng, Xoshiro256};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum K {
    Syntax,
    Path,
    Io,
    Custom,
    Type,
    NotFound,
    Duplicate,
}

impl Kind for K {
    const PATH: K = K::Path;
    const IO: K = K::Io;
    const CUSTOM: K = K::Custom;
    const TYPE: K = K::Type;
    const NOT_FOUND: K = K::NotFound;
    const DUPLICATE: K = K::Duplicate;
}

type E = Error<K>;

/// The line and column of `offset`, counted one character at a time.
fn reference(src: &str, offset: usize) -> (usize, usize) {
    let (mut line, mut column) = (1, 1);
    for (i, c) in src.char_indices() {
        if i + c.len_utf8() > offset {
            break;
        }
        if c == '\n' {
            line += 1;
            column = 1;
        } else {
            column += 1;
        }
    }
    (line, column)
}

#[test]
fn positions_at_every_offset() {
    let mut r = Xoshiro256::seed(3);
    const PIECES: &[&str] = &["a", "\n", "é", "😀", "\r\n", " ", "ü\n"];
    for _ in 0..2_000 {
        let src: String = (0..r.below(20))
            .map(|_| PIECES[r.below(PIECES.len() as u64) as usize])
            .collect();
        // Every offset, inside characters and past the end too.
        for offset in 0..src.len() + 3 {
            let want = reference(&src, offset);
            assert_eq!(line_column(&src, offset), want, "{src:?} at {offset}");
            let e = E::at(&src, offset, K::Syntax, "x");
            assert_eq!((e.line(), e.column()), (Some(want.0), Some(want.1)));
            let at = e.offset().unwrap();
            assert!(at <= src.len() && src.is_char_boundary(at) && at <= offset);
        }
    }
}

#[test]
fn what_errors_print() {
    let e = E::at("{\n  \"a\": x\n}", 9, K::Syntax, "expected a value");
    assert_eq!(e.to_string(), "expected a value at line 2, column 8");
    assert_eq!(
        e.clone().with_file("a.json").to_string(),
        "a.json:2:8: expected a value"
    );
    assert_eq!(
        E::new(K::Io, "denied").with_file("a.json").to_string(),
        "a.json: denied"
    );
    let path = Path::parse("a.b[0]").unwrap();
    assert_eq!(
        E::at_path(K::Type, &path, "expected a string").to_string(),
        "`a.b[0]`: expected a string"
    );
    assert_eq!(
        E::at_path(K::Type, &Path::root(), "expected a table").to_string(),
        "the root: expected a table"
    );
    assert_eq!(
        E::at_line(K::Syntax, 3, 4, "bad").to_string(),
        "bad at line 3, column 4"
    );
    assert_eq!(E::at_line(K::Syntax, 3, 4, "bad").offset(), None);
    let debug = format!("{:?}", e.with_file("a.json"));
    assert_eq!(
        debug,
        r#"Error { kind: Syntax, message: "expected a value", line: 2, column: 8, offset: 9, file: "a.json" }"#
    );
}

#[test]
fn positions_move_and_paths_nest() {
    // A position found first wins.
    let e = E::at("ab\ncd", 4, K::Syntax, "x").or_at("ab\ncd", 0);
    assert_eq!((e.line(), e.column()), (Some(2), Some(2)));
    assert_eq!(E::new(K::Syntax, "x").or_at("ab", 1).column(), Some(2));
    // In a larger text: the first line moves right as well as down.
    let e = E::at("a = [", 4, K::Syntax, "x").embedded_at(3, 5, 40);
    assert_eq!(
        (e.line(), e.column(), e.offset()),
        (Some(3), Some(9), Some(44))
    );
    let e = E::at("a\nb", 2, K::Syntax, "x").embedded_at(3, 5, 40);
    assert_eq!(
        (e.line(), e.column(), e.offset()),
        (Some(4), Some(1), Some(42))
    );
    let e = E::at_line(K::Syntax, 1, 2, "x").shifted((1, 10, 3));
    assert_eq!((e.line(), e.column(), e.offset()), (Some(2), Some(5), None));
    // Paths relative to a base.
    let e =
        E::at_path(K::Type, &Path::parse("c").unwrap(), "x").within(&Path::parse("a.b").unwrap());
    assert_eq!(e.path().unwrap().to_string(), "a.b.c");
    assert_eq!(
        E::new(K::Type, "x")
            .within(&Path::parse("a").unwrap())
            .path()
            .unwrap()
            .to_string(),
        "a"
    );
    assert_eq!(
        E::at_path(K::Type, &Path::root(), "x")
            .without_path()
            .path(),
        None
    );
}

#[test]
fn conversions() {
    let io = std::io::Error::new(std::io::ErrorKind::PermissionDenied, "denied");
    let e = E::from(io);
    assert_eq!((e.kind(), e.message()), (K::Io, "denied"));
    assert!(std::error::Error::source(&e).is_some());
    let e = E::from(Path::parse("a..b").unwrap_err());
    assert_eq!(e.kind(), K::Path);
    assert_eq!(E::custom(42).kind(), K::Custom);
    assert_eq!(E::custom("x"), E::custom("x"));
    assert_ne!(E::custom("x"), E::custom("y"));
}

#[cfg(feature = "serde")]
#[test]
fn serde_errors() {
    use serde_core::de::{Error as _, Unexpected};
    assert_eq!(
        E::invalid_type(Unexpected::Bool(true), &"a string").to_string(),
        "invalid type: boolean `true`, expected a string"
    );
    assert_eq!(E::missing_field("name").kind(), K::NotFound);
    assert_eq!(E::duplicate_field("name").kind(), K::Duplicate);
    assert_eq!(
        E::unknown_field("nmae", &["name", "age"]).message(),
        "unknown field `nmae`, expected `name` or `age`"
    );
    assert_eq!(
        E::unknown_variant("x", &["a", "b", "c"]).message(),
        "unknown variant `x`, expected one of `a`, `b`, `c`"
    );
    assert_eq!(
        E::unknown_field("x", &[]).message(),
        "unknown field `x`, there are no fields"
    );
    assert_eq!(
        <E as serde_core::ser::Error>::custom("no").kind(),
        K::Custom
    );
}
