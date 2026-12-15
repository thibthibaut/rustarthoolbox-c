<p align="center">
  <img src="docs/logo.png" alt="rustarthoolbox-c: a rocket-powered toolbox" width="720">
</p>

<h1 align="center">rustarthoolbox-c</h1>

<h3 align="center">A faster, bug-free version of Arthoolbox, partially formally verified by Lean! Rust core with C bindings.</h3>

Drop-in replacement for [arthoolbox-c](https://github.com/ArthurVal/arthoolbox-c)
(upstream commit `729234f`): same headers (`include/atb/*.h`), same exported
symbols, same struct layouts. Swap `libatb.a` for `librustarthoolbox_c.a` and
your C code keeps compiling, just faster and safer.

- ⚡ **Up to 8× faster.** Faster on 6 of 10 heavy workloads, tied on the rest.
- 🐛 **Upstream bugs fixed.** A buffer underrun in `atb_String_FromInt_i` and
  a silent overflow in `atb_timespec_Set`, both pinned by regression tests.
- 🔒 **`unsafe` only at the border.** The core is `#![forbid(unsafe_code)]`.
  All `unsafe` lives in the C ABI layer, every block documented and run
  under Miri.
- 📐 **Proven in Lean.** `span::first`, `last`, `shrink` and `slice` are
  machine-checked with [Anneal](https://github.com/google/anneal): no panic,
  no overflow, exact result, ranges always in bounds. See
  [`verification/`](verification/README.md).
- ✅ **Upstream's own test suite passes**, built against the Rust library.

## ⚡ Benchmarks

[hyperfine](https://github.com/sharkdp/hyperfine): mean ± σ of 10 runs after
2 warm-ups, Apple M5 Pro, macOS. One C driver
([`bench/bench.c`](bench/bench.c)) links either library, and both print the
same checksum for every workload. Upstream is built `-O3 -DNDEBUG` (its
asserts compiled out); the Rust library is `--release` and keeps every
precondition check on.

| Workload | arthoolbox-c (ms) | rustarthoolbox-c (ms) | Speed-up |
|---|---:|---:|---:|
| `fromint`: int → string, bases 2/8/10/16, signed and unsigned (8M calls) | 490.8 ± 2.5 | **60.9 ± 1.3** | **8.06×** |
| `fill`: `Span_u32_Fill`, 16 MiB × 2000 | 1882.9 ± 37.4 | **285.8 ± 20.7** | **6.59×** |
| `timespec`: `timespec_Set` (200M calls) | 760.0 ± 11.4 | **315.6 ± 1.4** | **2.41×** |
| `firstof`: `StrView_Find_FirstOf`, 1 MiB × 600 | 578.1 ± 3.5 | **444.6 ± 13.3** | 1.30× |
| `getintbase`: base-prefix detection (300M calls) | 802.4 ± 13.1 | **659.7 ± 14.6** | 1.22× |
| `find`: `StrView_Find`, 1 MiB × 600 | 923.5 ± 54.0 | **777.9 ± 53.1** | 1.19× |
| `rfind`: `StrView_RFind`, 1 MiB × 600 | 912.2 ± 48.8 | 815.7 ± 52.3 | 1.12× |
| `copy`: `View_u32_Copy`, 16 MiB × 2000 | 481.6 ± 31.8 | 459.1 ± 10.7 | 1.05× |
| `ratio`: `Ratio_Apply_u64` + `Reduce` + `Compare` (60M each) | 544.4 ± 6.6 | 530.6 ± 4.9 | 1.03× |
| `compare`: `View_u32_Compare`, 16 MiB × 2000 | 632.6 ± 3.7 | 634.6 ± 3.8 | 1.00× |

`copy` and `compare` call libc `memcpy`/`memcmp` in both libraries and run
at memory bandwidth. `ratio` is bound by the divisions its semantics need.
For `rfind` and `copy` the difference is within the noise.

Reproduce (needs a Release build of upstream):

```sh
bench/run.sh <upstream-src-dir> <upstream-release-build-dir>
```

## Layout

| Path | What |
|---|---|
| `src/ratio.rs`, `src/string.rs`, `src/span.rs`, `src/time.rs` | Safe core, `#![forbid(unsafe_code)]`. Target for formal verification. |
| `src/ffi.rs` | The C ABI: the only `unsafe` code. Checks preconditions, turns pointers into slices, calls the core. |
| `include/` | Upstream headers, unchanged. Macro and `static inline` parts (`array.h`, `list.h`, `functional.h`, `ints.h`, ...) stay C. |
| `tests/` | Upstream gtest suite, plus `test_regressions.cpp`. |
| `verification/` | Lean specs and proofs (Anneal) for the safe core. |
| `bench/` | hyperfine comparison with upstream. |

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
