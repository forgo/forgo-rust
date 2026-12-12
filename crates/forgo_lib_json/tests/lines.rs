//! JSON Lines (JSONL, NDJSON): one value per line, parsed whole (on one
//! thread or several) or read line by line; the same values and the same
//! errors every way.

use forgo_lib_json::{Document, ErrorKind, Item, Lines, ParseOptions};

fn lines(s: &str) -> Lines {
    Lines::parse(s).unwrap_or_else(|e| panic!("{s:?}: {e}"))
}

/// On many threads, with pieces of any size.
fn parallel() -> ParseOptions {
    ParseOptions::default().with_threads(4).parallel_from(0)
}

#[test]
fn one_value_per_line() {
    let l = lines("{\"a\": 1}\n[1, 2]\n\"text\"\n42\ntrue\nnull\n");
    assert_eq!(l.len(), 6);
    let types: Vec<&str> = l.iter().map(|v| v.type_name()).collect();
    assert_eq!(
        types,
        ["object", "array", "string", "number", "boolean", "null"]
    );
    assert_eq!(l.get(0).unwrap().get_as::<u8>("a").unwrap(), 1);
    assert!(l.get(6).is_none());
    assert!(l.iter().next_back().unwrap().is_null());
    assert_eq!(l.text(1), Some("[1, 2]"));
    assert_eq!(l.to_string(), l.source());
}

#[test]
fn line_breaks_blank_lines_and_a_byte_order_mark() {
    let expected = lines("1\n2\n3\n");
    for text in [
        "1\n2\n3",
        "1\r\n2\r\n3\r\n",
        "\n\n1\n\n  \t\n2\n3\n\n",
        "\u{feff}1\n2\n3\n",
        "  1  \n\t2\r\n 3 ",
    ] {
        let l = lines(text);
        assert_eq!(l, expected, "{text:?}");
        assert_eq!(
            Lines::parse_with(text, &parallel()).unwrap(),
            expected,
            "{text:?}"
        );
    }
    assert_eq!(lines("1\r\n").text(0), Some("1"));
    assert!(lines("").is_empty());
    assert!(lines("\n \n").is_empty());
    // A byte order mark only starts the text.
    assert!(Lines::parse("1\n\u{feff}2\n").is_err());
}

#[test]
fn errors_say_which_line() {
    let cases: &[(&str, usize, usize, &str)] = &[
        (
            "{\"a\": 1}\n{\"a\": 2\n{\"a\": 3}\n",
            2,
            8,
            "expected `,` or `}`, found the end of the line (the object at column 1 isn't closed)",
        ),
        (
            "1\n2 3\n",
            2,
            3,
            "expected the end of the line, found `3` (JSON Lines has one value per line)",
        ),
        (
            "[1,\n2]\n",
            1,
            4,
            "expected a value, found the end of the line",
        ),
        (
            "1\n\"two\nlines\"\n",
            2,
            5,
            "a line break in a string must be escaped (as `\\n`); is the string missing its closing quote?",
        ),
        (
            "1\n2\n{",
            3,
            2,
            "expected a key (a string), found the end of the line",
        ),
        (
            "1\n1.\n",
            2,
            3,
            "expected a digit after the decimal point, found the end of the line",
        ),
        (
            "1\n{a: 1}\n",
            2,
            2,
            "expected a key (a string), found `a` (keys are quoted: `\"a\"`)",
        ),
    ];
    for &(text, line, column, message) in cases {
        for options in [ParseOptions::default(), parallel()] {
            let err = Lines::parse_with(text, &options).unwrap_err();
            assert_eq!(err.message(), message, "{text:?}");
            assert_eq!(
                (err.line(), err.column()),
                (Some(line), Some(column)),
                "{text:?}"
            );
        }
    }
}

#[test]
fn reads_say_the_line_too() {
    let text = "{\"port\": 80}\n{\"port\": \"eighty\"}\n";
    let l = lines(text);
    let err = l.get(1).unwrap().get_as::<u16>("port").unwrap_err();
    assert_eq!(
        err.to_string(),
        "`port`: expected an integer, found a string at line 2, column 10"
    );
    // The same from the reader, whose line has a document of its own.
    let docs: Vec<Document> = Lines::reader(text.as_bytes()).map(Result::unwrap).collect();
    let err = docs[1].get_as::<u16>("port").unwrap_err();
    assert_eq!(
        err.to_string(),
        "`port`: expected an integer, found a string at line 2, column 10"
    );
    assert_eq!(err.offset(), Some(text.find("\"eighty").unwrap()));
}

#[test]
fn jsonc_lines() {
    let options = ParseOptions::jsonc();
    let l = Lines::parse_with(
        "{\"a\": 1,} // one\n// only a comment\n[2, /* two */]\n",
        &options,
    )
    .unwrap();
    assert_eq!(l.len(), 2);
    assert_eq!(l.get(1).unwrap().to_string(), "[2]");
    // A comment can't hold a line break: each value is on one line.
    let err = Lines::parse_with("1 /* a\nb */\n", &options).unwrap_err();
    assert_eq!(err.message(), "a comment without its closing `*/`");
    assert_eq!(err.line(), Some(1));
}

/// A large text of varied lines: some long, some blank, some CRLF.
fn big() -> String {
    let mut s = String::new();
    for i in 0..20_000 {
        match i % 7 {
            0 => s.push_str(&format!("{{\"id\": {i}, \"name\": \"user {i} é\", \"tags\": [\"a\", \"b\"], \"score\": {i}.5}}\n")),
            1 => s.push('\n'),
            2 => s.push_str(&format!("[{i}, {{\"nested\": {{\"deep\": [{i}]}}}}]\r\n")),
            3 => s.push_str(&format!("\"line {i} with \\\"escapes\\\" and \\u00e9\"\n")),
            4 => s.push_str(&format!("{}\n", -(i as i64) * 1_000_000_007)),
            5 => s.push_str("  {\"blank around\": true}  \n"),
            _ => s.push_str(&format!("{{\"long\": \"{}\"}}\n", "x".repeat(i % 300))),
        }
    }
    s
}

#[test]
fn many_threads_give_what_one_does() {
    let text = big();
    let one = lines(&text);
    for threads in [2, 3, 8, 0] {
        let options = ParseOptions::default()
            .with_threads(threads)
            .parallel_from(0);
        let many = Lines::parse_with(&text, &options).unwrap();
        assert_eq!(many, one, "{threads} threads");
        assert_eq!(many.len(), one.len());
        for i in (0..one.len()).step_by(97) {
            assert_eq!(many.text(i), one.text(i));
        }
    }
    // An error anywhere is the error one thread finds first.
    for at in [10, text.len() / 3, text.len() / 2, text.len() - 10] {
        let line_start = text[..at].rfind('\n').map_or(0, |i| i + 1);
        let mut bad = text.clone();
        bad.insert_str(line_start, "{oops} ");
        let first = Lines::parse(&bad).unwrap_err();
        let many = Lines::parse_with(&bad, &parallel()).unwrap_err();
        assert_eq!(many, first);
    }
}

#[test]
fn the_reader_reads_what_parse_does() {
    let text = big();
    let parsed = lines(&text);
    let mut reader = Lines::reader(std::io::BufReader::with_capacity(1000, text.as_bytes()));
    let read: Vec<Document> = reader.by_ref().map(Result::unwrap).collect();
    assert_eq!(read.len(), parsed.len());
    for (doc, value) in read.iter().zip(parsed.iter()) {
        assert!(doc.root() == value);
    }
    assert_eq!(reader.line_count(), text.lines().count());
    // Errors say the same line and column, and reading goes on.
    let bad = "1\n{\"a\": tru}\n3\n\u{feff}4\n5";
    let first = Lines::parse(bad).unwrap_err();
    let results: Vec<_> = Lines::reader(bad.as_bytes()).collect();
    assert_eq!(results.len(), 5);
    assert_eq!(results[1].as_ref().unwrap_err(), &first);
    assert_eq!(results[3].as_ref().unwrap_err().line(), Some(4));
    assert_eq!(results[4].as_ref().unwrap().get_as::<u8>("").unwrap(), 5);
    // Bytes that aren't UTF-8 are an error in their line only.
    let mut bytes = b"1\n\"a".to_vec();
    bytes.push(0xff);
    bytes.extend_from_slice(b"\"\n3\n");
    let results: Vec<_> = Lines::reader(&bytes[..]).collect();
    let err = results[1].as_ref().unwrap_err();
    assert_eq!(
        (err.kind(), err.line(), err.column()),
        (ErrorKind::Encoding, Some(2), Some(3))
    );
    assert!(results[2].is_ok());
    assert_eq!(Lines::from_slice(&bytes).unwrap_err(), err.clone());
}

#[test]
fn the_reader_stops_at_an_io_error() {
    struct Failing(usize);
    impl std::io::Read for Failing {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            if self.0 == 0 {
                return Err(std::io::Error::other("disk gone"));
            }
            self.0 -= 1;
            buf[..2].copy_from_slice(b"1\n");
            Ok(2)
        }
    }
    let results: Vec<_> = Lines::reader(std::io::BufReader::new(Failing(2))).collect();
    assert_eq!(results.len(), 3);
    assert!(results[0].is_ok() && results[1].is_ok());
    assert_eq!(results[2].as_ref().unwrap_err().kind(), ErrorKind::Io);
}

#[test]
fn writing_json_lines() {
    let items = [
        Item::object([("msg", Item::from("one\ntwo")), ("n", Item::from(1))]),
        Item::array([1, 2]),
        Item::from("\r"),
    ];
    let mut out = String::new();
    for item in &items {
        out.push_str(&item.to_string());
        out.push('\n');
    }
    assert_eq!(out.lines().count(), 3);
    let l = lines(&out);
    assert_eq!(l.len(), 3);
    for (value, item) in l.iter().zip(&items) {
        assert_eq!(value.to_item(), *item);
    }
    // Copy some lines through as they are written.
    let kept: Vec<&str> = (0..l.len())
        .filter(|&i| l.get(i).unwrap().as_array().is_none())
        .filter_map(|i| l.text(i))
        .collect();
    assert_eq!(kept.len(), 2);
}

#[test]
fn files_name_themselves_in_errors() {
    let dir = std::env::temp_dir().join(format!("forgo_lib_json-lines-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("events.jsonl");
    std::fs::write(&path, "{\"n\": 1}\n{\"n\": \"x\"}\n").unwrap();
    let l = Lines::read(&path).unwrap();
    assert_eq!(l.file(), Some(path.as_path()));
    let err = l.get(1).unwrap().get_as::<u8>("n").unwrap_err();
    assert_eq!(
        err.to_string(),
        format!(
            "{}:2:7: `n`: expected an integer, found a string",
            path.display()
        )
    );
    std::fs::write(&path, "1\n2 3\n").unwrap();
    let err = Lines::read(&path).unwrap_err();
    assert_eq!(err.file(), Some(path.as_path()));
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Whether parsing on one thread, on several (in small pieces), and
/// reading line by line agree on `bytes`: the same values, or the same
/// first error.
fn agree(bytes: &[u8]) {
    let one = Lines::from_slice(bytes);
    let many = Lines::from_slice_with(
        bytes,
        &ParseOptions::default().with_threads(3).parallel_from(0),
    );
    let read: Vec<forgo_lib_json::Result<Document>> = Lines::reader(bytes).collect();
    let shown = || String::from_utf8_lossy(bytes).into_owned();
    match &one {
        Ok(l) => {
            assert!(many.as_ref().is_ok_and(|m| m == l), "{:?}", shown());
            let docs: Vec<&Document> = read
                .iter()
                .map(|r| r.as_ref().unwrap_or_else(|e| panic!("{:?}: {e}", shown())))
                .collect();
            assert_eq!(docs.len(), l.len(), "{:?}", shown());
            for (d, v) in docs.iter().zip(l.iter()) {
                assert!(d.root() == v, "{:?}", shown());
            }
        }
        Err(e) => {
            assert_eq!(many.as_ref().err(), Some(e), "{:?}", shown());
            // The reader's first error is the same, unless the text isn't
            // UTF-8 past the first bad line: the reader only sees lines.
            if e.kind() != ErrorKind::Encoding {
                let first = read.iter().find_map(|r| r.as_ref().err());
                assert_eq!(first, Some(e), "{:?}", shown());
            }
        }
    }
}

#[test]
fn mutated_texts_agree_every_way() {
    let mut text = String::new();
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/json-test-suite-data/test_parsing");
    if let Ok(entries) = std::fs::read_dir(&dir) {
        let mut names: Vec<_> = entries.map(|e| e.unwrap().path()).collect();
        names.sort();
        for name in names
            .iter()
            .filter(|n| n.file_name().unwrap().to_string_lossy().starts_with("y_"))
        {
            if let Ok(doc) = Document::from_slice(&std::fs::read(name).unwrap()) {
                text.push_str(&doc.root().to_string());
                text.push_str(if text.len().is_multiple_of(3) {
                    "\r\n"
                } else {
                    "\n"
                });
            }
        }
    }
    text.push_str("{\"own\": [1, {\"x\": \"y\"}], \"esc\": \"a\\u00e9\\n\"}\n\n  [true, null]  \n");
    let b = text.as_bytes();
    let edits: &[&[u8]] = &[
        b"\n",
        b"\r\n",
        b"\r",
        b" ",
        b"{",
        b"}",
        b"[",
        b"]",
        b",",
        b"\"",
        b"\\",
        b"1",
        b"-",
        b"/",
        b"\xc3\xa9",
        b"\xff",
        b"\xef\xbb\xbf",
    ];
    let mut inputs = 0;
    let step = (b.len() / 400).max(1);
    for i in (0..b.len()).step_by(step) {
        agree(&b[..i]);
        inputs += 1;
        let mut deleted = b.to_vec();
        deleted.remove(i);
        agree(&deleted);
        inputs += 1;
        for e in edits {
            let mut replaced = b.to_vec();
            replaced.splice(i..i + 1, e.iter().copied());
            agree(&replaced);
            let mut inserted = b.to_vec();
            inserted.splice(i..i, e.iter().copied());
            agree(&inserted);
            inputs += 2;
        }
    }
    println!("lines: {inputs} texts agree every way");
    assert!(inputs > 1000, "{inputs}");
}
