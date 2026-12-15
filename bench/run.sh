#!/bin/sh
# Compare this library with upstream arthoolbox-c using hyperfine.
# usage: bench/run.sh <upstream-src-dir> <upstream-release-build-dir>
set -eu
UP=$1 UPB=$2 OUT=${OUT:-build/bench}
mkdir -p "$OUT"
cargo build --release -q
cc -O3 -DNDEBUG -Iinclude -I"$UPB/include" bench/bench.c \
  target/release/librustarthoolbox_c.a -o "$OUT/bench-rust"
cc -O3 -DNDEBUG -I"$UP/include" -I"$UPB/include" bench/bench.c \
  "$UPB/src/atb/libatb.a" -o "$OUT/bench-c"
for w in "fromint 1000000" "getintbase 300000000" "find 600" "rfind 600" \
  "firstof 600" "fill 2000" "copy 2000" "compare 2000" "ratio 60000000" \
  "timespec 200000000"; do
  set -- $w
  hyperfine -N -w 2 -r 10 -n "C $1" "$OUT/bench-c $1 $2" -n "Rust $1" "$OUT/bench-rust $1 $2"
done
