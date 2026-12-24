//! Row filters (PNG §9): each row is stored as differences from its
//! neighbours, by one of five rules chosen per row.

/// Undoes filter `kind` on `row`, given the row above (`prev`, zeros for
/// the first row) and the bytes per complete pixel (`bpp`, at least 1).
/// `false` if `kind` isn't a filter.
pub(crate) fn unfilter(kind: u8, row: &mut [u8], prev: &[u8], bpp: usize) -> bool {
    if kind > 4 {
        return false;
    }
    // Each pixel size PNG has, so the compiler can keep a pixel in
    // registers and unroll across its bytes.
    match bpp {
        1 => unfilter_n::<1>(kind, row, prev),
        2 => unfilter_n::<2>(kind, row, prev),
        3 => unfilter_n::<3>(kind, row, prev),
        4 => unfilter_n::<4>(kind, row, prev),
        6 => unfilter_n::<6>(kind, row, prev),
        _ => unfilter_n::<8>(kind, row, prev),
    }
    true
}

/// [`unfilter`] for `N` bytes a pixel; `row` and `prev` are whole pixels.
fn unfilter_n<const N: usize>(kind: u8, row: &mut [u8], prev: &[u8]) {
    let (row, _) = row.as_chunks_mut::<N>();
    let (prev, _) = prev.as_chunks::<N>();
    let mut a = [0u8; N];
    match kind {
        1 => {
            for px in row {
                for k in 0..N {
                    px[k] = px[k].wrapping_add(a[k]);
                }
                a = *px;
            }
        }
        2 => {
            for (px, up) in row.iter_mut().zip(prev) {
                for k in 0..N {
                    px[k] = px[k].wrapping_add(up[k]);
                }
            }
        }
        3 => {
            for (px, up) in row.iter_mut().zip(prev) {
                for k in 0..N {
                    let avg = ((u16::from(a[k]) + u16::from(up[k])) >> 1) as u8;
                    px[k] = px[k].wrapping_add(avg);
                }
                a = *px;
            }
        }
        4 => {
            let mut c = [0u8; N];
            for (px, up) in row.iter_mut().zip(prev) {
                for k in 0..N {
                    px[k] = px[k].wrapping_add(paeth(a[k], up[k], c[k]));
                }
                a = *px;
                c = *up;
            }
        }
        _ => {}
    }
}

/// Writes `row` filtered by `kind` to `out` (as long as `row`).
pub(crate) fn filter(kind: u8, row: &[u8], prev: &[u8], bpp: usize, out: &mut [u8]) {
    for i in 0..row.len() {
        let a = if i >= bpp { row[i - bpp] } else { 0 };
        let b = prev[i];
        let c = if i >= bpp { prev[i - bpp] } else { 0 };
        let pred = match kind {
            0 => 0,
            1 => a,
            2 => b,
            3 => ((a as u16 + b as u16) / 2) as u8,
            _ => paeth(a, b, c),
        };
        out[i] = row[i].wrapping_sub(pred);
    }
}

/// The Paeth predictor: whichever of left, above and upper left is
/// nearest to left + above − upper left (ties in that order).
#[inline]
fn paeth(a: u8, b: u8, c: u8) -> u8 {
    // The distances from p = a + b − c, written without p.
    let (a16, b16, c16) = (i16::from(a), i16::from(b), i16::from(c));
    let (pa, pb, pc) = (
        (b16 - c16).abs(),
        (a16 - c16).abs(),
        (a16 + b16 - 2 * c16).abs(),
    );
    if pa <= pb && pa <= pc {
        a
    } else if pb <= pc {
        b
    } else {
        c
    }
}
