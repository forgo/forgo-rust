//! Steganalysis, to check covers and to check this crate: the classic
//! detectors of LSB embedding, and measures of whether an image is a good
//! place to hide anything at all.
//!
//! - [`chi_square`], [`rs`] and [`spa`] detect LSB *replacement*, the
//!   embedding this crate avoids: run on its output they should find no
//!   more than they find in the cover.
//! - [`noise`], [`jpeg_history`] and [`distinct_colors`] judge a cover: flat
//!   or synthetic images, former JPEGs and palette images give embedding
//!   away whatever the method. [`check_cover`] applies them.
//!
//! Every measure reads the color samples (never alpha) of every pixel.

use std::collections::HashSet;

use forgo_lib_image::{Channels, Depth, Image};

/// The color channels of `image`, as `(channel, of)`: the indices of the
/// channels to read and how many channels a pixel has.
fn colors(image: &Image) -> (std::ops::Range<usize>, usize) {
    let n = image.channels().count();
    match image.channels() {
        Channels::GrayAlpha | Channels::Rgba => (0..n - 1, n),
        _ => (0..n, n),
    }
}

/// Calls `f` with each color channel's samples, as a plane of
/// `width × height` values.
fn planes(image: &Image, mut f: impl FnMut(&[i32], usize, usize)) {
    let (w, h) = (image.width() as usize, image.height() as usize);
    let (range, n) = colors(image);
    let s = image.samples();
    let mut plane = vec![0i32; w * h];
    for c in range {
        for (p, v) in plane.iter_mut().enumerate() {
            *v = i32::from(s.get(p * n + c));
        }
        f(&plane, w, h);
    }
}

/// Westfeld and Pfitzmann's chi-square attack: the probability that the
/// histogram's pairs of values (2i, 2i + 1) are as equal as LSB replacement
/// of every sample makes them. Near 1 for a fully embedded image; near 0
/// for natural ones (and for this crate's output).
pub fn chi_square(image: &Image) -> f64 {
    let size = 1usize << image.depth().bits();
    let mut hist = vec![0u64; size];
    planes(image, |plane, _, _| {
        for &v in plane {
            hist[v as usize] += 1;
        }
    });
    let (mut chi, mut pairs) = (0.0, 0u32);
    for pair in hist.as_chunks::<2>().0 {
        let sum = pair[0] + pair[1];
        // Pairs expected to hold under 5 each are left out, as the test
        // requires.
        if sum < 10 {
            continue;
        }
        let e = sum as f64 / 2.0;
        chi += (pair[0] as f64 - e).powi(2) / e;
        pairs += 1;
    }
    if pairs < 2 {
        return 0.0;
    }
    upper_gamma(f64::from(pairs - 1) / 2.0, chi / 2.0)
}

/// Fridrich, Goljan and Du's RS analysis: the estimated fraction of samples
/// that carry message bits by LSB replacement (0 for a clean image, 1 when
/// every sample does). Noise makes it a little above or below 0 for clean
/// images.
pub fn rs(image: &Image) -> f64 {
    let mut counts = Rs::default();
    let mut flipped = Rs::default();
    planes(image, |plane, w, h| {
        for y in 0..h {
            let row = &plane[y * w..(y + 1) * w];
            for &g in row.as_chunks::<4>().0 {
                counts.add(g);
                flipped.add(g.map(|v| v ^ 1));
            }
        }
    });
    let d0 = counts.r_m - counts.s_m;
    let d1 = flipped.r_m - flipped.s_m;
    let n0 = counts.r_neg - counts.s_neg;
    let n1 = flipped.r_neg - flipped.s_neg;
    // 2(d1 + d0)z² + (n0 − n1 − d1 − 3d0)z + d0 − n0 = 0.
    let (a, b, c) = (2.0 * (d1 + d0), n0 - n1 - d1 - 3.0 * d0, d0 - n0);
    let Some(z) = smaller_root(a, b, c) else {
        return 0.0;
    };
    z / (z - 0.5)
}

#[derive(Default)]
struct Rs {
    r_m: f64,
    s_m: f64,
    r_neg: f64,
    s_neg: f64,
}

impl Rs {
    /// Classifies a group under the mask [0, 1, 1, 0] and its negation.
    fn add(&mut self, g: [i32; 4]) {
        let f = |g: [i32; 4]| (g[1] - g[0]).abs() + (g[2] - g[1]).abs() + (g[3] - g[2]).abs();
        let base = f(g);
        let pos = f([g[0], g[1] ^ 1, g[2] ^ 1, g[3]]);
        let neg = |v: i32| ((v + 1) ^ 1) - 1;
        let negative = f([g[0], neg(g[1]), neg(g[2]), g[3]]);
        self.r_m += f64::from(u8::from(pos > base));
        self.s_m += f64::from(u8::from(pos < base));
        self.r_neg += f64::from(u8::from(negative > base));
        self.s_neg += f64::from(u8::from(negative < base));
    }
}

/// Sample pair analysis (Dumitrescu, Wu and Wang): the estimated fraction
/// of samples carrying message bits by LSB replacement, from horizontally
/// and vertically adjacent pairs.
///
/// For pairs `(u, v)` differing by an odd `2m + 1`, natural images have as
/// many that cross a boundary of value pairs `(2k, 2k + 1)` one more time
/// (u odd: the set X₂ₘ₊₁) as one fewer (u even: Y₂ₘ₊₁). Replacement at
/// rate `p` moves pairs between these sets by known amounts, and solving
/// for the `p` that balances them again gives the estimate. The equations
/// for each `m` are summed over all of them, which keeps the estimate
/// stable on noisy images, where the equation for `m = 0` alone has
/// almost no information.
pub fn spa(image: &Image) -> f64 {
    // C[m]: pairs whose value pairs are m apart (|⌊u/2⌋ − ⌊v/2⌋| = m);
    // D[n]: pairs differing by n; X[m] and Y[m]: pairs differing by
    // 2m + 1 with the smaller value odd and even.
    let size = 1usize << image.depth().bits();
    let (mut c, mut d) = (vec![0.0f64; size / 2], vec![0.0f64; size]);
    let (mut x, mut y) = (vec![0.0f64; size / 2], vec![0.0f64; size / 2]);
    let mut top = 0usize;
    let mut pair = |u: i32, v: i32| {
        let (u, v) = if u <= v { (u, v) } else { (v, u) };
        let n = (v - u) as usize;
        c[((v >> 1) - (u >> 1)) as usize] += 1.0;
        d[n] += 1.0;
        if n % 2 == 1 {
            if u % 2 == 1 {
                x[n / 2] += 1.0;
            } else {
                y[n / 2] += 1.0;
            }
        }
        top = top.max(n);
    };
    planes(image, |plane, w, h| {
        for row in 0..h {
            for col in 0..w {
                let v = plane[row * w + col];
                if col + 1 < w {
                    pair(v, plane[row * w + col + 1]);
                }
                if row + 1 < h {
                    pair(v, plane[(row + 1) * w + col]);
                }
            }
        }
    });
    // Summed over m = 0..=j, with j past every difference seen, so
    // C[j + 1] and D[2j + 2] are 0:
    //   (2C₀ − C_{j+1})p²/4 − (2D₀ − D_{2j+2} + 2S)p/2 + S = 0,
    //   S = Σ (Y₂ₘ₊₁ − X₂ₘ₊₁).
    let s: f64 = (0..=top / 2).map(|m| y[m] - x[m]).sum();
    smaller_root(c[0] / 2.0, -(d[0] + s), s).unwrap_or(0.0)
}

/// The root of `ax² + bx + c` nearer zero; `None` if there's no real one.
fn smaller_root(a: f64, b: f64, c: f64) -> Option<f64> {
    if a.abs() < 1e-12 {
        return (b.abs() > 1e-12).then_some(-c / b);
    }
    let disc = b * b - 4.0 * a * c;
    if disc < 0.0 {
        return None;
    }
    let s = disc.sqrt();
    let (r1, r2) = ((-b + s) / (2.0 * a), (-b - s) / (2.0 * a));
    Some(if r1.abs() < r2.abs() { r1 } else { r2 })
}

/// The standard deviation of the image's noise, in 8-bit levels
/// (Immerkær's estimate: a Laplacian difference that cancels smooth
/// structure). Photos from cameras are usually 1.5 or more; flat,
/// synthetic and heavily denoised images are under 1.
pub fn noise(image: &Image) -> f64 {
    let scale = match image.depth() {
        Depth::Eight => 1.0,
        Depth::Sixteen => 1.0 / 257.0,
    };
    let (mut sum, mut count) = (0.0, 0usize);
    planes(image, |p, w, h| {
        if w < 3 || h < 3 {
            return;
        }
        let mut s = 0.0;
        for y in 1..h - 1 {
            for x in 1..w - 1 {
                let at = |dx: usize, dy: usize| p[(y + dy - 1) * w + x + dx - 1];
                let v = at(0, 0) - 2 * at(1, 0) + at(2, 0) - 2 * at(0, 1) + 4 * at(1, 1)
                    - 2 * at(2, 1)
                    + at(0, 2)
                    - 2 * at(1, 2)
                    + at(2, 2);
                s += f64::from(v.abs());
            }
        }
        sum += s * (std::f64::consts::PI / 2.0).sqrt() / (6.0 * ((w - 2) * (h - 2)) as f64);
        count += 1;
    });
    if count == 0 {
        0.0
    } else {
        sum / count as f64 * scale
    }
}

/// Traces of JPEG compression, from 0 (none) to 1: how strongly the
/// low-frequency DCT coefficients of the image's 8×8 blocks of luma sit on
/// the multiples of one quantization step, as they do in an image that
/// was saved as JPEG and decoded. Embedding in such an image moves them
/// off the lattice, which shows. Natural and never-compressed images score
/// near 0.
///
/// The grid is taken where JPEG puts it, from the top left: an image
/// cropped by other than a multiple of 8 hides its traces.
pub fn jpeg_history(image: &Image) -> f64 {
    let (w, h) = (image.width() as usize, image.height() as usize);
    if w < 8 || h < 8 {
        return 0.0;
    }
    let (range, n) = colors(image);
    let s = image.samples();
    let shift = match image.depth() {
        Depth::Eight => 0,
        Depth::Sixteen => 8,
    };
    // JFIF's luma, before rounding.
    let luma = |x: usize, y: usize| -> f64 {
        let at = |c: usize| f64::from(s.get((y * w + x) * n + c) >> shift);
        if range.len() >= 3 {
            0.299 * at(0) + 0.587 * at(1) + 0.114 * at(2)
        } else {
            at(0)
        }
    };
    // The basis rows for the AC positions read: (u, v) with u + v ≤ 2.
    const POSITIONS: [(usize, usize); 5] = [(1, 0), (0, 1), (1, 1), (2, 0), (0, 2)];
    let basis = |k: usize, x: usize| {
        let scale = if k == 0 { (0.125f64).sqrt() } else { 0.5 };
        scale * (((2 * x + 1) * k) as f64 * std::f64::consts::PI / 16.0).cos()
    };
    let mut coefs: Vec<Vec<f64>> = vec![Vec::new(); POSITIONS.len()];
    let mut block = [0.0f64; 64];
    for by in (0..h - 7).step_by(8) {
        for bx in (0..w - 7).step_by(8) {
            for y in 0..8 {
                for x in 0..8 {
                    block[y * 8 + x] = luma(bx + x, by + y) - 128.0;
                }
            }
            for (i, &(u, v)) in POSITIONS.iter().enumerate() {
                let mut c = 0.0;
                for y in 0..8 {
                    let by_ = basis(v, y);
                    for x in 0..8 {
                        c += block[y * 8 + x] * basis(u, x) * by_;
                    }
                }
                coefs[i].push(c);
            }
        }
    }
    // For each position, the step whose multiples hold the most of its
    // coefficients, beyond what chance gives; the median over positions.
    const TOLERANCE: f64 = 0.6;
    let mut scores: Vec<f64> = coefs
        .iter()
        .map(|cs| {
            let mut best = 0.0f64;
            for q in 3..=40 {
                let q = f64::from(q);
                let big: Vec<f64> = cs.iter().copied().filter(|c| c.abs() >= q / 2.0).collect();
                if big.len() < 50 {
                    continue;
                }
                let near = big
                    .iter()
                    .filter(|&&c| (c - q * (c / q).round()).abs() < TOLERANCE)
                    .count();
                let chance = 2.0 * TOLERANCE / q;
                let f = near as f64 / big.len() as f64;
                best = best.max((f - chance) / (1.0 - chance));
            }
            best
        })
        .collect();
    scores.sort_by(f64::total_cmp);
    scores[scores.len() / 2].max(0.0)
}

/// How many different colors (alpha included) the image has, counting up
/// to `limit`.
pub fn distinct_colors(image: &Image, limit: usize) -> usize {
    let n = image.channels().count();
    let s = image.samples();
    let mut seen = HashSet::new();
    for p in 0..s.len() / n {
        let mut key = 0u64;
        for c in 0..n {
            key = key << 16 | u64::from(s.get(p * n + c));
        }
        seen.insert(key);
        if seen.len() >= limit {
            break;
        }
    }
    seen.len()
}

/// A reason an image makes a poor cover.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Problem {
    /// Too little noise to hide changes in: flat, synthetic or denoised.
    Flat {
        /// [`noise`]'s estimate.
        noise: f64,
    },
    /// It was saved as JPEG: changes would move its DCT coefficients off
    /// their quantization lattice.
    JpegHistory {
        /// [`jpeg_history`]'s score.
        score: f64,
    },
    /// So few colors it was likely a palette image: new colors would show.
    FewColors {
        /// The number of colors.
        colors: usize,
    },
}

/// Below this noise (in 8-bit levels), a cover is [`Problem::Flat`].
pub const MIN_NOISE: f64 = 1.0;
/// Above this score, a cover is [`Problem::JpegHistory`].
pub const MAX_JPEG_HISTORY: f64 = 0.1;
/// At or below this many colors, a cover is [`Problem::FewColors`].
pub const MAX_PALETTE_COLORS: usize = 256;

/// Every reason `image` makes a poor cover; empty if none.
pub fn check_cover(image: &Image) -> Vec<Problem> {
    let mut problems = Vec::new();
    let colors = distinct_colors(image, MAX_PALETTE_COLORS + 1);
    if colors <= MAX_PALETTE_COLORS {
        problems.push(Problem::FewColors { colors });
    }
    let noise = noise(image);
    if noise < MIN_NOISE {
        problems.push(Problem::Flat { noise });
    }
    let score = jpeg_history(image);
    if score > MAX_JPEG_HISTORY {
        problems.push(Problem::JpegHistory { score });
    }
    problems
}

/// The upper regularized incomplete gamma function Q(a, x).
fn upper_gamma(a: f64, x: f64) -> f64 {
    if x <= 0.0 {
        return 1.0;
    }
    if x < a + 1.0 {
        // The series for P(a, x).
        let (mut sum, mut term, mut n) = (1.0 / a, 1.0 / a, a);
        for _ in 0..10_000 {
            n += 1.0;
            term *= x / n;
            sum += term;
            if term.abs() < sum.abs() * 1e-15 {
                break;
            }
        }
        1.0 - sum * (-x + a * x.ln() - ln_gamma(a)).exp()
    } else {
        // Lentz's continued fraction for Q(a, x).
        let tiny = 1e-300;
        let mut b = x + 1.0 - a;
        let mut c = 1.0 / tiny;
        let mut d = 1.0 / b;
        let mut h = d;
        for i in 1..10_000 {
            let an = -f64::from(i) * (f64::from(i) - a);
            b += 2.0;
            d = an * d + b;
            if d.abs() < tiny {
                d = tiny;
            }
            c = b + an / c;
            if c.abs() < tiny {
                c = tiny;
            }
            d = 1.0 / d;
            let delta = d * c;
            h *= delta;
            if (delta - 1.0).abs() < 1e-15 {
                break;
            }
        }
        (-x + a * x.ln() - ln_gamma(a)).exp() * h
    }
}

/// ln Γ(x) for x > 0 (Lanczos, g = 7).
fn ln_gamma(x: f64) -> f64 {
    const G: [f64; 9] = [
        0.999_999_999_999_809_9,
        676.520_368_121_885_1,
        -1_259.139_216_722_402_8,
        771.323_428_777_653_1,
        -176.615_029_162_140_6,
        12.507_343_278_686_905,
        -0.138_571_095_265_720_12,
        9.984_369_578_019_572e-6,
        1.505_632_735_149_311_6e-7,
    ];
    if x < 0.5 {
        // Reflection.
        let pi = std::f64::consts::PI;
        return (pi / (pi * x).sin()).ln() - ln_gamma(1.0 - x);
    }
    let x = x - 1.0;
    let mut a = G[0];
    let t = x + 7.5;
    for (i, &g) in G.iter().enumerate().skip(1) {
        a += g / (x + i as f64);
    }
    0.5 * (2.0 * std::f64::consts::PI).ln() + (x + 0.5) * t.ln() - t + a.ln()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gamma_functions() {
        // Γ(5) = 24, Γ(0.5) = √π.
        assert!((ln_gamma(5.0) - 24f64.ln()).abs() < 1e-12);
        assert!((ln_gamma(0.5) - std::f64::consts::PI.sqrt().ln()).abs() < 1e-12);
        // Q(1, x) = e^−x; the chi-square survival for 2 degrees of freedom.
        for x in [0.1, 1.0, 3.0, 10.0] {
            assert!((upper_gamma(1.0, x) - (-x).exp()).abs() < 1e-12, "{x}");
        }
        // χ² with 10 degrees of freedom: P(χ² > 18.307) = 0.05.
        assert!((upper_gamma(5.0, 18.307 / 2.0) - 0.05).abs() < 1e-4);
    }

    #[test]
    fn roots() {
        assert_eq!(smaller_root(1.0, -3.0, 2.0), Some(1.0));
        assert_eq!(smaller_root(0.0, 2.0, -1.0), Some(0.5));
        assert_eq!(smaller_root(1.0, 0.0, 1.0), None);
    }
}
