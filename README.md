# rustarthoolbox-c

Rust rewrite of [arthoolbox-c](https://github.com/ArthurVal/arthoolbox-c)
(upstream commit `729234f`), keeping its C interface: same headers
(`include/atb/*.h`), same exported symbols, same struct layouts. C code links
the Rust static library as a drop-in replacement for upstream's `libatb.a`.

## Layout

| Path | What |
|---|---|
| `src/ratio.rs`, `src/string.rs`, `src/span.rs`, `src/time.rs` | Safe core, `#![forbid(unsafe_code)]`. Target for formal verification. |
| `src/ffi.rs` | The C ABI: the only `unsafe` code. Checks preconditions, turns pointers into slices, calls the core. |
| `include/` | Upstream headers, unchanged. Macro and `static inline` parts (`array.h`, `list.h`, `functional.h`, `ints.h`, ...) stay C. |
| `tests/` | Upstream gtest suite, plus `test_regressions.cpp`. |

## Build and test

```sh
scripts/check.sh           # everything: fmt, clippy, Rust tests, Miri, C++ suite (Debug + Release)
scripts/check.sh --quick   # fmt, clippy, Rust tests
git config core.hooksPath .githooks   # run --quick before every commit
```

Needs a stable Rust toolchain (MSRV 1.88), nightly with the `miri` component,
CMake and GoogleTest.

The C++ suite is upstream's, built against the Rust library. `check.sh`
excludes two tests that fail with upstream C as well:
`AtbTimeTest.RetryCall` (expects `nanosleep` within 5%, which macOS does not
meet) and, in Release only, `AtbFunctionalTest.InvokeUnsafely` (a header-only
macro, not built from Rust).

## Lint policy

Lints are set in `Cargo.toml` and `clippy.toml`. `check.sh` runs clippy with
`-D warnings`, so every warning blocks a commit.

- rustc: `unsafe_code` denied crate-wide (only `ffi` is exempt, in `lib.rs`),
  `unsafe_op_in_unsafe_fn`, `rust_2018_idioms`, `missing_docs`,
  `missing_debug_implementations`, `unreachable_pub`,
  `unused_qualifications`.
- clippy: the `all` and `pedantic` groups, plus restriction lints picked one
  by one, as clippy recommends for that group:
  - unsafe hygiene: `undocumented_unsafe_blocks`,
    `multiple_unsafe_ops_per_block`, `unnecessary_safety_comment`,
    `unnecessary_safety_doc`;
  - no hidden panics: `unwrap_used`, `expect_used`, `panic`,
    `indexing_slicing`, `todo`, `unimplemented`, `missing_assert_message`
    (all allowed in tests);
  - hygiene: `allow_attributes` and `allow_attributes_without_reason` (use
    `#[expect(.., reason = ..)]`), `dbg_macro`, `print_stdout`,
    `print_stderr`, `mem_forget`, `exit`, `std_instead_of_core`,
    `string_slice`, `fn_to_numeric_cast_any`.

## Differences from upstream

- `atb_String_FromInt_i` writes negative values as `-` + magnitude in every
  base. Upstream wrote the two's complement past the destination buffer when
  the base was not decimal.
- `atb_timespec_Set` returns `false` when the nanosecond conversion
  overflows. Upstream returned `true` and stored the unconverted stamp.
- Preconditions (upstream `assert`s) are always checked, with the same
  messages. A violation aborts in every build type, where upstream had
  undefined behaviour with `NDEBUG`. The death tests of functions now
  implemented in Rust use `EXPECT_DEATH` instead of `EXPECT_DEBUG_DEATH`.
- Span `Compare` returns -1, 0 or 1. Upstream returned `memcmp`'s raw value
  cast to `atb_Cmp_t`.
- Only a static library is built, for 64-bit little-endian Unix (LP64). Other
  targets fail at compile time.

Kept as upstream, because its tests require them: `atb_Ratio_Inv` of a zero
numerator gives a zero denominator. `atb_Ratio_Apply_*` falls back to
`value / den * num` on overflow, which loses precision. Span `Compare`
orders by size first, then bytewise like `memcmp`. Span `Copy` and `Fill`
copy byte-wise, so misaligned spans (e.g. from `atb_Span_u16_From_u8`) work.

The upstream tests needed two compiler-portability fixes to build with
clang (`<iomanip>` includes, `if constexpr` on `this->`).

## License

Apache-2.0, as upstream (see `LICENSE`).
