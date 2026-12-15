#!/bin/sh
# usage: lean.sh <artifacts-dir> <proof-dir>; compiles Captured/Spec/Expected then checks Proof.lean
set -e
TC=$(ls -d /opt/anneal-cache/anneal/toolchain/*/ | head -1)
W=/tmp/w; B=/tmp/olean; mkdir -p $W $B
cp $1/capture/Captured.lean $1/generated/Expected.lean $2/Spec.lean $2/Proof.lean $W/
cd $W
export LEAN_PATH=$TC/share/anneal/prebuilt/lib:$TC/lean/lib/lean:$B
L="$TC/lean/bin/lean --root=$W"
$L -o $B/Captured.olean Captured.lean
$L -o $B/Spec.olean Spec.lean
$L -o $B/Expected.olean Expected.lean
$L Proof.lean
