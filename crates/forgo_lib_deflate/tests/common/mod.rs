//! What the tests share: the inputs of `scripts/gen-zlib-vectors.py`,
//! made by the same recipes, and the manifest of zlib's streams.

#![allow(dead_code)]

use std::path::PathBuf;

/// A 64-bit LCG (Knuth's MMIX constants), as the script's `lcg`.
pub struct Lcg(u64);

impl Lcg {
    pub fn new(seed: u64) -> Lcg {
        Lcg(seed)
    }

    pub fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        self.0
    }

    pub fn byte(&mut self) -> u8 {
        (self.next() >> 56) as u8
    }

    pub fn below(&mut self, n: u64) -> u64 {
        (self.next() >> 11) % n
    }
}

pub fn random_bytes(seed: u64, n: usize) -> Vec<u8> {
    let mut g = Lcg::new(seed);
    (0..n).map(|_| g.byte()).collect()
}

const WORDS: &str = "the of and to in is was that for it with as his on be at by had are \
but from or have an they which one you were all her she there would \
their we him been has when who will no more if out so up said what \
its about than into them can only other time new some could these two \
may first then do any like my now over such our man me even most made \
after also did many off before must well back through years where much \
your way down should because each just those people how too little \
state good very make world still see own men work long here get both \
between life being under never day same another know while last might";

pub fn text(seed: u64, n: usize) -> Vec<u8> {
    let words: Vec<&str> = WORDS.split_whitespace().collect();
    let mut g = Lcg::new(seed);
    let mut out = Vec::new();
    let mut col = 0;
    while out.len() < n {
        let x = g.next();
        let w = words[((x >> 33) % words.len() as u64) as usize];
        let start = out.len();
        out.extend_from_slice(w.as_bytes());
        if (x >> 20).is_multiple_of(17) {
            out[start] = out[start].to_ascii_uppercase();
        }
        col += w.len() + 1;
        if (x >> 12).is_multiple_of(13) {
            out.push(b'.');
        }
        if col > 70 {
            out.push(b'\n');
            col = 0;
        } else {
            out.push(b' ');
        }
    }
    out.truncate(n);
    out
}

pub fn runs(n: usize) -> Vec<u8> {
    (0..n)
        .map(|i| (((i / 37) * 11 + (i / 5) % 3) % 256) as u8)
        .collect()
}

pub fn far(seed: u64) -> Vec<u8> {
    let block = text(seed, 20000);
    [block.clone(), block].concat()
}

pub fn skewed(seed: u64, n: usize) -> Vec<u8> {
    let mut g = Lcg::new(seed);
    (0..n)
        .map(|_| {
            let mut x = g.next() >> 16;
            let mut k = 0;
            while x & 1 != 0 && k < 47 {
                x >>= 1;
                k += 1;
            }
            k
        })
        .collect()
}

/// The script's input of this name.
pub fn input(name: &str) -> Vec<u8> {
    match name {
        "empty" => Vec::new(),
        "byte" => b"a".to_vec(),
        "text" => text(1, 15000),
        "random" => random_bytes(2, 8000),
        "runs" => runs(10000),
        "far" => far(3),
        "skewed" => skewed(4, 20000),
        _ => panic!("no input {name:?}"),
    }
}

pub const INPUTS: [&str; 7] = ["empty", "byte", "text", "random", "runs", "far", "skewed"];

pub fn data_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/zlib-data")
}

/// A stream zlib wrote.
pub struct Stream {
    pub file: String,
    pub input: String,
    pub setting: String,
    pub format: String,
    pub len: usize,
    pub crc: u32,
    pub bytes: Vec<u8>,
}

/// Every stream in the manifest.
pub fn streams() -> Vec<Stream> {
    let dir = data_dir();
    let manifest = std::fs::read_to_string(dir.join("MANIFEST")).expect("tests/zlib-data/MANIFEST");
    manifest
        .lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
        .map(|line| {
            let f: Vec<&str> = line.split(' ').collect();
            let parts: Vec<&str> = f[0].split('.').collect();
            Stream {
                file: f[0].to_string(),
                input: parts[0].to_string(),
                setting: f[3].to_string(),
                format: parts[2].to_string(),
                len: f[1].parse().unwrap(),
                crc: u32::from_str_radix(f[2], 16).unwrap(),
                bytes: std::fs::read(dir.join(f[0])).unwrap(),
            }
        })
        .collect()
}
