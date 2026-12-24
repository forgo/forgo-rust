//! Agreement, without timing: every crate reads every crate's streams, and
//! judges damaged streams as C zlib does. `tests/differential.rs` checks it
//! in CI; the report shows it.

use crate::{CONTENDERS, LEVELS, Lcg, contender, input, png_rows};
use forgo_lib_rand::Rng;

/// The inputs agreement is checked on: small generated ones and, when
/// they've been fetched, the first 300 KB of each Silesia file.
pub fn inputs() -> Vec<(String, Vec<u8>)> {
    let mut v = vec![
        ("png rows 200 × 100".to_string(), png_rows(200, 100)),
        ("empty".to_string(), Vec::new()),
        (
            "text".to_string(),
            b"a rose is a rose is a rose. ".repeat(500),
        ),
    ];
    if crate::have_silesia() {
        for name in crate::SILESIA {
            if let Ok(mut d) = input(name) {
                d.truncate(300_000);
                v.push((format!("{name} (300 KB)"), d));
            }
        }
    }
    v
}

/// A stream one crate couldn't read.
pub struct Unread {
    pub input: String,
    pub producer: &'static str,
    pub level: u8,
    pub consumer: &'static str,
    pub error: String,
}

/// Every crate's streams at every level, read by every crate: how many
/// readings, and the ones that failed.
pub fn cross(inputs: &[(String, Vec<u8>)]) -> (usize, Vec<Unread>) {
    let (mut count, mut failed) = (0, Vec::new());
    for (name, data) in inputs {
        for producer in CONTENDERS {
            for &level in LEVELS {
                let Some(packed) = (producer.compress)(data, level) else {
                    continue;
                };
                for consumer in CONTENDERS {
                    let Some(decompress) = consumer.decompress else {
                        continue;
                    };
                    count += 1;
                    let error = match decompress(&packed, data.len()) {
                        Ok(out) if out == *data => continue,
                        Ok(_) => "other data".to_string(),
                        Err(e) => e,
                    };
                    failed.push(Unread {
                        input: name.clone(),
                        producer: producer.name,
                        level,
                        consumer: consumer.name,
                        error,
                    });
                }
            }
        }
    }
    (count, failed)
}

/// Damaged streams per level in `damaged`.
pub const DAMAGED_PER_LEVEL: usize = 2000;

/// C zlib's streams of a small generated image at each level, each with a
/// random bit flipped, read by every crate: how many streams, and for each
/// crate how many it judged unlike C zlib (accepting what zlib rejects,
/// rejecting what it accepts, or reading other data).
pub fn damaged() -> (usize, Vec<(&'static str, usize)>) {
    let Some(zlib) = contender("zlib (C)") else {
        return (0, Vec::new());
    };
    let Some(zlib_decompress) = zlib.decompress else {
        return (0, Vec::new());
    };
    let mut g = Lcg(42);
    let data = png_rows(120, 60);
    let mut counts: Vec<(&'static str, usize)> = CONTENDERS
        .iter()
        .filter(|c| c.name != zlib.name && c.decompress.is_some())
        .map(|c| (c.name, 0))
        .collect();
    let mut cases = 0;
    for &level in LEVELS {
        let Some(packed) = (zlib.compress)(&data, level) else {
            continue;
        };
        for _ in 0..DAMAGED_PER_LEVEL {
            let mut bad = packed.clone();
            let i = (g.next_u64() >> 11) as usize % bad.len();
            bad[i] ^= 1 << (g.next_u64() >> 61);
            let room = data.len() * 2 + 1024;
            let reference = zlib_decompress(&bad, room);
            cases += 1;
            for (name, n) in counts.iter_mut() {
                let Some(decompress) = contender(name).and_then(|c| c.decompress) else {
                    continue;
                };
                let agree = match (&reference, &decompress(&bad, room)) {
                    (Ok(a), Ok(b)) => a == b,
                    (Err(_), Err(_)) => true,
                    _ => false,
                };
                if !agree {
                    *n += 1;
                }
            }
        }
    }
    (cases, counts)
}
