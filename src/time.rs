//! Conversion of a timestamp in `to_sec` units into seconds + nanoseconds.
#![forbid(unsafe_code)]

use crate::ratio::{self, NS, ONE, Ratio};
use core::cmp::Ordering;

const NS_PER_SEC: u64 = 1_000_000_000;

fn stamp_to_ns(stamp: u64, to_sec: Ratio) -> Option<u64> {
    if ratio::compare(to_sec, NS)? == Ordering::Equal {
        return Some(stamp);
    }
    ratio::apply_u64(ratio::reduce(ratio::div(to_sec, NS)?), stamp)
}

/// `(tv_sec, tv_nsec)` for `stamp * to_sec` seconds.
///
/// Returns `None` on overflow or when `to_sec.den == 0`. Upstream reported
/// success even when the nanosecond conversion overflowed.
#[must_use]
pub fn timespec_from(stamp: u64, to_sec: Ratio) -> Option<(i64, i64)> {
    if ratio::ge(to_sec, ONE) {
        let sec = i64::try_from(ratio::apply_u64(to_sec, stamp)?).ok()?;
        return Some((sec, 0));
    }
    let ns = stamp_to_ns(stamp, to_sec)?;
    Some((
        i64::try_from(ns / NS_PER_SEC).ok()?,
        i64::try_from(ns % NS_PER_SEC).ok()?,
    ))
}

#[cfg(test)]
#[expect(clippy::missing_panics_doc, reason = "tests panic on failure")]
mod tests {
    use super::*;

    #[test]
    fn converts() {
        assert_eq!(
            timespec_from(1500, Ratio { num: 1, den: 1000 }),
            Some((1, 500_000_000))
        );
        assert_eq!(timespec_from(3, Ratio { num: 60, den: 1 }), Some((180, 0)));
        assert_eq!(timespec_from(42, NS), Some((0, 42)));
    }

    /// Upstream returned true with the stamp left unconverted.
    #[test]
    fn reports_overflow() {
        assert_eq!(timespec_from(u64::MAX, Ratio { num: 1, den: 1000 }), None);
        assert_eq!(timespec_from(u64::MAX, Ratio { num: 2, den: 1 }), None);
    }
}
