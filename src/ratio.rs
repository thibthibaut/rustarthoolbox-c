//! Rational numbers on `u32`, every operation overflow-checked.
#![forbid(unsafe_code)]

use core::cmp::Ordering;

/// A ratio `num / den`. Same layout as `struct atb_Ratio`.
///
/// `den == 0` is representable (upstream's [`inv`] of a zero numerator
/// produces it); functions that would divide by it return `None`.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ratio {
    /// Numerator.
    pub num: u32,
    /// Denominator.
    pub den: u32,
}

/// `1 / 1`.
pub const ONE: Ratio = Ratio { num: 1, den: 1 };
/// `1 / 1_000_000_000`.
pub const NS: Ratio = Ratio {
    num: 1,
    den: 1_000_000_000,
};

fn gcd(mut a: u32, mut b: u32) -> u32 {
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}

fn same_denominator(l: Ratio, r: Ratio) -> Option<(Ratio, Ratio)> {
    if l.den == r.den {
        return Some((l, r));
    }
    let den = l.den.checked_mul(r.den)?;
    Some((
        Ratio {
            num: l.num.checked_mul(r.den)?,
            den,
        },
        Ratio {
            num: r.num.checked_mul(l.den)?,
            den,
        },
    ))
}

/// `value * num / den`. On overflow falls back to `value / den * num`, which
/// loses precision, as upstream does.
///
/// Returns `None` when `den == 0` or when both forms overflow.
#[must_use]
pub fn apply_u64(r: Ratio, value: u64) -> Option<u64> {
    let (num, den) = (u64::from(r.num), u64::from(r.den));
    match value.checked_mul(num) {
        Some(v) => v.checked_div(den),
        None => value.checked_div(den)?.checked_mul(num),
    }
}

/// See [`apply_u64`].
#[must_use]
pub fn apply_u32(r: Ratio, value: u32) -> Option<u32> {
    match value.checked_mul(r.num) {
        Some(v) => v.checked_div(r.den),
        None => value.checked_div(r.den)?.checked_mul(r.num),
    }
}

/// See [`apply_u64`]; also `None` when the result does not fit in `u16`.
#[must_use]
pub fn apply_u16(r: Ratio, value: u16) -> Option<u16> {
    apply_u32(r, value.into()).and_then(|v| u16::try_from(v).ok())
}

/// See [`apply_u64`]; also `None` when the result does not fit in `u8`.
#[must_use]
pub fn apply_u8(r: Ratio, value: u8) -> Option<u8> {
    apply_u32(r, value.into()).and_then(|v| u8::try_from(v).ok())
}

/// Swaps numerator and denominator. A zero numerator gives `den == 0`, which
/// upstream (and its tests) accept as a value.
#[must_use]
pub fn inv(r: Ratio) -> Ratio {
    Ratio {
        num: r.den,
        den: r.num,
    }
}

/// Divides both terms by their GCD; ratios with a zero term are unchanged.
#[must_use]
pub fn reduce(r: Ratio) -> Ratio {
    if r.num == 0 || r.den == 0 {
        return r;
    }
    let g = gcd(r.num, r.den);
    Ratio {
        num: r.num / g,
        den: r.den / g,
    }
}

/// `l + r`, or `None` on overflow.
#[must_use]
pub fn add(l: Ratio, r: Ratio) -> Option<Ratio> {
    let (l, r) = same_denominator(l, r)?;
    Some(Ratio {
        num: l.num.checked_add(r.num)?,
        den: l.den,
    })
}

/// `l - r`, or `None` on overflow or when the result would be negative.
#[must_use]
pub fn sub(l: Ratio, r: Ratio) -> Option<Ratio> {
    let (l, r) = same_denominator(l, r)?;
    Some(Ratio {
        num: l.num.checked_sub(r.num)?,
        den: l.den,
    })
}

/// `l * r`, or `None` on overflow.
#[must_use]
pub fn mul(l: Ratio, r: Ratio) -> Option<Ratio> {
    Some(Ratio {
        num: l.num.checked_mul(r.num)?,
        den: l.den.checked_mul(r.den)?,
    })
}

/// `l / r`, or `None` on overflow.
#[must_use]
pub fn div(l: Ratio, r: Ratio) -> Option<Ratio> {
    mul(l, inv(r))
}

/// Compares `l / r` against 1, retrying with reduced operands on overflow.
#[must_use]
pub fn compare(l: Ratio, r: Ratio) -> Option<Ordering> {
    let q = div(l, r).or_else(|| div(reduce(l), reduce(r)))?;
    Some(q.num.cmp(&q.den))
}

/// `l >= r`; `false` when the comparison overflows.
#[must_use]
pub fn ge(l: Ratio, r: Ratio) -> bool {
    compare(l, r).is_some_and(|o| o != Ordering::Less)
}

#[cfg(test)]
#[expect(clippy::missing_panics_doc, reason = "tests panic on failure")]
mod tests {
    use super::*;

    const fn r(num: u32, den: u32) -> Ratio {
        Ratio { num, den }
    }

    #[test]
    fn arithmetic() {
        assert_eq!(add(r(1, 2), r(1, 3)), Some(r(5, 6)));
        assert_eq!(sub(r(1, 2), r(1, 3)), Some(r(1, 6)));
        assert_eq!(sub(r(1, 3), r(1, 2)), None);
        assert_eq!(mul(r(2, 3), r(3, 4)), Some(r(6, 12)));
        assert_eq!(div(r(1, 2), r(1, 2)), Some(r(2, 2)));
        assert_eq!(mul(r(u32::MAX, 1), r(2, 1)), None);
        assert_eq!(reduce(r(6, 12)), r(1, 2));
        assert_eq!(reduce(r(0, 12)), r(0, 12));
    }

    #[test]
    fn compare_falls_back_to_reduced() {
        assert_eq!(compare(r(1, 2), r(1, 3)), Some(Ordering::Greater));
        // Direct division overflows, the reduced one does not.
        assert_eq!(
            compare(r(u32::MAX - 1, 2), r(u32::MAX - 1, 2)),
            Some(Ordering::Equal)
        );
    }

    #[test]
    fn apply_falls_back_on_overflow() {
        assert_eq!(apply_u64(r(1000, 1), 7), Some(7000));
        assert_eq!(apply_u64(r(3, 2), u64::MAX), None);
        assert_eq!(apply_u64(r(2, 4), u64::MAX), Some(u64::MAX / 4 * 2));
        assert_eq!(apply_u32(r(2, 4), u32::MAX), Some(u32::MAX / 4 * 2));
        assert_eq!(apply_u8(r(2, 1), 200), None);
    }

    #[test]
    fn apply_with_zero_den_is_none() {
        assert_eq!(apply_u64(r(1, 0), 7), None);
        assert_eq!(apply_u32(r(1, 0), u32::MAX), None);
    }
}
