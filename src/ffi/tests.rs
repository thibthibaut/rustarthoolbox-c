//! Tests of the C ABI layer, called the way C calls it. Run under Miri too
//! (`cargo +nightly miri test`) to check the `unsafe` code.
#![expect(clippy::missing_panics_doc, reason = "tests panic on failure")]
#![expect(
    clippy::multiple_unsafe_ops_per_block,
    reason = "each test block shares one contract: live local buffers"
)]

use super::*;

fn str_view(s: &str) -> StrView {
    View {
        data: s.as_ptr().cast(),
        size: s.len(),
    }
}

fn no_error() -> Error {
    Error {
        category: 0,
        code: 0,
    }
}

const PLAIN: CopyOpt = CopyOpt(0);
const TRUNCATE: CopyOpt = CopyOpt(1);
const OVERLAP: CopyOpt = CopyOpt(2);

/// Upstream copies byte-wise; a `u16` span built from `u8 + 1` is misaligned.
#[test]
fn fill_and_copy_accept_misaligned_spans() {
    let mut buf = [0u8; 9];
    let bytes = u8_span::s::from(buf.as_mut_ptr().wrapping_add(1), 8);
    let words = u16_u8::span(bytes);
    assert_eq!(words.size, 4);

    let value: u16 = 0x0102;
    // SAFETY: `words` covers `buf[1..9]`, `value` is a live local.
    unsafe { u16_span::s::fill(words, &raw const value) };
    assert_eq!(&buf[1..], value.to_ne_bytes().repeat(4).as_slice());

    let src = [7u16, 8, 9];
    let view = u16_span::v::from(src.as_ptr(), src.len());
    let mut remaining = u16_span::s::from(ptr::null_mut(), 0);
    // SAFETY: `view` covers `src`, `words` covers `buf[1..9]`.
    let ok = unsafe { u16_span::v::copy(view, words, PLAIN, &raw mut remaining) };
    assert!(ok);
    assert_eq!(remaining.size, 1);
    assert_eq!(remaining.data, words.data.wrapping_add(3));
    let expected: Vec<u8> = src.iter().flat_map(|w| w.to_ne_bytes()).collect();
    assert_eq!(&buf[1..7], expected.as_slice());

    // Misaligned source, aligned destination.
    let mut out = [0u16; 2];
    let misaligned = u16_span::v::from_span(words);
    let dest = u16_span::s::from(out.as_mut_ptr(), out.len());
    // SAFETY: both spans cover live buffers; `remaining` is a live local.
    let ok = unsafe { u16_span::v::copy(misaligned, dest, TRUNCATE, &raw mut remaining) };
    assert!(ok);
    assert_eq!(out, [7, 8]);
    assert_eq!(remaining.size, 0);
}

#[test]
fn copy_handles_overlap_and_size() {
    let mut buf = *b"abcdef";
    let all = str_span::s::from(buf.as_mut_ptr().cast(), buf.len());
    let head = str_span::v::from_span(str_span::s::first(all, 4));
    let tail = str_span::s::last(all, 4);
    let mut remaining = str_span::s::from(ptr::null_mut(), 0);
    // SAFETY: both spans cover `buf`; overlap is declared.
    let ok = unsafe { str_span::v::copy(head, tail, OVERLAP, &raw mut remaining) };
    assert!(ok);
    assert_eq!(&buf, b"ababcd");

    let short = str_span::s::first(all, 2);
    let mut other = *b"xyz";
    let src = str_span::v::from(other.as_mut_ptr().cast_const().cast(), 3);
    // SAFETY: both spans cover live buffers.
    let ok = unsafe { str_span::v::copy(src, short, PLAIN, &raw mut remaining) };
    assert!(!ok, "a too small destination fails without truncate");
    assert_eq!(&buf, b"ababcd");
}

#[test]
fn span_ranges_and_compare() {
    let mut buf = [1u8, 2, 3, 4, 5];
    let s = u8_span::s::from(buf.as_mut_ptr(), buf.len());
    assert_eq!(u8_span::s::last(s, 2).data, s.data.wrapping_add(3));
    let back = u8_span::s::shrink(s, 2, K_ATB_SPAN_SHRINK_BACK);
    assert_eq!((back.data, back.size), (s.data, 3));
    let sliced = u8_span::s::slice(s, 1, 9);
    assert_eq!((sliced.data, sliced.size), (s.data.wrapping_add(1), 4));
    assert_eq!(u8_span::s::size_bytes(s), 5);
    assert!(u8_span::s::is_overlapping(s, sliced));
    assert!(!u8_span::s::is_overlapping(
        u8_span::s::first(s, 2),
        u8_span::s::last(s, 3)
    ));

    let a = [1u8, 2];
    let b = [1u8, 3];
    let (va, vb) = (
        u8_span::v::from(a.as_ptr(), 2),
        u8_span::v::from(b.as_ptr(), 2),
    );
    // SAFETY: all views cover live arrays.
    unsafe {
        assert_eq!(u8_span::v::compare(va, vb), -1);
        assert_eq!(u8_span::v::compare(vb, va), 1);
        assert!(u8_span::v::eq(va, va));
        assert!(u8_span::v::gt(va, u8_span::v::first(vb, 1)));
    }
}

#[test]
fn from_int_stays_in_buffer() {
    let mut buf = [b'.'; 8];
    let dest = str_span::s::from(buf.as_mut_ptr().wrapping_add(2).cast(), 2);
    let mut remaining = str_span::s::from(ptr::null_mut(), 0);
    let mut err = no_error();
    // SAFETY: `dest` covers `buf[2..4]`; out-params are live locals.
    let ok = unsafe { atb_String_FromInt_i(-1, 16, dest, &raw mut remaining, &raw mut err) };
    assert!(ok);
    assert_eq!(&buf, b"..-1....");
    assert_eq!(remaining.size, 0);

    // SAFETY: as above.
    let ok = unsafe { atb_String_FromInt_u(255, 2, dest, &raw mut remaining, &raw mut err) };
    assert!(!ok);
    assert_eq!((err.category, err.code), (K_ATB_ERROR_GENERIC, EOVERFLOW));

    let query = str_span::s::from(ptr::null_mut(), 0);
    // SAFETY: a NULL `dest` is a size query; out-params are live locals.
    let ok =
        unsafe { atb_String_FromInt_i(i64::MIN, 10, query, &raw mut remaining, ptr::null_mut()) };
    assert!(ok);
    assert_eq!(remaining.size, "-9223372036854775808".len());
}

#[test]
fn get_int_base() {
    let mut base: c_int = 0;
    let mut rest = str_view("");
    let mut err = no_error();
    // SAFETY: the view covers a literal; out-params are live locals.
    let ok = unsafe {
        atb_String_GetIntBase(str_view("0x1F"), &raw mut base, &raw mut rest, &raw mut err)
    };
    assert!(ok);
    assert_eq!(base, 16);
    assert_eq!(rest.size, 2);

    let empty = View {
        data: ptr::null(),
        size: 0,
    };
    // SAFETY: an empty view may be NULL; out-params are live locals.
    let ok = unsafe { atb_String_GetIntBase(empty, &raw mut base, &raw mut rest, &raw mut err) };
    assert!(!ok);
    assert_eq!(err.code, EINVAL);
}

#[test]
fn string_searches() {
    let s = str_view("hello world");
    let mut pos = usize::MAX;
    // SAFETY: views cover literals; `pos` is a live local.
    unsafe {
        assert!(atb_StrView_Find(s, str_view("o"), &raw mut pos));
        assert_eq!(pos, 4);
        assert!(atb_StrView_RFind(s, str_view("o"), &raw mut pos));
        assert_eq!(pos, 7);
        assert!(atb_StrView_Find_FirstNotOf(
            s,
            str_view("hel"),
            &raw mut pos
        ));
        assert_eq!(pos, 4);
        assert!(atb_StrView_Find_LastOf(s, str_view("lo"), ptr::null_mut()));
        assert!(!atb_StrView_Find(s, str_view("xyz"), &raw mut pos));
        assert_eq!(pos, 4, "untouched when not found");
        assert!(atb_StrView_StartsWith(s, str_view("hell")));
        assert!(atb_StrView_EndsWith(s, str_view("world")));
    }
    let c = c"abc";
    // SAFETY: `c` is NUL-terminated.
    let view = unsafe { atb_StrView_From_NullTerminated(c.as_ptr()) };
    assert_eq!(view.size, 3);
}

#[test]
fn ratio_and_time() {
    let mut out = 0u64;
    // SAFETY: `out` is a live local.
    unsafe {
        assert!(atb_Ratio_Apply_u64(
            Ratio { num: 3, den: 2 },
            10,
            &raw mut out
        ));
    }
    assert_eq!(out, 15);

    let mut cmp: c_int = 7;
    // SAFETY: `cmp` is a live local.
    unsafe {
        assert!(atb_Ratio_Compare(
            Ratio { num: 1, den: 2 },
            Ratio { num: 1, den: 3 },
            &raw mut cmp
        ));
    }
    assert_eq!(cmp, 1);

    let mut ts = Timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: `ts` is a live local.
    unsafe {
        assert!(atb_timespec_Set(
            &raw mut ts,
            1500,
            Ratio { num: 1, den: 1000 }
        ));
        assert!(!atb_timespec_Set(
            &raw mut ts,
            u64::MAX,
            Ratio { num: 1, den: 1000 }
        ));
    }
    assert_eq!((ts.tv_sec, ts.tv_nsec), (1, 500_000_000));
    assert_eq!(
        atb_timespec_Compare(
            ts,
            Timespec {
                tv_sec: 1,
                tv_nsec: 0
            }
        ),
        1
    );
}

/// Counts its calls; succeeds from the third one.
///
/// # Safety
///
/// `args` must point to a live `u32`.
unsafe extern "C" fn third_time_lucky(args: *mut c_void) -> bool {
    // SAFETY: the test passes a pointer to a live `u32`.
    let calls = unsafe { &mut *args.cast::<u32>() };
    *calls += 1;
    *calls >= 3
}

#[test]
fn retry_call() {
    let predicate = |calls: &mut u32| RetryPredicate {
        function: Some(third_time_lucky),
        args: ptr::from_mut(calls).cast(),
    };

    let mut calls = 0u32;
    let delay = Timespec {
        tv_sec: 0,
        tv_nsec: 1,
    };
    // SAFETY: the predicate gets a pointer to the live `calls`.
    assert!(unsafe { atb_Time_RetryCall(predicate(&mut calls), 5, delay) });
    assert_eq!(calls, 3);

    let mut calls = 0u32;
    let no_delay = Timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: as above.
    assert!(!unsafe { atb_Time_RetryCall(predicate(&mut calls), 5, no_delay) });
    assert_eq!(calls, 1, "a zero delay cancels the retries");
}

#[test]
fn default_allocator() {
    // SAFETY: points to a static.
    let a = unsafe { &*atb_DefaultAllocator() };
    let (Some(alloc), Some(release)) = (a.alloc, a.release) else {
        panic!("default allocator has alloc and release");
    };
    let mut err = no_error();
    // SAFETY: NULL `orig` allocates; `err` is a live local.
    let mem = unsafe { alloc(a.data, ptr::null_mut(), 4, &raw mut err) };
    assert!(!mem.is_null());
    // SAFETY: `mem` holds 4 bytes.
    unsafe { mem.cast::<u32>().write_unaligned(0xDEAD_BEEF) };
    // SAFETY: `mem` comes from `alloc`.
    let mem = unsafe { alloc(a.data, mem, 64, &raw mut err) };
    // SAFETY: `realloc` keeps the first 4 bytes.
    assert_eq!(unsafe { mem.cast::<u32>().read_unaligned() }, 0xDEAD_BEEF);
    // SAFETY: `mem` comes from `alloc` and is released once.
    assert!(unsafe { release(a.data, mem, &raw mut err) });
}
