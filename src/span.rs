//! Index math behind the span functions: every result stays inside `0..=len`.
#![forbid(unsafe_code)]

use core::num::NonZeroUsize;

/// `(offset, len)` of a sub-range, relative to the original span.
pub type Range = (usize, usize);

/// The first `n` elements (all of them if `n > len`).
#[must_use]
pub fn first(len: usize, n: usize) -> Range {
    (0, n.min(len))
}

/// The last `n` elements (all of them if `n > len`).
#[must_use]
pub fn last(len: usize, n: usize) -> Range {
    let n = n.min(len);
    (len - n, n)
}

/// Drops `n` elements from the front (`front == true`) or the back.
#[must_use]
pub fn shrink(len: usize, n: usize, front: bool) -> Range {
    let n = n.min(len);
    (if front { n } else { 0 }, len - n)
}

/// At most `count` elements starting at `offset`.
#[must_use]
pub fn slice(len: usize, offset: usize, count: usize) -> Range {
    let (off, rest) = shrink(len, offset, true);
    (off, count.min(rest))
}

/// Element count after reinterpreting `len` elements of `from` bytes as
/// elements of `to` bytes; a partial trailing element is dropped. Wraps on
/// overflow, like upstream's C.
#[must_use]
pub fn convert_len(len: usize, from: NonZeroUsize, to: NonZeroUsize) -> usize {
    let (from, to) = (from.get(), to.get());
    if from >= to {
        len.wrapping_mul(from / to)
    } else {
        len / (to / from)
    }
}

#[cfg(test)]
#[expect(clippy::missing_panics_doc, reason = "tests panic on failure")]
mod tests {
    use super::*;

    fn nz(n: usize) -> NonZeroUsize {
        NonZeroUsize::new(n).unwrap()
    }

    #[test]
    fn ranges_stay_in_bounds() {
        assert_eq!(first(5, 9), (0, 5));
        assert_eq!(last(5, 2), (3, 2));
        assert_eq!(shrink(5, 2, true), (2, 3));
        assert_eq!(shrink(5, 9, false), (0, 0));
        assert_eq!(slice(5, 1, 9), (1, 4));
        assert_eq!(slice(5, 9, 1), (5, 0));
    }

    #[test]
    fn conversions() {
        assert_eq!(convert_len(3, nz(2), nz(1)), 6);
        assert_eq!(convert_len(7, nz(1), nz(4)), 1);
        assert_eq!(convert_len(3, nz(8), nz(4)), 6);
        assert_eq!(convert_len(usize::MAX, nz(2), nz(1)), usize::MAX - 1);
    }
}
