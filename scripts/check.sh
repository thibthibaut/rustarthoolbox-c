#!/bin/sh
# Every check this repository enforces. Lint warnings are errors here.
#   scripts/check.sh          fmt, clippy, Rust tests, Miri, C++ suite (Debug + Release)
#   scripts/check.sh --quick  fmt, clippy, Rust tests (run by .githooks/pre-commit)
set -eu
cd "$(dirname "$0")/.."

cargo fmt --check
cargo clippy --all-targets --locked -- -D warnings
cargo test --locked --quiet

[ "${1:-}" = "--quick" ] && exit 0

cargo +nightly miri test --locked --quiet

# AtbTimeTest.RetryCall is excluded: it expects nanosleep within 5% and
# fails on macOS with upstream C too. AtbFunctionalTest.InvokeUnsafely fails
# in Release with upstream C too (header-only macro, not built from Rust).
for type in Debug Release; do
  dir="build/check-$type"
  cmake -S . -B "$dir" -DCMAKE_BUILD_TYPE="$type" -DBUILD_SHARED_LIBS=OFF \
    -DATB_ENABLE_TESTING=ON > /dev/null
  cmake --build "$dir" -j 8 > /dev/null
  exclude='AtbTimeTest.RetryCall'
  [ "$type" = Release ] && exclude="$exclude|AtbFunctionalTest.InvokeUnsafely"
  (cd "$dir" && ctest -j 8 --output-on-failure -E "$exclude")
done
