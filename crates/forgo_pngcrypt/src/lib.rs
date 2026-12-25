//! Files hidden in PNG pictures, encrypted: the format behind the
//! `forgo-pngcrypt` program.
//!
//! ```
//! use forgo_lib_crypto::Key;
//! use forgo_lib_image::{Format, Image};
//! use forgo_pngcrypt::{Options, hide, reveal};
//!
//! // A cover: a photograph in practice (a noisy one here).
//! let mut img = Image::new(256, 256, Format::RGB8)?;
//! let mut x = 1u32;
//! for i in 0..img.samples().len() {
//!     x ^= x << 13; x ^= x >> 17; x ^= x << 5;
//!     img.samples_mut().set(i, ((i / 3 % 256) as u32 / 2 + x % 64) as u16);
//! }
//! let cover = forgo_lib_png::encode(&img, &forgo_lib_png::Options::new())?;
//!
//! let key = Key::generate()?;
//! let options = Options { name: Some("notes.txt".into()), ..Options::default() };
//! let hidden = hide(&cover, b"meet at noon", &key, &options)?;
//! let found = reveal(&hidden.png, &key)?;
//! assert_eq!(found.data, b"meet at noon");
//! assert_eq!(found.name.as_deref(), Some("notes.txt"));
//! assert!(reveal(&hidden.png, &Key::generate()?).is_err());
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```
//!
//! # The format (version 2)
//!
//! The file is compressed (DEFLATE, or stored if that doesn't shrink it),
//! then framed and sealed with XChaCha20-Poly1305:
//!
//! ```text
//! nonce (24) ‖ seal(header key, nonce, header (16)) ‖ seal(body key, nonce, body; aad = sealed header)
//! ```
//!
//! The header holds the version (2), the cipher suite (1), the
//! compression method, flags, the body's length, the file's length, and
//! the length of the file's name. The body is the name, then the
//! (compressed) file. Only the nonce is in the clear, and it is random:
//! there's no magic number, version or length to find.
//!
//! The frame's bits go into the picture's samples with ±1 embedding and
//! Hamming codes ([forgo_lib_stego]), in an order keyed by the key, so
//! they are spread over the whole picture. The code `k` isn't stored: the
//! reader tries each, and the header's tag says which is right.
//!
//! Keys for the three purposes are subkeys of the one key
//! ([`Key::subkey`]); the ±1 directions come from a fresh random key, as
//! the reader never needs them.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

use forgo_lib_crypto::{Key, NONCE_LEN, Nonce, Stream, TAG_LEN};
use forgo_lib_deflate::Level;
use forgo_lib_image::Image;
use forgo_lib_png::{ColorType, Png};
use forgo_lib_stego::analysis::{self, Problem};
use forgo_lib_stego::{Capacity, MAX_K};
use std::fmt;

/// The README's examples, compiled and run as doctests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
pub struct ReadmeDoctests;

/// The format's version.
pub const VERSION: u8 = 2;
/// Cipher suite 1: XChaCha20-Poly1305.
pub const SUITE: u8 = 1;
/// The default limit on the rate, in bits per pixel. At it, the classic
/// detectors find nothing.
pub const DEFAULT_RATE: f64 = 0.15;
/// Past this rate, [`Options::force`] is needed: detection gets likely.
pub const MAX_SAFE_RATE: f64 = 0.5;
/// The longest name stored.
pub const MAX_NAME: usize = 255;

const HEADER_LEN: usize = 16;
/// The nonce and the sealed header: what's read before the length is known.
const HEAD_LEN: usize = NONCE_LEN + HEADER_LEN + TAG_LEN;
/// Compression methods.
const STORED: u8 = 0;
const DEFLATE: u8 = 1;
/// Flags.
const HAS_NAME: u8 = 1;

const ORDER: &[u8; 16] = b"pngcrypt2 order\0";
const HEADER: &[u8; 16] = b"pngcrypt2 header";
const BODY: &[u8; 16] = b"pngcrypt2 body\0\0";

/// How to hide a file.
#[derive(Clone, Debug, PartialEq)]
pub struct Options {
    /// The most bits per pixel to use: the frame must fit within it.
    pub rate: f64,
    /// The file's name, to restore on [`reveal`]; just the name, no
    /// directories.
    pub name: Option<String>,
    /// Use a poor cover (see [`Problem`]), a palette or low-depth one, or a
    /// rate over [`MAX_SAFE_RATE`], instead of refusing.
    pub force: bool,
}

impl Default for Options {
    fn default() -> Options {
        Options {
            rate: DEFAULT_RATE,
            name: None,
            force: false,
        }
    }
}

/// What [`hide`] made.
#[derive(Clone, Debug, PartialEq)]
pub struct Hidden {
    /// The new picture.
    pub png: Vec<u8>,
    /// Bytes embedded: the frame, sealed.
    pub frame: usize,
    /// Bits per pixel used.
    pub rate: f64,
    /// The Hamming code: `k` bits in `2^k − 1` samples.
    pub k: u8,
    /// Samples changed, each by one.
    pub changed: u64,
    /// Whether the file was compressed.
    pub compressed: bool,
    /// The cover's problems, when [`Options::force`] let them through.
    pub problems: Vec<Problem>,
}

/// What [`reveal`] found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Revealed {
    /// The file's name, if it was stored.
    pub name: Option<String>,
    /// The file.
    pub data: Vec<u8>,
}

/// What a cover can hold.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Room {
    /// Pixels in the picture.
    pub pixels: u64,
    /// The largest file (before compression) that fits at the rate.
    pub at_rate: u64,
    /// The largest that fits at all: one bit in every sample.
    pub most: u64,
}

/// Why hiding or revealing failed.
#[derive(Debug)]
pub enum Error {
    /// The picture isn't a PNG this can read.
    Png(forgo_lib_png::Error),
    /// The cover is a palette image, or under 8 bits: its pixels would come
    /// back as a different kind of image, which shows.
    Kind(&'static str),
    /// The cover makes a poor hiding place.
    Cover(Vec<Problem>),
    /// The rate asked for is over [`MAX_SAFE_RATE`].
    Rate(f64),
    /// The file doesn't fit.
    TooLarge {
        /// Bits per pixel it needs.
        needs: f64,
        /// The rate allowed.
        rate: f64,
        /// Bytes of frame needed.
        frame: usize,
        /// Bytes of frame the cover holds at the rate.
        room: usize,
    },
    /// The file, or its name, is too long for the format.
    Length,
    /// Nothing is hidden there for this key (or the picture was changed).
    NotFound,
    /// Something was found, but it isn't valid: a newer version, or a bad
    /// name or body.
    Invalid(&'static str),
    /// The system's random numbers failed.
    Random(forgo_lib_crypto::RandomError),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Png(e) => write!(f, "not a PNG this can read: {e}"),
            Error::Kind(what) => write!(f, "the cover is {what}: converting it would show"),
            Error::Cover(problems) => {
                write!(f, "the cover is a poor hiding place: ")?;
                for (i, p) in problems.iter().enumerate() {
                    if i > 0 {
                        write!(f, "; ")?;
                    }
                    write!(f, "{}", describe(p))?;
                }
                Ok(())
            }
            Error::Rate(r) => write!(
                f,
                "a rate of {r} bits per pixel is likely to be detected (the most that's safe is {MAX_SAFE_RATE})"
            ),
            Error::TooLarge {
                needs,
                rate,
                frame,
                room,
            } => write!(
                f,
                "too large: it needs {needs:.3} bits per pixel ({frame} bytes), and the cover holds {room} bytes at {rate}"
            ),
            Error::Length => write!(f, "the file or its name is too long"),
            Error::NotFound => write!(f, "nothing is hidden in it for this key"),
            Error::Invalid(what) => write!(f, "what's hidden isn't valid: {what}"),
            Error::Random(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for Error {}

/// A cover's problem, in words.
pub fn describe(p: &Problem) -> String {
    match p {
        Problem::Flat { noise } => {
            format!("too little noise ({noise:.2}): flat, drawn or denoised")
        }
        Problem::JpegHistory { score } => format!("it was a JPEG (score {score:.2})"),
        Problem::FewColors { colors } => format!("only {colors} colors, as a palette image has"),
    }
}

fn frame_len(name: usize, body: usize) -> usize {
    HEAD_LEN + name + body + TAG_LEN
}

fn decode(png: &[u8]) -> Result<Png, Error> {
    forgo_lib_png::decode(png).map_err(Error::Png)
}

/// What `image` holds at `rate` bits per pixel (as files, before
/// compression, with no name).
pub fn room(image: &Image, rate: f64) -> Room {
    let cap = Capacity::of(image);
    let at_rate = ((rate * cap.pixels as f64 / 8.0) as u64).min(cap.bits(1) / 8);
    let most = cap.bits(1) / 8;
    let less = |b: u64| b.saturating_sub(frame_len(0, 0) as u64);
    Room {
        pixels: cap.pixels,
        at_rate: less(at_rate),
        most: less(most),
    }
}

/// Hides `file` in the PNG `cover`, sealed with `key`.
///
/// # Errors
///
/// See [`Error`]: a cover that can't be read or makes a poor hiding place
/// (unless forced), or a file that doesn't fit at the rate.
pub fn hide(cover: &[u8], file: &[u8], key: &Key, options: &Options) -> Result<Hidden, Error> {
    if !options.rate.is_finite() || options.rate <= 0.0 {
        return Err(Error::Rate(options.rate));
    }
    if options.rate > MAX_SAFE_RATE && !options.force {
        return Err(Error::Rate(options.rate));
    }
    let png = decode(cover)?;
    if !options.force {
        if png.header.color_type == ColorType::Palette {
            return Err(Error::Kind("a palette image"));
        }
        if png.header.bit_depth < 8 {
            return Err(Error::Kind("under 8 bits a sample"));
        }
    }
    let problems = analysis::check_cover(&png.image);
    if !problems.is_empty() && !options.force {
        return Err(Error::Cover(problems));
    }
    let name = options.name.as_deref().unwrap_or("");
    if name.len() > MAX_NAME || !valid_name(name) && !name.is_empty() {
        return Err(Error::Length);
    }
    let size = u32::try_from(file.len()).map_err(|_| Error::Length)?;

    let level = if file.len() <= 4 << 20 {
        Level::OPTIMAL
    } else {
        Level::BEST
    };
    let packed = forgo_lib_deflate::compress(file, level);
    let (method, data) = if packed.len() < file.len() {
        (DEFLATE, &packed[..])
    } else {
        (STORED, file)
    };
    let body_len = name.len() + data.len();
    let body_len32 = u32::try_from(body_len).map_err(|_| Error::Length)?;

    let frame = frame_len(name.len(), data.len());
    let cap = Capacity::of(&png.image);
    let needs = frame as f64 * 8.0 / cap.pixels as f64;
    let room_bytes =
        ((options.rate * cap.pixels as f64 / 8.0) as u64).min(cap.bits(1) / 8) as usize;
    let k = cap.code_for(frame);
    let (Some(k), true) = (k, frame <= room_bytes) else {
        return Err(Error::TooLarge {
            needs,
            rate: options.rate,
            frame,
            room: room_bytes,
        });
    };

    let mut header = [0u8; HEADER_LEN];
    header[0] = VERSION;
    header[1] = SUITE;
    header[2] = method;
    header[3] = if name.is_empty() { 0 } else { HAS_NAME };
    header[4..8].copy_from_slice(&body_len32.to_le_bytes());
    header[8..12].copy_from_slice(&size.to_le_bytes());
    header[12..14].copy_from_slice(&(name.len() as u16).to_le_bytes());

    let nonce = Nonce::generate().map_err(Error::Random)?;
    let mut out = Vec::with_capacity(frame);
    out.extend_from_slice(&nonce.0);
    out.extend_from_slice(&forgo_lib_crypto::seal(
        &key.subkey(HEADER),
        &nonce,
        &[],
        &header,
    ));
    let mut body = Vec::with_capacity(body_len);
    body.extend_from_slice(name.as_bytes());
    body.extend_from_slice(data);
    let sealed = forgo_lib_crypto::seal(&key.subkey(BODY), &nonce, &out[NONCE_LEN..], &body);
    out.extend_from_slice(&sealed);
    debug_assert_eq!(out.len(), frame);

    let mut image = png.image;
    let mut order = Stream::new(&key.subkey(ORDER));
    let mut changes = Stream::new(&Key::generate().map_err(Error::Random)?);
    let done = forgo_lib_stego::embed(&mut image, &mut order, &mut changes, k, &out)
        .expect("the size was checked");

    // Written as the cover was, so it looks like a re-save of it.
    let mut write = forgo_lib_png::Options::new();
    write.interlaced = png.header.interlaced;
    write.chunks = png.chunks;
    write.transparency = png.transparency;
    if png.header.color_type != ColorType::Palette {
        write.palette = png.palette;
    }
    let file = forgo_lib_png::encode(&image, &write).map_err(Error::Png)?;
    Ok(Hidden {
        png: file,
        frame,
        rate: needs,
        k,
        changed: done.changed,
        compressed: method == DEFLATE,
        problems,
    })
}

/// A name that's only a name: no directories, nothing a shell or file
/// system treats specially.
fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name != "."
        && name != ".."
        && !name
            .chars()
            .any(|c| c == '/' || c == '\\' || c.is_control())
}

/// Finds the file hidden in the PNG `picture` with `key`.
///
/// # Errors
///
/// [`Error::NotFound`] if nothing is hidden for this key (or the picture
/// was changed since); [`Error::Png`] if it isn't a PNG.
pub fn reveal(picture: &[u8], key: &Key) -> Result<Revealed, Error> {
    let png = decode(picture)?;
    let image = &png.image;
    let (header_key, order_key) = (key.subkey(HEADER), key.subkey(ORDER));
    // The largest codes first: they're what small messages use.
    for k in (1..=MAX_K).rev() {
        let Ok(head) = forgo_lib_stego::extract(image, &mut Stream::new(&order_key), k, HEAD_LEN)
        else {
            continue;
        };
        let nonce = Nonce::from_slice(&head[..NONCE_LEN]).expect("the nonce's length");
        let Ok(header) = forgo_lib_crypto::open(&header_key, &nonce, &[], &head[NONCE_LEN..])
        else {
            continue;
        };
        return read_body(image, key, k, &nonce, &head, &header);
    }
    Err(Error::NotFound)
}

fn read_body(
    image: &Image,
    key: &Key,
    k: u8,
    nonce: &Nonce,
    head: &[u8],
    header: &[u8],
) -> Result<Revealed, Error> {
    if header[0] != VERSION {
        return Err(Error::Invalid("a version this doesn't know"));
    }
    if header[1] != SUITE {
        return Err(Error::Invalid("a cipher suite this doesn't know"));
    }
    let (method, flags) = (header[2], header[3]);
    let u32_at =
        |i: usize| u32::from_le_bytes(header[i..i + 4].try_into().expect("four bytes")) as usize;
    let (body_len, size) = (u32_at(4), u32_at(8));
    let name_len = usize::from(u16::from_le_bytes([header[12], header[13]]));
    if method > DEFLATE
        || flags & !HAS_NAME != 0
        || header[14..] != [0, 0]
        || name_len > body_len
        || (flags & HAS_NAME != 0) != (name_len > 0)
    {
        return Err(Error::Invalid("a header this doesn't know"));
    }
    let all = forgo_lib_stego::extract(
        image,
        &mut Stream::new(&key.subkey(ORDER)),
        k,
        head.len() + body_len + TAG_LEN,
    )
    .map_err(|_| Error::Invalid("a length past the picture's end"))?;
    let body = forgo_lib_crypto::open(
        &key.subkey(BODY),
        nonce,
        &head[NONCE_LEN..],
        &all[head.len()..],
    )
    .map_err(|_| Error::Invalid("a body that doesn't match its header"))?;
    let (name, data) = body.split_at(name_len);
    let name = match name_len {
        0 => None,
        _ => match std::str::from_utf8(name) {
            Ok(n) if valid_name(n) => Some(n.to_string()),
            _ => return Err(Error::Invalid("a name that isn't just a file's name")),
        },
    };
    let data = match method {
        STORED => data.to_vec(),
        _ => {
            let limits = forgo_lib_deflate::Limits::new().max_output(size);
            let d = forgo_lib_deflate::decompress_with(data, limits)
                .map_err(|_| Error::Invalid("data that doesn't decompress"))?;
            d.data
        }
    };
    if data.len() != size {
        return Err(Error::Invalid("a file of the wrong length"));
    }
    Ok(Revealed { name, data })
}
