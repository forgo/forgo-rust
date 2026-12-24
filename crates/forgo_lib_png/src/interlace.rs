//! Adam7 interlacing (PNG §8.2): seven passes over the image, each of
//! the pixels on a grid.

/// The passes' grids: first column, first row, column step, row step.
pub(crate) const ADAM7: [(usize, usize, usize, usize); 7] = [
    (0, 0, 8, 8),
    (4, 0, 8, 8),
    (0, 4, 4, 8),
    (2, 0, 4, 4),
    (0, 2, 2, 4),
    (1, 0, 2, 2),
    (0, 1, 1, 2),
];

/// How many passes.
pub(crate) const PASSES: usize = 7;

/// Pass `pass`'s width and height, for an image of `width` × `height`.
pub(crate) fn pass_size(pass: usize, width: usize, height: usize) -> (usize, usize) {
    let (x0, y0, dx, dy) = ADAM7[pass];
    let along = |n: usize, start: usize, step: usize| {
        if n > start {
            (n - start).div_ceil(step)
        } else {
            0
        }
    };
    (along(width, x0, dx), along(height, y0, dy))
}
