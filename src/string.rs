//! Integer formatting, base detection and byte-string searching.
#![forbid(unsafe_code)]

const DIGITS: &[u8; 36] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ";

/// A numeric base in `2..=36`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Base(u8);

impl Base {
    /// Base 2.
    pub const BIN: Self = Self(2);
    /// Base 8.
    pub const OCT: Self = Self(8);
    /// Base 10.
    pub const DEC: Self = Self(10);
    /// Base 16.
    pub const HEX: Self = Self(16);

    /// `None` unless `radix` is in `2..=36`.
    #[must_use]
    pub fn new(radix: u32) -> Option<Self> {
        u8::try_from(radix)
            .ok()
            .filter(|r| (2..=36).contains(r))
            .map(Self)
    }

    /// The radix, in `2..=36`.
    #[must_use]
    pub const fn get(self) -> u8 {
        self.0
    }

    fn wide(self) -> u64 {
        u64::from(self.0)
    }
}

/// Number of digits of `value` in `base`.
#[must_use]
pub fn width_u(value: u64, base: Base) -> usize {
    // Bits needed to write `value` (at least one digit, even for 0).
    let bits = (u64::BITS - (value | 1).leading_zeros()) as usize;
    match base.0 {
        2 => bits,
        8 => bits.div_ceil(3),
        16 => bits.div_ceil(4),
        10 => value.checked_ilog10().map_or(1, |log| log as usize + 1),
        _ => width_radix(value, base.wide()),
    }
}

/// Digit count by repeated division, for any radix >= 2.
fn width_radix(mut value: u64, radix: u64) -> usize {
    let mut width = 1;
    value /= radix;
    while value != 0 {
        width += 1;
        value /= radix;
    }
    width
}

/// Width of `value` written as an optional `-` followed by its magnitude.
#[must_use]
pub fn width_i(value: i64, base: Base) -> usize {
    usize::from(value < 0) + width_u(value.unsigned_abs(), base)
}

/// Fills all of `dest` with the low `dest.len()` digits of `value`. The
/// common bases get their own copy so the divisor is a constant (a shift or
/// a multiply instead of a hardware division).
fn write_digits(value: u64, base: Base, dest: &mut [u8]) {
    match base.0 {
        2 => write_radix::<2>(value, dest),
        8 => write_radix::<8>(value, dest),
        10 => write_radix::<10>(value, dest),
        16 => write_radix::<16>(value, dest),
        _ => write_radix_dyn(value, base.wide(), dest),
    }
}

fn write_radix<const RADIX: u64>(value: u64, dest: &mut [u8]) {
    write_radix_dyn(value, RADIX, dest);
}

#[expect(
    clippy::inline_always,
    reason = "must inline into `write_radix` so the radix is a constant"
)]
#[inline(always)]
fn write_radix_dyn(mut value: u64, radix: u64, dest: &mut [u8]) {
    for byte in dest.iter_mut().rev() {
        #[expect(
            clippy::cast_possible_truncation,
            reason = "a remainder of division by base is < 36"
        )]
        let digit = (value % radix) as usize;
        #[expect(clippy::indexing_slicing, reason = "digit < base <= 36 = DIGITS.len()")]
        let ascii = DIGITS[digit];
        *byte = ascii;
        value /= radix;
    }
}

/// Writes `value` into exactly `dest`, which must be [`width_u`] long.
pub fn write_u(value: u64, base: Base, dest: &mut [u8]) {
    write_digits(value, base, dest);
}

/// Writes `value` into exactly `dest`, which must be [`width_i`] long.
pub fn write_i(value: i64, base: Base, dest: &mut [u8]) {
    match dest.split_first_mut() {
        Some((sign, digits)) if value < 0 => {
            *sign = b'-';
            write_digits(value.unsigned_abs(), base, digits);
        }
        _ => write_digits(value.unsigned_abs(), base, dest),
    }
}

/// Writes `value` at the start of `dest` and returns the bytes written, or
/// `None` (nothing written) when `dest` is too small.
#[must_use]
pub fn format_u(value: u64, base: Base, dest: &mut [u8]) -> Option<usize> {
    let width = width_u(value, base);
    write_u(value, base, dest.get_mut(..width)?);
    Some(width)
}

/// Like [`format_u`]. Negative values are written as `-` + magnitude in
/// every base (upstream wrote the two's complement past the buffer).
#[must_use]
pub fn format_i(value: i64, base: Base, dest: &mut [u8]) -> Option<usize> {
    let width = width_i(value, base);
    write_i(value, base, dest.get_mut(..width)?);
    Some(width)
}

/// Why [`int_base`] rejected its input.
#[derive(Debug, PartialEq, Eq)]
pub enum BaseError {
    /// The input is empty.
    Empty,
    /// The input does not start like a number.
    NotANumber,
}

/// Detects the base from a prefix (`0x`, `0b`, `0o`, leading `0` = octal)
/// and returns it with the prefix length.
///
/// # Errors
///
/// [`BaseError::Empty`] for an empty input, [`BaseError::NotANumber`] when it
/// starts with neither a digit nor `-` followed by a digit.
pub fn int_base(s: &[u8]) -> Result<(Base, usize), BaseError> {
    match s {
        [] => Err(BaseError::Empty),
        [b'-', d, ..] if d.is_ascii_digit() => Ok((Base::DEC, 0)),
        [b'-', ..] => Err(BaseError::NotANumber),
        [b'0', d, ..] if d.is_ascii_digit() => Ok((Base::OCT, 1)),
        [b'0', b'x' | b'X', ..] => Ok((Base::HEX, 2)),
        [b'0', b'b' | b'B', ..] => Ok((Base::BIN, 2)),
        [b'0', b'o', ..] => Ok((Base::OCT, 2)),
        [d, ..] if d.is_ascii_digit() => Ok((Base::DEC, 0)),
        _ => Err(BaseError::NotANumber),
    }
}

/// `s` starts with `prefix`; an empty prefix never matches.
#[must_use]
pub fn starts_with(s: &[u8], prefix: &[u8]) -> bool {
    !prefix.is_empty() && s.starts_with(prefix)
}

/// `s` ends with `suffix`; an empty suffix never matches.
#[must_use]
pub fn ends_with(s: &[u8], suffix: &[u8]) -> bool {
    !suffix.is_empty() && s.ends_with(suffix)
}

/// Position of the first occurrence of `sub`; an empty `sub` never matches.
#[must_use]
pub fn find(s: &[u8], sub: &[u8]) -> Option<usize> {
    if sub.is_empty() {
        return None;
    }
    s.windows(sub.len()).position(|w| w == sub)
}

/// Position of the last occurrence of `sub`; an empty `sub` never matches.
#[must_use]
pub fn rfind(s: &[u8], sub: &[u8]) -> Option<usize> {
    if sub.is_empty() {
        return None;
    }
    s.windows(sub.len()).rposition(|w| w == sub)
}

/// Position of the first byte for which `pattern.contains(byte) == wanted`.
/// An empty pattern never matches.
#[must_use]
pub fn find_first(s: &[u8], pattern: &[u8], wanted: bool) -> Option<usize> {
    if pattern.is_empty() {
        return None;
    }
    s.iter().position(|c| pattern.contains(c) == wanted)
}

/// Like [`find_first`], searching from the end.
#[must_use]
pub fn find_last(s: &[u8], pattern: &[u8], wanted: bool) -> Option<usize> {
    if pattern.is_empty() {
        return None;
    }
    s.iter().rposition(|c| pattern.contains(c) == wanted)
}

#[cfg(test)]
#[expect(clippy::missing_panics_doc, reason = "tests panic on failure")]
mod tests {
    use super::*;

    fn fmt_i(v: i64, base: Base, cap: usize) -> Option<String> {
        let mut buf = vec![b'.'; cap];
        let n = format_i(v, base, &mut buf)?;
        assert!(buf[n..].iter().all(|&b| b == b'.'), "wrote past width");
        Some(String::from_utf8(buf[..n].to_vec()).unwrap())
    }

    #[test]
    fn base_range() {
        assert_eq!(Base::new(1), None);
        assert_eq!(Base::new(37), None);
        assert_eq!(Base::new(256 + 10), None);
        assert_eq!(Base::new(36).map(Base::get), Some(36));
    }

    #[test]
    fn formats_ints() {
        assert_eq!(fmt_i(-20, Base::DEC, 8).as_deref(), Some("-20"));
        assert_eq!(fmt_i(0, Base::BIN, 8).as_deref(), Some("0"));
        assert_eq!(fmt_i(255, Base::HEX, 8).as_deref(), Some("FF"));
        assert_eq!(
            fmt_i(i64::MIN, Base::DEC, 32).as_deref(),
            Some("-9223372036854775808")
        );
        assert_eq!(fmt_i(-12345, Base::DEC, 2), None);
    }

    /// Upstream wrote 16 bytes into a 2-byte buffer here.
    #[test]
    fn negative_non_decimal_stays_in_buffer() {
        assert_eq!(fmt_i(-1, Base::HEX, 2).as_deref(), Some("-1"));
        assert_eq!(fmt_i(-5, Base::BIN, 4).as_deref(), Some("-101"));
        assert_eq!(fmt_i(-5, Base::BIN, 3), None);
    }

    #[test]
    fn widths_match_formatting_in_every_base() {
        for base in (2..=36).filter_map(Base::new) {
            for v in [0, 1, -1, 35, -36, i64::MAX, i64::MIN] {
                let mut buf = [0u8; 80];
                assert_eq!(format_i(v, base, &mut buf), Some(width_i(v, base)));
            }
        }
    }

    #[test]
    fn detects_base() {
        assert_eq!(int_base(b"0x1F"), Ok((Base::HEX, 2)));
        assert_eq!(int_base(b"0B1"), Ok((Base::BIN, 2)));
        assert_eq!(int_base(b"0o7"), Ok((Base::OCT, 2)));
        assert_eq!(int_base(b"017"), Ok((Base::OCT, 1)));
        assert_eq!(int_base(b"0"), Ok((Base::DEC, 0)));
        assert_eq!(int_base(b"0z"), Ok((Base::DEC, 0)));
        assert_eq!(int_base(b"-1"), Ok((Base::DEC, 0)));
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

    #[test]
    fn fast_paths_match_division() {
        let mut values = vec![0, 1, u64::MAX, u64::MAX - 1];
        for shift in 0..64 {
            let p = 1u64 << shift;
            values.extend([p - 1, p, p + 1]);
        }
        let mut ten = 1u64;
        while let Some(next) = ten.checked_mul(10) {
            values.extend([ten - 1, ten, ten + 1]);
            ten = next;
        }
        values.extend([ten - 1, ten, ten + 1]);
        for radix in 2..=36 {
            let base = Base::new(radix).unwrap();
            for &v in &values {
                let width = width_u(v, base);
                assert_eq!(width, width_radix(v, u64::from(radix)), "{v} base {radix}");
                let mut fast = [0u8; 64];
                let mut slow = [0u8; 64];
                write_u(v, base, &mut fast[..width]);
                write_radix_dyn(v, u64::from(radix), &mut slow[..width]);
                assert_eq!(fast, slow, "{v} base {radix}");
            }
        }
    }
}
