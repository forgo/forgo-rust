//! Growing the document's arrays to what the whole text will need, judged
//! by the share parsed so far, rather than doubling: less memory held, and
//! fewer copies.

/// Make room in `v` for `extra` more. A full vector grows to what the
/// share of the text parsed so far (`progress`: bytes parsed, of how many)
/// suggests the whole needs, and an eighth more: at least by a quarter, at
/// most fourfold.
#[inline(always)]
pub(crate) fn room<T>(v: &mut Vec<T>, extra: usize, progress: (usize, usize)) {
    if v.capacity() - v.len() < extra {
        grow(v, extra, progress);
    }
}

#[cold]
#[inline(never)]
fn grow<T>(v: &mut Vec<T>, extra: usize, progress: (usize, usize)) {
    let len = v.len();
    v.reserve_exact(grown(len, extra, progress) - len);
}

/// [`room`] for text.
#[inline(always)]
pub(crate) fn room_text(s: &mut String, extra: usize, progress: (usize, usize)) {
    if s.capacity() - s.len() < extra {
        grow_text(s, extra, progress);
    }
}

#[cold]
#[inline(never)]
fn grow_text(s: &mut String, extra: usize, progress: (usize, usize)) {
    let len = s.len();
    s.reserve_exact(grown(len, extra, progress) - len);
}

/// What a full vector of `len` grows to (see [`room`]).
fn grown(len: usize, extra: usize, (parsed, size): (usize, usize)) -> usize {
    let guess = if parsed > 0 && parsed < size {
        (len as u128 * size as u128 * 9 / (8 * parsed as u128)) as usize
    } else {
        0
    };
    guess
        .min(4 * len + 64)
        .max(len + len / 4 + 16)
        .max(len + extra)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grows_by_progress() {
        // A quarter parsed with 100: the whole needs about 450.
        assert_eq!(grown(100, 1, (250, 1000)), 450);
        // At least by a quarter, at most fourfold, always enough.
        assert_eq!(grown(100, 1, (990, 1000)), 141);
        assert_eq!(grown(100, 1, (1, 1000)), 464);
        assert_eq!(grown(0, 1, (0, 1000)), 16);
        assert_eq!(grown(10, 500, (500, 1000)), 510);
        let mut v: Vec<u8> = Vec::new();
        room(&mut v, 3, (0, 10));
        assert!(v.capacity() >= 16);
    }
}
