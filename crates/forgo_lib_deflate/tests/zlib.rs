//! Against zlib: every stream zlib wrote (tests/zlib-data, made by
//! scripts/gen-zlib-vectors.py) decodes to its input; our streams are as
//! small as zlib's at the same level; and, when Python's zlib is present,
//! zlib decodes every stream we write.

mod common;

use common::{INPUTS, input, streams};
use forgo_lib_deflate::{Level, crc32, gzip, zlib};
use std::process::Command;

fn decode(format: &str, bytes: &[u8]) -> Vec<u8> {
    match format {
        "raw" => forgo_lib_deflate::decompress(bytes),
        "zlib" => zlib::decompress(bytes),
        "gz" => gzip::decompress(bytes),
        _ => panic!("format {format}"),
    }
    .unwrap_or_else(|e| panic!("{format}: {e}"))
}

#[test]
fn inputs_match_the_script() {
    for s in streams() {
        let data = input(&s.input);
        assert_eq!(data.len(), s.len, "{}: the input's length", s.file);
        assert_eq!(crc32(&data), s.crc, "{}: the input's CRC-32", s.file);
    }
}

#[test]
fn every_zlib_stream_decodes() {
    let all = streams();
    assert!(all.len() >= 80, "only {} streams", all.len());
    for s in &all {
        let out = decode(&s.format, &s.bytes);
        assert_eq!(out, input(&s.input), "{}", s.file);
    }
}

#[test]
fn as_small_as_zlib() {
    // Our size over zlib's, by level, over the inputs that compress.
    for (setting, level, slack) in [("l1", 1, 1.04), ("l6", 6, 1.02), ("l9", 9, 1.02)] {
        let (mut ours, mut theirs) = (0usize, 0usize);
        for s in streams()
            .iter()
            .filter(|s| s.setting == setting && s.format == "raw")
        {
            let data = input(&s.input);
            let packed = forgo_lib_deflate::compress(&data, Level::new(level).unwrap());
            assert_eq!(forgo_lib_deflate::decompress(&packed).unwrap(), data);
            ours += packed.len();
            theirs += s.bytes.len();
        }
        let ratio = ours as f64 / theirs as f64;
        println!("{setting}: ours {ours} bytes, zlib's {theirs} ({ratio:.4})");
        assert!(ratio <= slack, "{setting}: {ratio:.4} of zlib's size");
    }
}

/// Python 3 with zlib, if present.
fn python() -> Option<&'static str> {
    ["python3", "python"].into_iter().find(|p| {
        Command::new(p)
            .args(["-c", "import zlib"])
            .output()
            .is_ok_and(|o| o.status.success())
    })
}

#[test]
fn zlib_reads_our_streams() {
    let Some(py) = python() else {
        if std::env::var_os("ZLIB_ORACLE_REQUIRED").is_some() {
            panic!("Python's zlib is required (ZLIB_ORACLE_REQUIRED) but wasn't found");
        }
        eprintln!("skipped: no Python with zlib");
        return;
    };
    let dir = std::env::temp_dir().join(format!("forgo_lib_deflate-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut expected = String::new();
    let mut extra = vec![
        ("dist32768", {
            let block = common::random_bytes(9, 32768);
            [block.clone(), block].concat()
        }),
        ("blocks", common::text(10, 400_000)),
        ("stored-chunks", common::random_bytes(11, 200_000)),
        ("zeros", vec![0u8; 100_000]),
    ];
    let mut all: Vec<(String, Vec<u8>)> =
        INPUTS.iter().map(|&n| (n.to_string(), input(n))).collect();
    all.extend(extra.drain(..).map(|(n, d)| (n.to_string(), d)));
    for (name, data) in &all {
        for level in 0..=10 {
            let level = Level::new(level).unwrap();
            for (format, bytes) in [
                ("raw", forgo_lib_deflate::compress(data, level)),
                ("zlib", zlib::compress(data, level)),
                ("gz", gzip::compress(data, level)),
            ] {
                let file = format!("{name}.{}.{format}", level.get());
                std::fs::write(dir.join(&file), bytes).unwrap();
                expected.push_str(&format!("{file} {:08x} {}\n", crc32(data), data.len()));
            }
        }
    }
    std::fs::write(dir.join("EXPECTED"), &expected).unwrap();
    let script = r#"
import os, sys, zlib
d = sys.argv[1]
bad = 0
for line in open(os.path.join(d, "EXPECTED")):
    f, crc, n = line.split()
    w = {"raw": -15, "zlib": 15, "gz": 31}[f.rsplit(".", 1)[1]]
    try:
        dec = zlib.decompressobj(w)
        out = dec.decompress(open(os.path.join(d, f), "rb").read())
        ok = dec.eof and not dec.unused_data and len(out) == int(n) and zlib.crc32(out) == int(crc, 16)
    except zlib.error as e:
        ok = False
    if not ok:
        print("zlib rejects", f)
        bad += 1
sys.exit(1 if bad else 0)
"#;
    let out = Command::new(py)
        .args(["-c", script])
        .arg(&dir)
        .output()
        .unwrap();
    std::fs::remove_dir_all(&dir).ok();
    assert!(
        out.status.success(),
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}
