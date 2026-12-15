# Formal verification (Anneal)

Proofs of the safe core with [Anneal](https://github.com/google/anneal)
0.2.0-alpha.18 (Lean 4 over captured MIR, Profile v2).

Status:

| Function | Spec | Proof |
|---|---|---|
| `span::first` | exact result, no panic | done |
| `span::last` | exact result, no panic, no wrap | done |
| `span::shrink` | exact result, no panic, no wrap | done |
| `span::slice` | exact result, no panic | todo (`sorry`) |
| `span::convert_len` | exact result, never divides by zero | todo (`sorry`) |

`Spec.lean` also proves that the exact results keep every range inside
`0..=len` (`*_in_bounds`).

`anneal/lib.rs` compiles only the safe modules from `src/` (via `#[path]`):
the FFI layer, `[lints]` and `[profile]` stay out of what Anneal captures.

## Run

Anneal only runs on x86-64 Linux:

```sh
docker build --platform linux/amd64 -t rustarthoolbox-anneal verification
docker run --rm --platform linux/amd64 -v "$PWD":/src:ro -v "$HOME/.cache/rustarthoolbox-anneal":/out \
  rustarthoolbox-anneal cargo anneal verify \
  --request /src/verification/anneal/span/request.json --artifacts /out/span
```

Under x86 emulation (Apple Silicon) the Lean sandbox cannot start (no user
namespaces or Landlock in qemu-user), so add `--allow-unsandboxed-elaboration`.
That taints the receipt but the proof is still kernel-checked; while any
`sorry` remains, `--allow-sorry-in-proof` is also needed.

`lean-check.sh <artifacts> <proof-dir>` re-checks only `Proof.lean` against an
earlier capture (about 1 min instead of 2):

```sh
docker run --rm --platform linux/amd64 -v "$PWD":/src:ro -v "$HOME/.cache/rustarthoolbox-anneal":/out \
  -v "$PWD/verification/lean-check.sh":/lean-check.sh:ro rustarthoolbox-anneal \
  /lean-check.sh /out/span /src/verification/anneal/span
```
