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
cargo test                                   # Rust unit tests of the safe core
cmake -S . -B build -DCMAKE_BUILD_TYPE=Debug -DATB_ENABLE_TESTING=ON
cmake --build build && (cd build && ctest)   # upstream C++ suite against the Rust lib
```

The C++ suite needs GoogleTest and a Debug build: it relies on
`EXPECT_DEBUG_DEATH`. `AtbTimeTest.RetryCall` fails on macOS with upstream C
too, because `nanosleep` oversleeps past the test's 5% tolerance.

## Differences from upstream

- `atb_String_FromInt_i` writes negative values as `-` + magnitude in every
  base. Upstream wrote the two's complement past the destination buffer when
  the base was not decimal.
- `atb_timespec_Set` returns `false` when the nanosecond conversion
  overflows. Upstream returned `true` and stored the unconverted stamp.
- Preconditions (upstream `assert`s) are always checked, with the same
  messages. A violation aborts in every build type, where upstream had
  undefined behaviour with `NDEBUG`.
- Only a static library is built.

Kept as upstream, because its tests require them: `atb_Ratio_Inv` of a zero
numerator gives a zero denominator. `atb_Ratio_Apply_*` falls back to
`value / den * num` on overflow, which loses precision. Span `Compare`
orders by size first, then bytewise like `memcmp`.

The upstream tests needed two compiler-portability fixes to build with
clang (`<iomanip>` includes, `if constexpr` on `this->`).

## License

Apache-2.0, as upstream (see `LICENSE`).
