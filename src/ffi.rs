//! C ABI of `include/atb/*.h`. Only module allowed to use `unsafe`.
//!
//! Upstream's `assert()` preconditions are kept with the same messages, but
//! they are always on: a violated precondition aborts (panic = "abort")
//! instead of being undefined behaviour in release builds.

use core::ffi::{c_char, c_int, c_long, c_void};
use core::mem::size_of;
use core::ptr;

use crate::ratio::{self, Ratio};
use crate::{span, string, time};

/* errno ********************************************************************/

const EINVAL: i32 = 22;
const EDOM: i32 = 33;
const ENOMEM: i32 = 12;
#[cfg(target_vendor = "apple")]
const EOVERFLOW: i32 = 84;
#[cfg(target_os = "linux")]
const EOVERFLOW: i32 = 75;

/* error.h ******************************************************************/

/// `struct atb_Error`.
#[repr(C)]
pub struct Error {
    category: u8,
    code: i32,
}

const K_ATB_ERROR_GENERIC: u8 = 1;

/// `atb_GenericError_Set`: a NULL `err` means the error is ignored.
unsafe fn set_generic_error(err: *mut Error, code: i32) {
    // SAFETY: caller passes NULL or a valid, writable atb_Error.
    if let Some(err) = unsafe { err.as_mut() } {
        err.category = K_ATB_ERROR_GENERIC;
        err.code = code;
    }
}

/* span.h *******************************************************************/

/// `struct atb_Span_<T>` / `struct atb_StrSpan`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Span<T> {
    data: *mut T,
    size: usize,
}

/// `struct atb_View_<T>` / `struct atb_StrView`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct View<T> {
    data: *const T,
    size: usize,
}

/// `atb_View_Copy_Opt_t`: `unsigned truncate : 1; unsigned overlap : 1;`
/// shortcut: assumes bit-fields are allocated from the LSB (GCC/Clang on
/// little-endian targets), revisit for big-endian or MSVC.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct CopyOpt(u32);

const K_ATB_SPAN_SHRINK_FRONT: c_int = 0;
const K_ATB_SPAN_SHRINK_BACK: c_int = 1;

fn shrink_front(dir: c_int) -> bool {
    assert!(
        dir == K_ATB_SPAN_SHRINK_FRONT || dir == K_ATB_SPAN_SHRINK_BACK,
        "ATB_SPAN_SHRINK_DIR_IsValid(dir)"
    );
    dir == K_ATB_SPAN_SHRINK_FRONT
}

impl<T> View<T> {
    fn sub(self, (offset, size): span::Range) -> Self {
        // `offset <= self.size` (span.rs), so this stays in (or one past) the span.
        Self { data: self.data.wrapping_add(offset), size }
    }

    /// Bytes of a span whose validity was already asserted.
    ///
    /// SAFETY: `data` must point to `size` readable elements.
    unsafe fn bytes<'a>(self) -> &'a [u8] {
        unsafe { core::slice::from_raw_parts(self.data.cast(), self.size * size_of::<T>()) }
    }

    fn end_addr(self) -> usize {
        self.data as usize + self.size * size_of::<T>()
    }
}

impl<T> Span<T> {
    fn sub(self, range: span::Range) -> Self {
        let v = View { data: self.data.cast_const(), size: self.size }.sub(range);
        Self { data: v.data.cast_mut(), size: v.size }
    }
}

/// Bytes of a view that may be invalid (NULL) only when empty.
///
/// SAFETY: when non-NULL, `data` must point to `size` readable bytes.
unsafe fn bytes_or_empty<'a>(v: View<c_char>) -> &'a [u8] {
    if v.size == 0 {
        return &[];
    }
    assert!(!v.data.is_null(), "data != NULL");
    unsafe { v.bytes() }
}

/// Defines the out-of-line functions of `ATB_SPAN_DEFINE` for one struct.
macro_rules! span_fns {
    ($name:literal, $S:ident, $T:ty, $ptr:ty) => {
        #[unsafe(export_name = concat!($name, "_From"))]
        pub extern "C" fn from(data: $ptr, size: usize) -> $S<$T> {
            $S { data, size }
        }

        #[unsafe(export_name = concat!($name, "_IsValid"))]
        pub extern "C" fn is_valid(s: $S<$T>) -> bool {
            !s.data.is_null()
        }

        pub fn valid(s: $S<$T>) -> $S<$T> {
            assert!(is_valid(s), concat!($name, "_IsValid(span)"));
            s
        }

        pub fn view(s: $S<$T>) -> View<$T> {
            View { data: s.data as *const $T, size: s.size }
        }

        #[unsafe(export_name = concat!($name, "_SizeBytes"))]
        pub extern "C" fn size_bytes(s: $S<$T>) -> usize {
            valid(s).size * size_of::<$T>()
        }

        #[unsafe(export_name = concat!($name, "_IsOverlapping"))]
        pub extern "C" fn is_overlapping(l: $S<$T>, r: $S<$T>) -> bool {
            let (l, r) = (view(valid(l)), view(valid(r)));
            let (lo, hi) = if l.data >= r.data { (r, l) } else { (l, r) };
            lo.end_addr() > hi.data as usize
        }

        #[unsafe(export_name = concat!($name, "_First"))]
        pub extern "C" fn first(s: $S<$T>, n: usize) -> $S<$T> {
            valid(s).sub(span::first(s.size, n))
        }

        #[unsafe(export_name = concat!($name, "_Last"))]
        pub extern "C" fn last(s: $S<$T>, n: usize) -> $S<$T> {
            valid(s).sub(span::last(s.size, n))
        }

        #[unsafe(export_name = concat!($name, "_Shrink"))]
        pub extern "C" fn shrink(s: $S<$T>, n: usize, dir: c_int) -> $S<$T> {
            valid(s).sub(span::shrink(s.size, n, shrink_front(dir)))
        }

        #[unsafe(export_name = concat!($name, "_Slice"))]
        pub extern "C" fn slice(s: $S<$T>, offset: usize, count: usize) -> $S<$T> {
            valid(s).sub(span::slice(s.size, offset, count))
        }

        /// Shorter span first, then bytes (memcmp order), as upstream.
        ///
        /// SAFETY: both spans must point to `size` readable elements.
        #[unsafe(export_name = concat!($name, "_Compare"))]
        pub unsafe extern "C" fn compare(l: $S<$T>, r: $S<$T>) -> c_int {
            let (l, r) = (view(valid(l)), view(valid(r)));
            let ord = l.size.cmp(&r.size).then_with(|| unsafe { l.bytes().cmp(r.bytes()) });
            ord as c_int
        }

        /// SAFETY: as [`compare`].
        #[unsafe(export_name = concat!($name, "_Eq"))]
        pub unsafe extern "C" fn eq(l: $S<$T>, r: $S<$T>) -> bool {
            unsafe { compare(l, r) == 0 }
        }

        /// SAFETY: as [`compare`].
        #[unsafe(export_name = concat!($name, "_Ne"))]
        pub unsafe extern "C" fn ne(l: $S<$T>, r: $S<$T>) -> bool {
            unsafe { compare(l, r) != 0 }
        }

        /// SAFETY: as [`compare`].
        #[unsafe(export_name = concat!($name, "_Gt"))]
        pub unsafe extern "C" fn gt(l: $S<$T>, r: $S<$T>) -> bool {
            unsafe { compare(l, r) > 0 }
        }

        /// SAFETY: as [`compare`].
        #[unsafe(export_name = concat!($name, "_Lt"))]
        pub unsafe extern "C" fn lt(l: $S<$T>, r: $S<$T>) -> bool {
            unsafe { compare(l, r) < 0 }
        }

        /// SAFETY: as [`compare`].
        #[unsafe(export_name = concat!($name, "_Ge"))]
        pub unsafe extern "C" fn ge(l: $S<$T>, r: $S<$T>) -> bool {
            unsafe { compare(l, r) >= 0 }
        }

        /// SAFETY: as [`compare`].
        #[unsafe(export_name = concat!($name, "_Le"))]
        pub unsafe extern "C" fn le(l: $S<$T>, r: $S<$T>) -> bool {
            unsafe { compare(l, r) <= 0 }
        }
    };
}

/// `ATB_SPAN_VIEW_DEFINE(, SPAN, VIEW, T)`.
macro_rules! span_view {
    ($m:ident, $T:ty, $span:literal, $view:literal) => {
        pub mod $m {
            use super::*;

            pub mod s {
                use super::*;
                span_fns!($span, Span, $T, *mut $T);

                /// SAFETY: `s` must point to `size` writable elements and
                /// `value` to one readable element.
                #[unsafe(export_name = concat!($span, "_Fill"))]
                pub unsafe extern "C" fn fill(s: Span<$T>, value: *const $T) {
                    let s = valid(s);
                    assert!(!value.is_null(), "v != NULL");
                    // Read first: `value` may point inside `s`.
                    let value = unsafe { value.read() };
                    unsafe { core::slice::from_raw_parts_mut(s.data, s.size) }.fill(value);
                }
            }

            pub mod v {
                use super::*;
                span_fns!($view, View, $T, *const $T);

                #[unsafe(export_name = concat!($view, "_From_Span"))]
                pub extern "C" fn from_span(s: Span<$T>) -> View<$T> {
                    View { data: s.data.cast_const(), size: s.size }
                }

                /// SAFETY: `view` must point to `size` readable elements,
                /// `dest` to `size` writable ones and `remaining` to a
                /// writable span.
                #[unsafe(export_name = concat!($view, "_Copy"))]
                pub unsafe extern "C" fn copy(
                    view: View<$T>,
                    dest: Span<$T>,
                    opt: CopyOpt,
                    remaining: *mut Span<$T>,
                ) -> bool {
                    let mut view = valid(view);
                    let dest = super::s::valid(dest);
                    assert!(!remaining.is_null(), "remaining != NULL");

                    if opt.0 & 1 != 0 {
                        view = first(view, dest.size);
                    } else if view.size > dest.size {
                        return false;
                    }

                    if opt.0 & 2 != 0 {
                        unsafe { ptr::copy(view.data, dest.data, view.size) };
                    } else {
                        assert!(
                            !is_overlapping(view, from_span(dest)),
                            "!IsOverlapping(view, dest)"
                        );
                        unsafe { ptr::copy_nonoverlapping(view.data, dest.data, view.size) };
                    }

                    let rest = dest.sub(span::shrink(dest.size, view.size, true));
                    unsafe { remaining.write(rest) };
                    true
                }
            }
        }
    };
}

span_view!(str_span, c_char, "atb_StrSpan", "atb_StrView");
span_view!(u8_span, u8, "atb_Span_u8", "atb_View_u8");
span_view!(u16_span, u16, "atb_Span_u16", "atb_View_u16");
span_view!(u32_span, u32, "atb_Span_u32", "atb_View_u32");
span_view!(u64_span, u64, "atb_Span_u64", "atb_View_u64");
span_view!(i8_span, i8, "atb_Span_i8", "atb_View_i8");
span_view!(i16_span, i16, "atb_Span_i16", "atb_View_i16");
span_view!(i32_span, i32, "atb_Span_i32", "atb_View_i32");
span_view!(i64_span, i64, "atb_Span_i64", "atb_View_i64");

/* span/ints.h: atb_[Span|View]_<TO>_From_<FROM> ****************************/

/// Reinterpret casts, as upstream: the caller is responsible for the
/// alignment of the result before dereferencing it.
macro_rules! int_conversions {
    ($($m:ident: $from:ident -> $to:ident;)*) => {$(
        mod $m {
            use super::*;

            #[unsafe(export_name = concat!(
                "atb_Span_", stringify!($to), "_From_", stringify!($from)))]
            pub extern "C" fn span(o: Span<$from>) -> Span<$to> {
                let size = span::convert_len(o.size, size_of::<$from>(), size_of::<$to>());
                Span { data: o.data.cast(), size }
            }

            #[unsafe(export_name = concat!(
                "atb_View_", stringify!($to), "_From_", stringify!($from)))]
            pub extern "C" fn view(o: View<$from>) -> View<$to> {
                let size = span::convert_len(o.size, size_of::<$from>(), size_of::<$to>());
                View { data: o.data.cast(), size }
            }
        }
    )*};
}

int_conversions! {
    i8_i16: i16 -> i8; i8_i32: i32 -> i8; i8_i64: i64 -> i8;
    i16_i8: i8 -> i16; i16_i32: i32 -> i16; i16_i64: i64 -> i16;
    i32_i8: i8 -> i32; i32_i16: i16 -> i32; i32_i64: i64 -> i32;
    i64_i8: i8 -> i64; i64_i16: i16 -> i64; i64_i32: i32 -> i64;
    u8_u16: u16 -> u8; u8_u32: u32 -> u8; u8_u64: u64 -> u8;
    u16_u8: u8 -> u16; u16_u32: u32 -> u16; u16_u64: u64 -> u16;
    u32_u8: u8 -> u32; u32_u16: u16 -> u32; u32_u64: u64 -> u32;
    u64_u8: u8 -> u64; u64_u16: u16 -> u64; u64_u32: u32 -> u64;
}

/* span/string.h ************************************************************/

type StrView = View<c_char>;

/// SAFETY: `other` must be a NUL-terminated string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn atb_StrSpan_From_NullTerminated(other: *mut c_char) -> Span<c_char> {
    assert!(!other.is_null(), "other != NULL");
    let size = unsafe { core::ffi::CStr::from_ptr(other) }.count_bytes();
    Span { data: other, size }
}

/// SAFETY: `other` must be a NUL-terminated string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn atb_StrView_From_NullTerminated(other: *const c_char) -> StrView {
    assert!(!other.is_null(), "other != NULL");
    let size = unsafe { core::ffi::CStr::from_ptr(other) }.count_bytes();
    View { data: other, size }
}

/// Asserts both views are valid and returns their bytes.
///
/// SAFETY: both views must point to `size` readable bytes.
unsafe fn str_pair<'a>(s: StrView, p: StrView) -> (&'a [u8], &'a [u8]) {
    assert!(!s.data.is_null(), "atb_StrView_IsValid(str)");
    assert!(!p.data.is_null(), "atb_StrView_IsValid(pattern)");
    unsafe { (s.bytes(), p.bytes()) }
}

/// Writes `found` to the optional `where_` and returns whether it was found.
///
/// SAFETY: `where_` must be NULL or writable.
unsafe fn report(found: Option<usize>, where_: *mut usize) -> bool {
    if let (Some(pos), false) = (found, where_.is_null()) {
        unsafe { where_.write(pos) };
    }
    found.is_some()
}

/// SAFETY: see [`str_pair`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn atb_StrView_StartsWith(s: StrView, prefix: StrView) -> bool {
    let (s, p) = unsafe { str_pair(s, prefix) };
    string::starts_with(s, p)
}

/// SAFETY: see [`str_pair`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn atb_StrView_EndsWith(s: StrView, suffix: StrView) -> bool {
    let (s, p) = unsafe { str_pair(s, suffix) };
    string::ends_with(s, p)
}

/// SAFETY: see [`str_pair`] and [`report`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn atb_StrView_Find(s: StrView, sub: StrView, where_: *mut usize) -> bool {
    let (s, p) = unsafe { str_pair(s, sub) };
    unsafe { report(string::find(s, p), where_) }
}

/// SAFETY: see [`str_pair`] and [`report`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn atb_StrView_RFind(s: StrView, sub: StrView, where_: *mut usize) -> bool {
    let (s, p) = unsafe { str_pair(s, sub) };
    unsafe { report(string::rfind(s, p), where_) }
}

/// SAFETY: see [`str_pair`] and [`report`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn atb_StrView_Find_FirstOf(s: StrView, pat: StrView, where_: *mut usize) -> bool {
    let (s, p) = unsafe { str_pair(s, pat) };
    unsafe { report(string::find_first(s, p, true), where_) }
}

/// SAFETY: see [`str_pair`] and [`report`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn atb_StrView_Find_FirstNotOf(s: StrView, pat: StrView, where_: *mut usize) -> bool {
    let (s, p) = unsafe { str_pair(s, pat) };
    unsafe { report(string::find_first(s, p, false), where_) }
}

/// SAFETY: see [`str_pair`] and [`report`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn atb_StrView_Find_LastOf(s: StrView, pat: StrView, where_: *mut usize) -> bool {
    let (s, p) = unsafe { str_pair(s, pat) };
    unsafe { report(string::find_last(s, p, true), where_) }
}

/// SAFETY: see [`str_pair`] and [`report`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn atb_StrView_Find_LastNotOf(s: StrView, pat: StrView, where_: *mut usize) -> bool {
    let (s, p) = unsafe { str_pair(s, pat) };
    unsafe { report(string::find_last(s, p, false), where_) }
}

/* string.h *****************************************************************/

fn checked_base(base: c_int) -> u32 {
    let base = u32::try_from(base).unwrap_or(0);
    assert!(string::base_is_valid(base), "INT_BASE_IsValid(base)");
    base
}

/// Shared tail of `atb_String_FromInt_[u|i]`.
///
/// SAFETY: `dest` must be NULL or point to `size` writable bytes;
/// `remaining` and `err` must be NULL or writable.
unsafe fn from_int(
    width: usize,
    dest: Span<c_char>,
    remaining: *mut Span<c_char>,
    err: *mut Error,
    format: impl FnOnce(&mut [u8]) -> Option<usize>,
) -> bool {
    if dest.data.is_null() {
        // Size query: only the size of `remaining` is set, as upstream.
        if let Some(rem) = unsafe { remaining.as_mut() } {
            rem.size = width;
        }
        return true;
    }
    let out = unsafe { core::slice::from_raw_parts_mut(dest.data.cast::<u8>(), dest.size) };
    match format(out) {
        None => {
            unsafe { set_generic_error(err, EOVERFLOW) };
            false
        }
        Some(written) => {
            if !remaining.is_null() {
                unsafe { remaining.write(dest.sub(span::shrink(dest.size, written, true))) };
            }
            true
        }
    }
}

/// SAFETY: see [`from_int`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn atb_String_FromInt_u(
    value: u64,
    base: c_int,
    dest: Span<c_char>,
    remaining: *mut Span<c_char>,
    err: *mut Error,
) -> bool {
    let base = checked_base(base);
    let width = string::width_u(value, base);
    unsafe { from_int(width, dest, remaining, err, |out| string::format_u(value, base, out)) }
}

/// SAFETY: see [`from_int`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn atb_String_FromInt_i(
    value: i64,
    base: c_int,
    dest: Span<c_char>,
    remaining: *mut Span<c_char>,
    err: *mut Error,
) -> bool {
    let base = checked_base(base);
    let width = string::width_i(value, base);
    unsafe { from_int(width, dest, remaining, err, |out| string::format_i(value, base, out)) }
}

/// SAFETY: `s` must be empty or point to `size` readable bytes; `base`
/// must be writable; `remaining` and `err` NULL or writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn atb_String_GetIntBase(
    s: StrView,
    base: *mut c_int,
    remaining: *mut StrView,
    err: *mut Error,
) -> bool {
    assert!(!base.is_null(), "base != NULL");
    match string::int_base(unsafe { bytes_or_empty(s) }) {
        Err(e) => {
            let code = match e {
                string::BaseError::Empty => EINVAL,
                string::BaseError::NotANumber => EDOM,
            };
            unsafe { set_generic_error(err, code) };
            false
        }
        Ok((b, prefix)) => {
            unsafe { base.write(b as c_int) };
            if !remaining.is_null() {
                unsafe { remaining.write(s.sub(span::shrink(s.size, prefix, true))) };
            }
            true
        }
    }
}

/* ratio.h ******************************************************************/

/// SAFETY: `dest` must be writable (asserted non-NULL).
unsafe fn write_ratio<T>(dest: *mut T, value: Option<T>) -> bool {
    assert!(!dest.is_null(), "dest != NULL");
    match value {
        Some(v) => {
            unsafe { dest.write(v) };
            true
        }
        None => false,
    }
}

fn nonzero_den(r: Ratio) -> Ratio {
    assert!(r.den != 0, "ratio.den != 0");
    r
}

#[unsafe(no_mangle)]
pub extern "C" fn atb_Ratio_Tof32(r: Ratio) -> f32 {
    let r = nonzero_den(r);
    r.num as f32 / r.den as f32
}

#[unsafe(no_mangle)]
pub extern "C" fn atb_Ratio_Tof64(r: Ratio) -> f64 {
    let r = nonzero_den(r);
    f64::from(r.num) / f64::from(r.den)
}

/// SAFETY: `dest` must be writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn atb_Ratio_Apply_u64(r: Ratio, v: u64, dest: *mut u64) -> bool {
    let r = nonzero_den(r);
    unsafe { write_ratio(dest, ratio::apply_u64(r, v)) }
}

/// SAFETY: `dest` must be writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn atb_Ratio_Apply_u32(r: Ratio, v: u32, dest: *mut u32) -> bool {
    let r = nonzero_den(r);
    unsafe { write_ratio(dest, ratio::apply_u32(r, v)) }
}

/// SAFETY: `dest` must be writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn atb_Ratio_Apply_u16(r: Ratio, v: u16, dest: *mut u16) -> bool {
    let r = nonzero_den(r);
    unsafe { write_ratio(dest, ratio::apply_u16(r, v)) }
}

/// SAFETY: `dest` must be writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn atb_Ratio_Apply_u8(r: Ratio, v: u8, dest: *mut u8) -> bool {
    let r = nonzero_den(r);
    unsafe { write_ratio(dest, ratio::apply_u8(r, v)) }
}

/// SAFETY: `dest` must be writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn atb_Ratio_Inv(r: Ratio, dest: *mut Ratio) -> bool {
    unsafe { write_ratio(dest, Some(ratio::inv(r))) }
}

/// SAFETY: `dest` must be writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn atb_Ratio_Reduce(r: Ratio, dest: *mut Ratio) -> bool {
    unsafe { write_ratio(dest, Some(ratio::reduce(r))) }
}

/// SAFETY: `dest` must be writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn atb_Ratio_Add(l: Ratio, r: Ratio, dest: *mut Ratio) -> bool {
    unsafe { write_ratio(dest, ratio::add(l, r)) }
}

/// SAFETY: `dest` must be writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn atb_Ratio_Sub(l: Ratio, r: Ratio, dest: *mut Ratio) -> bool {
    unsafe { write_ratio(dest, ratio::sub(l, r)) }
}

/// SAFETY: `dest` must be writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn atb_Ratio_Mul(l: Ratio, r: Ratio, dest: *mut Ratio) -> bool {
    unsafe { write_ratio(dest, ratio::mul(l, r)) }
}

/// SAFETY: `dest` must be writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn atb_Ratio_Div(l: Ratio, r: Ratio, dest: *mut Ratio) -> bool {
    unsafe { write_ratio(dest, ratio::div(l, r)) }
}

/// SAFETY: `dest` must be writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn atb_Ratio_Compare(l: Ratio, r: Ratio, dest: *mut c_int) -> bool {
    unsafe { write_ratio(dest, ratio::compare(l, r).map(|o| o as c_int)) }
}

/* time.h *******************************************************************/

/// `struct timespec`.
/// shortcut: assumes LP64 (`time_t` and `long` are 64-bit), true on 64-bit
/// macOS/Linux; revisit for 32-bit targets.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Timespec {
    tv_sec: c_long,
    tv_nsec: c_long,
}

/// `struct atb_Time_RetryPredicate`.
#[repr(C)]
pub struct RetryPredicate {
    function: Option<unsafe extern "C" fn(*mut c_void) -> bool>,
    args: *mut c_void,
}

unsafe extern "C" {
    fn nanosleep(req: *const Timespec, rem: *mut Timespec) -> c_int;
    fn realloc(ptr: *mut c_void, size: usize) -> *mut c_void;
    fn free(ptr: *mut c_void);
}

/// SAFETY: `self_` must be writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn atb_timespec_Set(self_: *mut Timespec, stamp: u64, to_sec: Ratio) -> bool {
    assert!(!self_.is_null(), "self != NULL");
    assert!(to_sec.den != 0, "to_sec.den != 0");
    match time::timespec_from(stamp, to_sec) {
        Some((tv_sec, tv_nsec)) => {
            unsafe { self_.write(Timespec { tv_sec, tv_nsec }) };
            true
        }
        None => false,
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn atb_timespec_Compare(l: Timespec, r: Timespec) -> c_int {
    (l.tv_sec, l.tv_nsec).cmp(&(r.tv_sec, r.tv_nsec)) as c_int
}

/// SAFETY: `predicate.function` must be safe to call with `predicate.args`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn atb_Time_RetryCall(predicate: RetryPredicate, mut count: usize, delay: Timespec) -> bool {
    let Some(f) = predicate.function else {
        panic!("predicate.function != NULL");
    };
    // Any non-positive delay cancels the retries.
    if (delay.tv_sec, delay.tv_nsec) <= (0, 0) {
        count = 0;
    }
    let mut ok = unsafe { f(predicate.args) };
    while !ok && count != 0 {
        count -= 1;
        // TODO (upstream): handle EINTR.
        if unsafe { nanosleep(&delay, ptr::null_mut()) } == -1 {
            break;
        }
        ok = unsafe { f(predicate.args) };
    }
    ok
}

/* allocator/default.h ******************************************************/

/// `struct atb_Allocator`.
#[repr(C)]
pub struct Allocator {
    data: *mut c_void,
    delete: Option<unsafe extern "C" fn(*mut c_void)>,
    alloc: Option<unsafe extern "C" fn(*mut c_void, *mut c_void, usize, *mut Error) -> *mut c_void>,
    release: Option<unsafe extern "C" fn(*mut c_void, *mut c_void, *mut Error) -> bool>,
}

struct SharedAllocator(Allocator);
// SAFETY: immutable, and `data` is NULL.
unsafe impl Sync for SharedAllocator {}

unsafe extern "C" fn default_alloc(_: *mut c_void, orig: *mut c_void, size: usize, err: *mut Error) -> *mut c_void {
    let mem = unsafe { realloc(orig, size) };
    if mem.is_null() {
        unsafe { set_generic_error(err, ENOMEM) };
    }
    mem
}

unsafe extern "C" fn default_release(_: *mut c_void, mem: *mut c_void, _: *mut Error) -> bool {
    unsafe { free(mem) };
    true
}

static DEFAULT_ALLOCATOR: SharedAllocator = SharedAllocator(Allocator {
    data: ptr::null_mut(),
    delete: None,
    alloc: Some(default_alloc),
    release: Some(default_release),
});

#[unsafe(no_mangle)]
pub extern "C" fn atb_DefaultAllocator() -> *const Allocator {
    &DEFAULT_ALLOCATOR.0
}
