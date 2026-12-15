//! Integer formatting/base detection and byte-string searching.
#![forbid(unsafe_code)]

const DIGITS: &[u8; 36] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ";

pub fn base_is_valid(base: u32) -> bool {
    (2..=36).contains(&base)
}

/// Number of digits of `value` in `base`. Requires a valid base.
pub fn width_u(mut value: u64, base: u32) -> usize {
    let mut width = 1;
    value /= u64::from(base);
    while value != 0 {
        width += 1;
        value /= u64::from(base);
    }
    width
}

/// Width of `value` written as an optional `-` followed by its magnitude.
pub fn width_i(value: i64, base: u32) -> usize {
    usize::from(value < 0) + width_u(value.unsigned_abs(), base)
}

/// Fills all of `dest` with the low `dest.len()` digits of `value`.
fn write_digits(mut value: u64, base: u32, dest: &mut [u8]) {
    for byte in dest.iter_mut().rev() {
        *byte = DIGITS[(value % u64::from(base)) as usize];
        value /= u64::from(base);
    }
}

/// Writes `value` at the start of `dest`; returns the bytes written, or
/// `None` (nothing written) when `dest` is too small.
pub fn format_u(value: u64, base: u32, dest: &mut [u8]) -> Option<usize> {
    let width = width_u(value, base);
    write_digits(value, base, dest.get_mut(..width)?);
    Some(width)
}

/// Like [`format_u`]. Negative values are written as `-` + magnitude in
/// every base (upstream wrote the two's complement past the buffer).
pub fn format_i(value: i64, base: u32, dest: &mut [u8]) -> Option<usize> {
    let width = width_i(value, base);
    let out = dest.get_mut(..width)?;
    if value < 0 {
        out[0] = b'-';
        write_digits(value.unsigned_abs(), base, &mut out[1..]);
    } else {
        write_digits(value.unsigned_abs(), base, out);
    }
    Some(width)
}

#[derive(Debug, PartialEq, Eq)]
pub enum BaseError {
    Empty,
    NotANumber,
}

/// Detects the base from a prefix (`0x`, `0b`, `0o`, leading `0` = octal).
/// Returns `(base, prefix_len)`.
pub fn int_base(s: &[u8]) -> Result<(u32, usize), BaseError> {
    match s {
        [] => Err(BaseError::Empty),
        [b'-', d, ..] if d.is_ascii_digit() => Ok((10, 0)),
        [b'-', ..] => Err(BaseError::NotANumber),
        [b'0', d, ..] if d.is_ascii_digit() => Ok((8, 1)),
        [b'0', b'x' | b'X', ..] => Ok((16, 2)),
        [b'0', b'b' | b'B', ..] => Ok((2, 2)),
        [b'0', b'o', ..] => Ok((8, 2)),
        [d, ..] if d.is_ascii_digit() => Ok((10, 0)),
        _ => Err(BaseError::NotANumber),
    }
}

/// An empty prefix never matches.
pub fn starts_with(s: &[u8], prefix: &[u8]) -> bool {
    !prefix.is_empty() && s.starts_with(prefix)
}

/// An empty suffix never matches.
pub fn ends_with(s: &[u8], suffix: &[u8]) -> bool {
    !suffix.is_empty() && s.ends_with(suffix)
}

pub fn find(s: &[u8], sub: &[u8]) -> Option<usize> {
    if sub.is_empty() {
        return None;
    }
    s.windows(sub.len()).position(|w| w == sub)
}

pub fn rfind(s: &[u8], sub: &[u8]) -> Option<usize> {
    if sub.is_empty() {
        return None;
    }
    s.windows(sub.len()).rposition(|w| w == sub)
}

/// Position of the first byte for which `pattern.contains(byte) == wanted`.
/// An empty pattern never matches.
pub fn find_first(s: &[u8], pattern: &[u8], wanted: bool) -> Option<usize> {
    if pattern.is_empty() {
        return None;
    }
    s.iter().position(|c| pattern.contains(c) == wanted)
}

/// Like [`find_first`], searching from the end.
pub fn find_last(s: &[u8], pattern: &[u8], wanted: bool) -> Option<usize> {
    if pattern.is_empty() {
        return None;
    }
    s.iter().rposition(|c| pattern.contains(c) == wanted)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fmt_i(v: i64, base: u32, cap: usize) -> Option<String> {
        let mut buf = vec![b'.'; cap];
        let n = format_i(v, base, &mut buf)?;
        assert!(buf[n..].iter().all(|&b| b == b'.'), "wrote past width");
        Some(String::from_utf8(buf[..n].to_vec()).unwrap())
    }

    #[test]
    fn formats_ints() {
        assert_eq!(fmt_i(-20, 10, 8).as_deref(), Some("-20"));
        assert_eq!(fmt_i(0, 2, 8).as_deref(), Some("0"));
        assert_eq!(fmt_i(255, 16, 8).as_deref(), Some("FF"));
        assert_eq!(fmt_i(i64::MIN, 10, 32).as_deref(), Some("-9223372036854775808"));
        assert_eq!(fmt_i(-12345, 10, 2), None);
    }

    /// Upstream wrote 16 bytes into a 2-byte buffer here.
    #[test]
    fn negative_non_decimal_stays_in_buffer() {
        assert_eq!(fmt_i(-1, 16, 2).as_deref(), Some("-1"));
        assert_eq!(fmt_i(-5, 2, 4).as_deref(), Some("-101"));
        assert_eq!(fmt_i(-5, 2, 3), None);
    }

    #[test]
    fn widths_match_formatting_in_every_base() {
        for base in 2..=36 {
            for v in [0, 1, -1, 35, -36, i64::MAX, i64::MIN] {
                let mut buf = [0u8; 80];
                assert_eq!(format_i(v, base, &mut buf), Some(width_i(v, base)));
            }
        }
    }

    #[test]
    fn detects_base() {
        assert_eq!(int_base(b"0x1F"), Ok((16, 2)));
        assert_eq!(int_base(b"0B1"), Ok((2, 2)));
        assert_eq!(int_base(b"0o7"), Ok((8, 2)));
        assert_eq!(int_base(b"017"), Ok((8, 1)));
        assert_eq!(int_base(b"0"), Ok((10, 0)));
        assert_eq!(int_base(b"0z"), Ok((10, 0)));
        assert_eq!(int_base(b"-1"), Ok((10, 0)));
        assert_eq!(int_base(b"-"), Err(BaseError::NotANumber));
        assert_eq!(int_base(b"\xff"), Err(BaseError::NotANumber));
        assert_eq!(int_base(b""), Err(BaseError::Empty));
    }

    #[test]
    fn searches() {
        assert_eq!(find(b"abcabc", b"bc"), Some(1));
        assert_eq!(rfind(b"abcabc", b"bc"), Some(4));
        assert_eq!(find(b"abc", b""), None);
        assert_eq!(find(b"ab", b"abc"), None);
        assert_eq!(find_first(b"hello", b"lo", true), Some(2));
        assert_eq!(find_first(b"hello", b"he", false), Some(2));
        assert_eq!(find_last(b"hello", b"l", true), Some(3));
        assert_eq!(find_last(b"hello", b"o", false), Some(3));
        assert_eq!(find_last(b"hello", b"", false), None);
    }
}
