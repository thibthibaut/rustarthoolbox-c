//! Index math behind the span functions: every result stays inside `0..=len`.
#![forbid(unsafe_code)]

/// `(offset, len)` of the sub-range, relative to the original span.
pub type Range = (usize, usize);

pub fn first(len: usize, n: usize) -> Range {
    (0, n.min(len))
}

pub fn last(len: usize, n: usize) -> Range {
    let n = n.min(len);
    (len - n, n)
}

/// Drops `n` elements from the front (`front == true`) or the back.
pub fn shrink(len: usize, n: usize, front: bool) -> Range {
    let n = n.min(len);
    (if front { n } else { 0 }, len - n)
}

pub fn slice(len: usize, offset: usize, count: usize) -> Range {
    let (off, rest) = shrink(len, offset, true);
    (off, count.min(rest))
}

/// Element count after reinterpreting `len` elements of `from` bytes as
/// elements of `to` bytes; a partial trailing element is dropped.
pub fn convert_len(len: usize, from: usize, to: usize) -> usize {
    if from >= to { len * (from / to) } else { len / (to / from) }
}

#[cfg(test)]
mod tests {
    use super::*;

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
        assert_eq!(convert_len(3, 2, 1), 6);
        assert_eq!(convert_len(7, 1, 4), 1);
        assert_eq!(convert_len(3, 8, 4), 6);
    }
}
