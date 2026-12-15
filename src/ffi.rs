//! C ABI of `include/atb/*.h`. The only module allowed to use `unsafe`.
//!
//! Upstream's `assert()` preconditions are kept with the same messages, but
//! they are always on: a violated precondition aborts (`panic = "abort"`, and
//! `extern "C"` never unwinds) instead of being undefined behaviour with
//! `NDEBUG`.
//!
//! The caller-side requirements listed under `# Safety` are the C contract:
//! the C compiler cannot check them, and Rust trusts them.

use core::ffi::{CStr, c_char, c_int, c_long, c_void};
use core::num::NonZeroUsize;
use core::{ptr, slice};

use crate::ratio::{self, Ratio};
use crate::string::{self, Base};
use crate::{span, time};

/* ABI checks ***************************************************************/

#[cfg(target_endian = "big")]
compile_error!("CopyOpt assumes bit-fields allocated from the LSB (little-endian GCC/Clang)");

const _: () = {
    assert!(
        size_of::<c_int>() == 4,
        "ATB enums are passed as 32-bit ints"
    );
    assert!(size_of::<Error>() == 8, "struct atb_Error");
    assert!(size_of::<CopyOpt>() == 4, "atb_View_Copy_Opt_t");
    assert!(size_of::<Ratio>() == 8, "struct atb_Ratio");
    assert!(size_of::<Timespec>() == 16, "struct timespec (LP64)");
    assert!(
        size_of::<Span<u8>>() == 2 * size_of::<usize>(),
        "span struct"
    );
    assert!(
        size_of::<Allocator>() == 4 * size_of::<*const c_void>(),
        "struct atb_Allocator"
    );
};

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
pub(crate) struct Error {
    category: u8,
    code: i32,
}

const K_ATB_ERROR_GENERIC: u8 = 1;

/// `atb_GenericError_Set`: a NULL `err` means the error is ignored.
///
/// # Safety
///
/// `err` must be NULL or valid for writes.
unsafe fn set_generic_error(err: *mut Error, code: i32) {
    // SAFETY: the caller guarantees `err` is NULL or valid for writes.
    if let Some(err) = unsafe { err.as_mut() } {
        err.category = K_ATB_ERROR_GENERIC;
        err.code = code;
    }
}

/* span.h *******************************************************************/

/// `struct atb_Span_<T>` / `struct atb_StrSpan`.
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct Span<T> {
    data: *mut T,
    size: usize,
}

/// `struct atb_View_<T>` / `struct atb_StrView`.
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct View<T> {
    data: *const T,
    size: usize,
}

/// `atb_View_Copy_Opt_t`: `unsigned truncate : 1; unsigned overlap : 1;`.
/// Bit order checked by the `target_endian` guard above.
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct CopyOpt(u32);

impl CopyOpt {
    fn truncate(self) -> bool {
        self.0 & 1 != 0
    }

    fn overlap(self) -> bool {
        self.0 & 2 != 0
    }
}

const K_ATB_SPAN_SHRINK_FRONT: c_int = 0;
const K_ATB_SPAN_SHRINK_BACK: c_int = 1;

/// `true` for `K_ATB_SPAN_SHRINK_FRONT`.
///
/// # Panics
///
/// If `dir` is not an `ATB_SPAN_SHRINK_DIR`.
fn shrink_front(dir: c_int) -> bool {
    assert!(
        dir == K_ATB_SPAN_SHRINK_FRONT || dir == K_ATB_SPAN_SHRINK_BACK,
        "ATB_SPAN_SHRINK_DIR_IsValid(dir)"
    );
    dir == K_ATB_SPAN_SHRINK_FRONT
}

/// `size_of::<T>()`, evaluated in `const` items only.
///
/// # Panics
///
/// At compile time, for zero-sized types.
#[expect(clippy::panic, reason = "only evaluated at compile time")]
const fn nonzero_size_of<T>() -> NonZeroUsize {
    match NonZeroUsize::new(size_of::<T>()) {
        Some(n) => n,
        None => panic!("spans of zero-sized types are not supported"),
    }
}

impl<T> View<T> {
    fn into_view(self) -> Self {
        self
    }

    fn sub(self, (offset, size): span::Range) -> Self {
        // `offset <= self.size` (span.rs), so the result stays in (or one
        // past) the span; `wrapping_add` avoids an `unsafe` `add`.
        Self {
            data: self.data.wrapping_add(offset),
            size,
        }
    }

    fn size_bytes(&self) -> usize {
        self.size.wrapping_mul(size_of::<T>())
    }

    /// The span's memory as bytes, borrowed for as long as `self`.
    ///
    /// # Safety
    ///
    /// `data` must be non-NULL and valid for reads of `size` elements, not
    /// mutated while the slice is alive.
    unsafe fn bytes(&self) -> &[u8] {
        // SAFETY: the caller guarantees `data` is non-NULL and readable for
        // `size * size_of::<T>()` bytes; `u8` has no alignment requirement.
        unsafe { slice::from_raw_parts(self.data.cast::<u8>(), self.size_bytes()) }
    }
}

impl<T> Span<T> {
    fn into_view(self) -> View<T> {
        View {
            data: self.data.cast_const(),
            size: self.size,
        }
    }

    fn sub(self, range: span::Range) -> Self {
        let v = self.into_view().sub(range);
        Self {
            data: v.data.cast_mut(),
            size: v.size,
        }
    }
}

/// Defines the out-of-line functions of `ATB_SPAN_DEFINE` for one struct.
macro_rules! span_fns {
    ($name:literal, $S:ident, $T:ty, $ptr:ty) => {
        #[unsafe(export_name = concat!($name, "_From"))]
        pub(crate) extern "C" fn from(data: $ptr, size: usize) -> $S<$T> {
            $S { data, size }
        }

        #[unsafe(export_name = concat!($name, "_IsValid"))]
        pub(crate) extern "C" fn is_valid(s: $S<$T>) -> bool {
            !s.data.is_null()
        }

        pub(crate) fn valid(s: $S<$T>) -> $S<$T> {
            assert!(is_valid(s), concat!($name, "_IsValid(span)"));
            s
        }

        #[unsafe(export_name = concat!($name, "_SizeBytes"))]
        pub(crate) extern "C" fn size_bytes(s: $S<$T>) -> usize {
            valid(s).into_view().size_bytes()
        }

        #[unsafe(export_name = concat!($name, "_IsOverlapping"))]
        pub(crate) extern "C" fn is_overlapping(l: $S<$T>, r: $S<$T>) -> bool {
            let (l, r) = (valid(l).into_view(), valid(r).into_view());
            let (lo, hi) = if l.data >= r.data { (r, l) } else { (l, r) };
            lo.data.addr().wrapping_add(lo.size_bytes()) > hi.data.addr()
        }

        #[unsafe(export_name = concat!($name, "_First"))]
        pub(crate) extern "C" fn first(s: $S<$T>, n: usize) -> $S<$T> {
            valid(s).sub(span::first(s.size, n))
        }

        #[unsafe(export_name = concat!($name, "_Last"))]
        pub(crate) extern "C" fn last(s: $S<$T>, n: usize) -> $S<$T> {
            valid(s).sub(span::last(s.size, n))
        }

        #[unsafe(export_name = concat!($name, "_Shrink"))]
        pub(crate) extern "C" fn shrink(s: $S<$T>, n: usize, dir: c_int) -> $S<$T> {
            valid(s).sub(span::shrink(s.size, n, shrink_front(dir)))
        }

        #[unsafe(export_name = concat!($name, "_Slice"))]
        pub(crate) extern "C" fn slice(s: $S<$T>, offset: usize, count: usize) -> $S<$T> {
            valid(s).sub(span::slice(s.size, offset, count))
        }

        /// Shorter span first, then bytewise (`memcmp` order). Returns
        /// -1/0/1, where upstream returned `memcmp`'s raw value.
        ///
        /// # Safety
        ///
        /// Both spans must be valid for reads of `size` elements.
        #[unsafe(export_name = concat!($name, "_Compare"))]
        pub(crate) unsafe extern "C" fn compare(l: $S<$T>, r: $S<$T>) -> c_int {
            let (l, r) = (valid(l).into_view(), valid(r).into_view());
            let ord = l.size.cmp(&r.size).then_with(|| {
                // SAFETY: `l` is non-NULL (asserted) and readable (caller).
                let lb = unsafe { l.bytes() };
                // SAFETY: `r` is non-NULL (asserted) and readable (caller).
                let rb = unsafe { r.bytes() };
                lb.cmp(rb)
            });
            c_int::from(ord as i8)
        }

        /// # Safety
        ///
        /// See [`compare`].
        #[unsafe(export_name = concat!($name, "_Eq"))]
        pub(crate) unsafe extern "C" fn eq(l: $S<$T>, r: $S<$T>) -> bool {
            // SAFETY: same contract as `compare`.
            unsafe { compare(l, r) == 0 }
        }

        /// # Safety
        ///
        /// See [`compare`].
        #[unsafe(export_name = concat!($name, "_Ne"))]
        pub(crate) unsafe extern "C" fn ne(l: $S<$T>, r: $S<$T>) -> bool {
            // SAFETY: same contract as `compare`.
            unsafe { compare(l, r) != 0 }
        }

        /// # Safety
        ///
        /// See [`compare`].
        #[unsafe(export_name = concat!($name, "_Gt"))]
        pub(crate) unsafe extern "C" fn gt(l: $S<$T>, r: $S<$T>) -> bool {
            // SAFETY: same contract as `compare`.
            unsafe { compare(l, r) > 0 }
        }

        /// # Safety
        ///
        /// See [`compare`].
        #[unsafe(export_name = concat!($name, "_Lt"))]
        pub(crate) unsafe extern "C" fn lt(l: $S<$T>, r: $S<$T>) -> bool {
            // SAFETY: same contract as `compare`.
            unsafe { compare(l, r) < 0 }
        }

        /// # Safety
        ///
        /// See [`compare`].
        #[unsafe(export_name = concat!($name, "_Ge"))]
        pub(crate) unsafe extern "C" fn ge(l: $S<$T>, r: $S<$T>) -> bool {
            // SAFETY: same contract as `compare`.
            unsafe { compare(l, r) >= 0 }
        }

        /// # Safety
        ///
        /// See [`compare`].
        #[unsafe(export_name = concat!($name, "_Le"))]
        pub(crate) unsafe extern "C" fn le(l: $S<$T>, r: $S<$T>) -> bool {
            // SAFETY: same contract as `compare`.
            unsafe { compare(l, r) <= 0 }
        }
    };
}

/// `ATB_SPAN_VIEW_DEFINE(, SPAN, VIEW, T)`.
macro_rules! span_view {
    ($m:ident, $T:ty, $span:literal, $view:literal) => {
        mod $m {
            use super::*;

            pub(crate) mod s {
                use super::*;
                span_fns!($span, Span, $T, *mut $T);

                /// Copies `*value` into every element, byte-wise like
                /// upstream's `memcpy`: neither pointer needs to be aligned.
                ///
                /// # Safety
                ///
                /// `s` must be valid for writes of `size` elements and
                /// `value` for reads of one element.
                #[unsafe(export_name = concat!($span, "_Fill"))]
                pub(crate) unsafe extern "C" fn fill(s: Span<$T>, value: *const $T) {
                    let s = valid(s);
                    assert!(!value.is_null(), "v != NULL");
                    // SAFETY: `value` is non-NULL (asserted) and readable
                    // (caller); read before writing as it may point inside `s`.
                    let value = unsafe { value.read_unaligned() };
                    for i in 0..s.size {
                        let elem = s.data.wrapping_add(i);
                        // SAFETY: `i < size`, so `elem` is inside `s`, which
                        // the caller guarantees writable; alignment not needed.
                        unsafe { elem.write_unaligned(value) };
                    }
                }
            }

            pub(crate) mod v {
                use super::*;
                span_fns!($view, View, $T, *const $T);

                #[unsafe(export_name = concat!($view, "_From_Span"))]
                pub(crate) extern "C" fn from_span(s: Span<$T>) -> View<$T> {
                    s.into_view()
                }

                /// Copies `view` into `dest`, byte-wise like upstream's
                /// `memcpy`/`memmove`: neither pointer needs to be aligned.
                ///
                /// # Safety
                ///
                /// `view` must be valid for reads and `dest` for writes of
                /// their `size` elements, `remaining` valid for writes.
                #[unsafe(export_name = concat!($view, "_Copy"))]
                pub(crate) unsafe extern "C" fn copy(
                    view: View<$T>,
                    dest: Span<$T>,
                    opt: CopyOpt,
                    remaining: *mut Span<$T>,
                ) -> bool {
                    let mut view = valid(view);
                    let dest = s::valid(dest);
                    assert!(!remaining.is_null(), "remaining != NULL");

                    if opt.truncate() {
                        view = first(view, dest.size);
                    } else if view.size > dest.size {
                        return false;
                    }

                    let (src, dst) = (view.data.cast::<u8>(), dest.data.cast::<u8>());
                    if opt.overlap() {
                        // SAFETY: `view.size <= dest.size`, both are non-NULL
                        // (asserted) and readable/writable (caller); `copy`
                        // allows overlap and `u8` needs no alignment.
                        unsafe { ptr::copy(src, dst, view.size_bytes()) };
                    } else {
                        assert!(
                            !is_overlapping(view, from_span(dest)),
                            "!IsOverlapping(view, dest)"
                        );
                        // SAFETY: as above, and the ranges do not overlap
                        // (asserted).
                        unsafe { ptr::copy_nonoverlapping(src, dst, view.size_bytes()) };
                    }

                    let rest = dest.sub(span::shrink(dest.size, view.size, true));
                    // SAFETY: `remaining` is non-NULL (asserted) and
                    // writable (caller).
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

/// Pointer casts, as upstream: dereferencing the result needs the caller to
/// ensure its alignment (this crate's `Copy`/`Fill` do not).
macro_rules! int_conversions {
    ($($m:ident: $from:ident -> $to:ident;)*) => {$(
        mod $m {
            use super::*;

            const FROM: NonZeroUsize = nonzero_size_of::<$from>();
            const TO: NonZeroUsize = nonzero_size_of::<$to>();

            #[unsafe(export_name = concat!(
                "atb_Span_", stringify!($to), "_From_", stringify!($from)))]
            pub(crate) extern "C" fn span(o: Span<$from>) -> Span<$to> {
                Span { data: o.data.cast(), size: span::convert_len(o.size, FROM, TO) }
            }

            #[unsafe(export_name = concat!(
                "atb_View_", stringify!($to), "_From_", stringify!($from)))]
            pub(crate) extern "C" fn view(o: View<$from>) -> View<$to> {
                View { data: o.data.cast(), size: span::convert_len(o.size, FROM, TO) }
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

/// # Safety
///
/// `other` must be a NUL-terminated string.
///
/// # Panics
///
/// If `other` is NULL.
#[unsafe(no_mangle)]
pub(crate) unsafe extern "C" fn atb_StrSpan_From_NullTerminated(
    other: *mut c_char,
) -> Span<c_char> {
    assert!(!other.is_null(), "other != NULL");
    // SAFETY: non-NULL (asserted) and NUL-terminated (caller).
    let size = unsafe { CStr::from_ptr(other) }.count_bytes();
    Span { data: other, size }
}

/// # Safety
///
/// `other` must be a NUL-terminated string.
///
/// # Panics
///
/// If `other` is NULL.
#[unsafe(no_mangle)]
pub(crate) unsafe extern "C" fn atb_StrView_From_NullTerminated(other: *const c_char) -> StrView {
    assert!(!other.is_null(), "other != NULL");
    // SAFETY: non-NULL (asserted) and NUL-terminated (caller).
    let size = unsafe { CStr::from_ptr(other) }.count_bytes();
    View { data: other, size }
}

/// Asserts both views are valid and returns their bytes.
///
/// # Safety
///
/// Both views must be valid for reads of `size` bytes.
///
/// # Panics
///
/// If either view is NULL.
unsafe fn str_pair<'a>(s: &'a StrView, p: &'a StrView) -> (&'a [u8], &'a [u8]) {
    assert!(!s.data.is_null(), "atb_StrView_IsValid(str)");
    assert!(!p.data.is_null(), "atb_StrView_IsValid(pattern)");
    // SAFETY: non-NULL (asserted) and readable (caller).
    let s = unsafe { s.bytes() };
    // SAFETY: non-NULL (asserted) and readable (caller).
    let p = unsafe { p.bytes() };
    (s, p)
}

/// Writes `found` to the optional `where_` and returns whether it was found.
///
/// # Safety
///
/// `where_` must be NULL or valid for writes.
unsafe fn report(found: Option<usize>, where_: *mut usize) -> bool {
    if let Some(pos) = found
        && !where_.is_null()
    {
        // SAFETY: non-NULL (checked) and writable (caller).
        unsafe { where_.write(pos) };
    }
    found.is_some()
}

/// Defines one `atb_StrView_*` search function.
macro_rules! str_search {
    ($(#[$doc:meta] $name:ident($arg:ident) => $search:expr;)*) => {$(
        #[$doc]
        ///
        /// # Safety
        ///
        /// Both views must be valid for reads of `size` bytes, and `where_`
        /// NULL or valid for writes.
        #[unsafe(no_mangle)]
        pub(crate) unsafe extern "C" fn $name(s: StrView, $arg: StrView, where_: *mut usize) -> bool {
            // SAFETY: forwarded caller contract.
            let (s, p) = unsafe { str_pair(&s, &$arg) };
            let search: fn(&[u8], &[u8]) -> Option<usize> = $search;
            // SAFETY: forwarded caller contract.
            unsafe { report(search(s, p), where_) }
        }
    )*};
}

str_search! {
    /// First occurrence of `sub`.
    atb_StrView_Find(sub) => string::find;
    /// Last occurrence of `sub`.
    atb_StrView_RFind(sub) => string::rfind;
    /// First byte that is in `pat`.
    atb_StrView_Find_FirstOf(pat) => |s, p| string::find_first(s, p, true);
    /// First byte that is not in `pat`.
    atb_StrView_Find_FirstNotOf(pat) => |s, p| string::find_first(s, p, false);
    /// Last byte that is in `pat`.
    atb_StrView_Find_LastOf(pat) => |s, p| string::find_last(s, p, true);
    /// Last byte that is not in `pat`.
    atb_StrView_Find_LastNotOf(pat) => |s, p| string::find_last(s, p, false);
}

/// # Safety
///
/// Both views must be valid for reads of `size` bytes.
#[unsafe(no_mangle)]
pub(crate) unsafe extern "C" fn atb_StrView_StartsWith(s: StrView, prefix: StrView) -> bool {
    // SAFETY: forwarded caller contract.
    let (s, p) = unsafe { str_pair(&s, &prefix) };
    string::starts_with(s, p)
}

/// # Safety
///
/// Both views must be valid for reads of `size` bytes.
#[unsafe(no_mangle)]
pub(crate) unsafe extern "C" fn atb_StrView_EndsWith(s: StrView, suffix: StrView) -> bool {
    // SAFETY: forwarded caller contract.
    let (s, p) = unsafe { str_pair(&s, &suffix) };
    string::ends_with(s, p)
}

/* string.h *****************************************************************/

/// The `ATB_INT_BASE` as a [`Base`].
///
/// # Panics
///
/// If `base` is not in `2..=36`.
fn checked_base(base: c_int) -> Base {
    let base = u32::try_from(base).ok().and_then(Base::new);
    assert!(base.is_some(), "INT_BASE_IsValid(base)");
    base.unwrap_or(Base::DEC)
}

/// Shared tail of `atb_String_FromInt_[u|i]`.
///
/// # Safety
///
/// `dest` must be NULL or valid for writes of `size` bytes, not aliased
/// during the call; `remaining` and `err` NULL or valid for writes.
unsafe fn from_int(
    width: usize,
    dest: Span<c_char>,
    remaining: *mut Span<c_char>,
    err: *mut Error,
    write: impl FnOnce(&mut [u8]),
) -> bool {
    if dest.data.is_null() {
        // Size query: only the size of `remaining` is set, as upstream.
        // SAFETY: `remaining` is NULL or writable (caller).
        if let Some(rem) = unsafe { remaining.as_mut() } {
            rem.size = width;
        }
        return true;
    }
    // SAFETY: non-NULL (checked), writable and unaliased for `size` bytes
    // (caller); `u8` needs no alignment.
    let out = unsafe { slice::from_raw_parts_mut(dest.data.cast::<u8>(), dest.size) };
    let Some(digits) = out.get_mut(..width) else {
        // SAFETY: `err` is NULL or writable (caller).
        unsafe { set_generic_error(err, EOVERFLOW) };
        return false;
    };
    write(digits);
    let written = width;
    if !remaining.is_null() {
        // SAFETY: non-NULL (checked) and writable (caller).
        unsafe { remaining.write(dest.sub(span::shrink(dest.size, written, true))) };
    }
    true
}

/// # Safety
///
/// See `from_int`.
#[unsafe(no_mangle)]
pub(crate) unsafe extern "C" fn atb_String_FromInt_u(
    value: u64,
    base: c_int,
    dest: Span<c_char>,
    remaining: *mut Span<c_char>,
    err: *mut Error,
) -> bool {
    let base = checked_base(base);
    let width = string::width_u(value, base);
    // SAFETY: forwarded caller contract.
    unsafe {
        from_int(width, dest, remaining, err, |out| {
            string::write_u(value, base, out);
        })
    }
}

/// # Safety
///
/// See `from_int`.
#[unsafe(no_mangle)]
pub(crate) unsafe extern "C" fn atb_String_FromInt_i(
    value: i64,
    base: c_int,
    dest: Span<c_char>,
    remaining: *mut Span<c_char>,
    err: *mut Error,
) -> bool {
    let base = checked_base(base);
    let width = string::width_i(value, base);
    // SAFETY: forwarded caller contract.
    unsafe {
        from_int(width, dest, remaining, err, |out| {
            string::write_i(value, base, out);
        })
    }
}

/// # Safety
///
/// `s` must be empty or valid for reads of `size` bytes; `base` valid for
/// writes; `remaining` and `err` NULL or valid for writes.
///
/// # Panics
///
/// If `base` is NULL, or `s` is NULL and not empty.
#[unsafe(no_mangle)]
pub(crate) unsafe extern "C" fn atb_String_GetIntBase(
    s: StrView,
    base: *mut c_int,
    remaining: *mut StrView,
    err: *mut Error,
) -> bool {
    assert!(!base.is_null(), "base != NULL");
    let bytes: &[u8] = if s.size == 0 {
        &[]
    } else {
        assert!(!s.data.is_null(), "atb_StrView_IsValid(str)");
        // SAFETY: non-NULL (asserted) and readable (caller).
        unsafe { s.bytes() }
    };
    match string::int_base(bytes) {
        Err(e) => {
            let code = match e {
                string::BaseError::Empty => EINVAL,
                string::BaseError::NotANumber => EDOM,
            };
            // SAFETY: `err` is NULL or writable (caller).
            unsafe { set_generic_error(err, code) };
            false
        }
        Ok((b, prefix)) => {
            // SAFETY: non-NULL (asserted) and writable (caller).
            unsafe { base.write(c_int::from(b.get())) };
            if !remaining.is_null() {
                // SAFETY: non-NULL (checked) and writable (caller).
                unsafe { remaining.write(s.sub(span::shrink(s.size, prefix, true))) };
            }
            true
        }
    }
}

/* ratio.h ******************************************************************/

/// Writes `value` to `dest` when it is `Some`.
///
/// # Safety
///
/// `dest` must be valid for writes.
///
/// # Panics
///
/// If `dest` is NULL.
unsafe fn write_out<T>(dest: *mut T, value: Option<T>) -> bool {
    assert!(!dest.is_null(), "dest != NULL");
    let Some(v) = value else { return false };
    // SAFETY: non-NULL (asserted) and writable (caller).
    unsafe { dest.write(v) };
    true
}

/// `r`, checked to have a denominator.
///
/// # Panics
///
/// If `r.den == 0`.
fn nonzero_den(r: Ratio) -> Ratio {
    assert!(r.den != 0, "ratio.den != 0");
    r
}

#[unsafe(no_mangle)]
pub(crate) extern "C" fn atb_Ratio_Tof32(r: Ratio) -> f32 {
    let r = nonzero_den(r);
    #[expect(clippy::cast_precision_loss, reason = "f32 result, as upstream")]
    let (num, den) = (r.num as f32, r.den as f32);
    num / den
}

#[unsafe(no_mangle)]
pub(crate) extern "C" fn atb_Ratio_Tof64(r: Ratio) -> f64 {
    let r = nonzero_den(r);
    f64::from(r.num) / f64::from(r.den)
}

/// Defines `atb_Ratio_Apply_<T>`.
macro_rules! ratio_apply {
    ($($name:ident: $T:ty => $apply:path;)*) => {$(
        /// # Safety
        ///
        /// `dest` must be valid for writes.
        #[unsafe(no_mangle)]
        pub(crate) unsafe extern "C" fn $name(r: Ratio, v: $T, dest: *mut $T) -> bool {
            let r = nonzero_den(r);
            // SAFETY: forwarded caller contract.
            unsafe { write_out(dest, $apply(r, v)) }
        }
    )*};
}

ratio_apply! {
    atb_Ratio_Apply_u64: u64 => ratio::apply_u64;
    atb_Ratio_Apply_u32: u32 => ratio::apply_u32;
    atb_Ratio_Apply_u16: u16 => ratio::apply_u16;
    atb_Ratio_Apply_u8: u8 => ratio::apply_u8;
}

/// # Safety
///
/// `dest` must be valid for writes.
#[unsafe(no_mangle)]
pub(crate) unsafe extern "C" fn atb_Ratio_Inv(r: Ratio, dest: *mut Ratio) -> bool {
    // SAFETY: forwarded caller contract.
    unsafe { write_out(dest, Some(ratio::inv(r))) }
}

/// # Safety
///
/// `dest` must be valid for writes.
#[unsafe(no_mangle)]
pub(crate) unsafe extern "C" fn atb_Ratio_Reduce(r: Ratio, dest: *mut Ratio) -> bool {
    // SAFETY: forwarded caller contract.
    unsafe { write_out(dest, Some(ratio::reduce(r))) }
}

/// Defines a binary `atb_Ratio_*` operation.
macro_rules! ratio_binary {
    ($($name:ident => $op:path;)*) => {$(
        /// # Safety
        ///
        /// `dest` must be valid for writes.
        #[unsafe(no_mangle)]
        pub(crate) unsafe extern "C" fn $name(l: Ratio, r: Ratio, dest: *mut Ratio) -> bool {
            // SAFETY: forwarded caller contract.
            unsafe { write_out(dest, $op(l, r)) }
        }
    )*};
}

ratio_binary! {
    atb_Ratio_Add => ratio::add;
    atb_Ratio_Sub => ratio::sub;
    atb_Ratio_Mul => ratio::mul;
    atb_Ratio_Div => ratio::div;
}

/// # Safety
///
/// `dest` must be valid for writes.
#[unsafe(no_mangle)]
pub(crate) unsafe extern "C" fn atb_Ratio_Compare(l: Ratio, r: Ratio, dest: *mut c_int) -> bool {
    let ord = ratio::compare(l, r).map(|o| c_int::from(o as i8));
    // SAFETY: forwarded caller contract.
    unsafe { write_out(dest, ord) }
}

/* time.h *******************************************************************/

/// `struct timespec`. LP64 only (`time_t` and `long` are 64-bit), checked by
/// the size assertion at the top of this file.
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct Timespec {
    tv_sec: c_long,
    tv_nsec: c_long,
}

/// `struct atb_Time_RetryPredicate`.
#[repr(C)]
pub(crate) struct RetryPredicate {
    function: Option<unsafe extern "C" fn(*mut c_void) -> bool>,
    args: *mut c_void,
}

unsafe extern "C" {
    fn nanosleep(req: *const Timespec, rem: *mut Timespec) -> c_int;
    fn realloc(ptr: *mut c_void, size: usize) -> *mut c_void;
    fn free(ptr: *mut c_void);
}

/// # Safety
///
/// `self_` must be valid for writes.
///
/// # Panics
///
/// If `self_` is NULL or `to_sec.den == 0`.
#[unsafe(no_mangle)]
pub(crate) unsafe extern "C" fn atb_timespec_Set(
    self_: *mut Timespec,
    stamp: u64,
    to_sec: Ratio,
) -> bool {
    assert!(!self_.is_null(), "self != NULL");
    assert!(to_sec.den != 0, "to_sec.den != 0");
    let Some((sec, nsec)) = time::timespec_from(stamp, to_sec) else {
        return false;
    };
    let ts = Timespec {
        tv_sec: sec,
        tv_nsec: nsec,
    };
    // SAFETY: non-NULL (asserted) and writable (caller).
    unsafe { self_.write(ts) };
    true
}

#[unsafe(no_mangle)]
pub(crate) extern "C" fn atb_timespec_Compare(l: Timespec, r: Timespec) -> c_int {
    let ord = (l.tv_sec, l.tv_nsec).cmp(&(r.tv_sec, r.tv_nsec));
    c_int::from(ord as i8)
}

/// # Safety
///
/// `predicate.function` must be safe to call with `predicate.args`.
///
/// # Panics
///
/// If `predicate.function` is NULL.
#[unsafe(no_mangle)]
pub(crate) unsafe extern "C" fn atb_Time_RetryCall(
    predicate: RetryPredicate,
    mut count: usize,
    delay: Timespec,
) -> bool {
    assert!(predicate.function.is_some(), "predicate.function != NULL");
    let Some(f) = predicate.function else {
        return false;
    };
    // Any non-positive delay cancels the retries.
    if (delay.tv_sec, delay.tv_nsec) <= (0, 0) {
        count = 0;
    }
    // SAFETY: callable with `args` (caller).
    let mut ok = unsafe { f(predicate.args) };
    while !ok && count != 0 {
        count -= 1;
        // TODO (upstream): handle EINTR.
        // SAFETY: `delay` is a valid timespec and `rem` may be NULL.
        if unsafe { nanosleep(&raw const delay, ptr::null_mut()) } == -1 {
            break;
        }
        // SAFETY: callable with `args` (caller).
        ok = unsafe { f(predicate.args) };
    }
    ok
}

/* allocator/default.h ******************************************************/

/// `struct atb_Allocator`.
#[repr(C)]
pub(crate) struct Allocator {
    data: *mut c_void,
    delete: Option<unsafe extern "C" fn(*mut c_void)>,
    alloc: Option<unsafe extern "C" fn(*mut c_void, *mut c_void, usize, *mut Error) -> *mut c_void>,
    release: Option<unsafe extern "C" fn(*mut c_void, *mut c_void, *mut Error) -> bool>,
}

struct SharedAllocator(Allocator);
// SAFETY: never mutated, and its only pointer (`data`) is NULL.
unsafe impl Sync for SharedAllocator {}

/// # Safety
///
/// `orig` must be NULL or a live pointer from this allocator; `err` NULL or
/// valid for writes.
unsafe extern "C" fn default_alloc(
    _: *mut c_void,
    orig: *mut c_void,
    size: usize,
    err: *mut Error,
) -> *mut c_void {
    // SAFETY: `orig` is NULL or from `realloc` (caller).
    let mem = unsafe { realloc(orig, size) };
    if mem.is_null() {
        // SAFETY: `err` is NULL or writable (caller).
        unsafe { set_generic_error(err, ENOMEM) };
    }
    mem
}

/// # Safety
///
/// `mem` must be NULL or a live pointer from this allocator.
unsafe extern "C" fn default_release(_: *mut c_void, mem: *mut c_void, _: *mut Error) -> bool {
    // SAFETY: `mem` is NULL or from `realloc` (caller).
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
pub(crate) extern "C" fn atb_DefaultAllocator() -> *const Allocator {
    &raw const DEFAULT_ALLOCATOR.0
}

#[cfg(test)]
mod tests;
