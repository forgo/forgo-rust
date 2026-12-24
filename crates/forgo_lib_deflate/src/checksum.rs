//! CRC-32 (ISO-HDLC, as zlib, gzip and PNG use it) and Adler-32.

/// The reflected CRC-32 polynomial.
const POLY: u32 = 0xEDB8_8320;

/// Eight tables, for eight bytes a step ("slicing-by-8").
static CRC_TABLES: [[u32; 256]; 8] = crc_tables();

const fn crc_tables() -> [[u32; 256]; 8] {
    let mut t = [[0u32; 256]; 8];
    let mut i = 0;
    while i < 256 {
        let mut c = i as u32;
        let mut k = 0;
        while k < 8 {
            c = if c & 1 != 0 { POLY ^ (c >> 1) } else { c >> 1 };
            k += 1;
        }
        t[0][i] = c;
        i += 1;
    }
    let mut s = 1;
    while s < 8 {
        let mut i = 0;
        while i < 256 {
            let prev = t[s - 1][i];
            t[s][i] = (prev >> 8) ^ t[0][(prev & 0xFF) as usize];
            i += 1;
        }
        s += 1;
    }
    t
}

/// A running CRC-32.
///
/// ```
/// use forgo_lib_deflate::Crc32;
///
/// let mut crc = Crc32::new();
/// crc.update(b"1234");
/// crc.update(b"56789");
/// assert_eq!(crc.finish(), 0xCBF4_3926);
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Crc32 {
    state: u32,
}

impl Crc32 {
    /// A CRC of no bytes yet.
    pub const fn new() -> Crc32 {
        Crc32 { state: !0 }
    }

    /// Continues from the CRC-32 of the bytes before: `crc32(a ++ b)` is
    /// `Crc32::resume(crc32(a))` updated with `b`.
    pub const fn resume(crc: u32) -> Crc32 {
        Crc32 { state: !crc }
    }

    /// Adds `data`.
    pub fn update(&mut self, data: &[u8]) {
        let t = &CRC_TABLES;
        let mut crc = self.state;
        let (chunks, rest) = data.as_chunks::<8>();
        for c in chunks {
            let lo = u32::from_le_bytes([c[0], c[1], c[2], c[3]]) ^ crc;
            let hi = u32::from_le_bytes([c[4], c[5], c[6], c[7]]);
            crc = t[7][(lo & 0xFF) as usize]
                ^ t[6][((lo >> 8) & 0xFF) as usize]
                ^ t[5][((lo >> 16) & 0xFF) as usize]
                ^ t[4][(lo >> 24) as usize]
                ^ t[3][(hi & 0xFF) as usize]
                ^ t[2][((hi >> 8) & 0xFF) as usize]
                ^ t[1][((hi >> 16) & 0xFF) as usize]
                ^ t[0][(hi >> 24) as usize];
        }
        for &b in rest {
            crc = t[0][((crc ^ b as u32) & 0xFF) as usize] ^ (crc >> 8);
        }
        self.state = crc;
    }

    /// The CRC-32 of the bytes added.
    pub const fn finish(&self) -> u32 {
        !self.state
    }
}

impl Default for Crc32 {
    fn default() -> Crc32 {
        Crc32::new()
    }
}

/// The CRC-32 of `data`.
///
/// ```
/// assert_eq!(forgo_lib_deflate::crc32(b"123456789"), 0xCBF4_3926);
/// ```
pub fn crc32(data: &[u8]) -> u32 {
    let mut c = Crc32::new();
    c.update(data);
    c.finish()
}

/// Adler-32's modulus: the largest prime below 2^16.
const BASE: u32 = 65521;
/// The most bytes that can be summed before the sums must be reduced
/// (the largest n with 255·n(n+1)/2 + (n+1)(BASE−1) < 2^32).
const NMAX: usize = 5552;
/// Bytes summed side by side.
const LANES: usize = 16;
/// Rows of `LANES` bytes summed before reducing: a lane's second sum is at
/// most 255·ROWS(ROWS+1)/2, which fits in a `u32`.
const ROWS: usize = 4096;

/// Adds `block`'s rows to Adler-32 sums `a` and `b` (each below BASE).
///
/// Lane `i` sums bytes `k·LANES + i`: `sa[i]` the bytes, `sb[i]` its running
/// sums. Over `K` rows, byte `j` adds `n − j` times to `b` (n = K·LANES),
/// and for `j = k·LANES + i` that's `(K − k)·LANES − i`: so `b` gains
/// `n·a + Σ (LANES·sb[i] − i·sa[i])`.
#[inline]
fn lanes(a: u32, b: u32, block: &[[u8; LANES]]) -> (u32, u32) {
    let mut sa = [0u32; LANES];
    let mut sb = [0u32; LANES];
    for row in block {
        for i in 0..LANES {
            sa[i] += row[i] as u32;
            sb[i] += sa[i];
        }
    }
    let n = (block.len() * LANES) as u64;
    let base = BASE as u64;
    let mut a64 = a as u64;
    let mut b64 = b as u64 + n * a as u64;
    for i in 0..LANES {
        a64 += sa[i] as u64;
        b64 += LANES as u64 * sb[i] as u64 + (base - (i as u64 * sa[i] as u64) % base);
    }
    ((a64 % base) as u32, (b64 % base) as u32)
}

/// A running Adler-32.
///
/// ```
/// use forgo_lib_deflate::Adler32;
///
/// let mut a = Adler32::new();
/// a.update(b"Wiki");
/// a.update(b"pedia");
/// assert_eq!(a.finish(), 0x11E6_0398);
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Adler32 {
    a: u32,
    b: u32,
}

impl Adler32 {
    /// An Adler-32 of no bytes yet (whose value is 1).
    pub const fn new() -> Adler32 {
        Adler32 { a: 1, b: 0 }
    }

    /// Continues from the Adler-32 of the bytes before.
    pub const fn resume(adler: u32) -> Adler32 {
        Adler32 {
            a: adler & 0xFFFF,
            b: adler >> 16,
        }
    }

    /// Adds `data`.
    pub fn update(&mut self, data: &[u8]) {
        let (mut a, mut b) = (self.a, self.b);
        // Whole rows of LANES bytes go through LANES running sums at once
        // (which the compiler can vectorize); the bytes left, one by one.
        let (rows, rest) = data.as_chunks::<LANES>();
        for block in rows.chunks(ROWS) {
            (a, b) = lanes(a, b, block);
        }
        for chunk in rest.chunks(NMAX) {
            for &x in chunk {
                a += x as u32;
                b += a;
            }
            a %= BASE;
            b %= BASE;
        }
        self.a = a;
        self.b = b;
    }

    /// The Adler-32 of the bytes added.
    pub const fn finish(&self) -> u32 {
        (self.b << 16) | self.a
    }
}

impl Default for Adler32 {
    fn default() -> Adler32 {
        Adler32::new()
    }
}

/// The Adler-32 of `data`.
///
/// ```
/// assert_eq!(forgo_lib_deflate::adler32(b"Wikipedia"), 0x11E6_0398);
/// ```
pub fn adler32(data: &[u8]) -> u32 {
    let mut a = Adler32::new();
    a.update(data);
    a.finish()
}
