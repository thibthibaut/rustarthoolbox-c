module
prelude
public import Trusted.MirSemantics
import Init.Omega
import Init.Data.Nat.MinMax

@[expose] public section

/-!
Contracts for `src/span.rs`. Every function is total: it never panics or
faults (`EffectMaskV2.noAbort`) and leaves caller memory unchanged. The
`(offset, len)` results are stated as exact values, from which the in-bounds
property `offset + len ≤ len_in` follows (see the `*_in_bounds` theorems).
-/

namespace Spec

open Trusted.MirAst Trusted.MirSemantics

/-- `v` is a `usize` holding `n`. -/
def isUsize (v : Val) (n : Nat) : Prop :=
  match v with
  | .scalar s => s.width = .isize ∧ s.signed = false ∧ s.bits.toNat = n
  | _ => False

/-- `out` returned the range `(off, cnt)` and left caller memory alone. -/
def returnsRange (q : Query) (out : Out) (off cnt : Nat) : Prop :=
  out.callerMem = q.callerMem ∧
  match out.ret with
  | .tuple [o, c] => isUsize o off ∧ isUsize c cnt
  | _ => False

/-- A contract that forbids panics and constrains the returned value. -/
def total (post : Query → Out → Prop) : SafeContractV2 :=
  { effects := EffectMaskV2.noAbort, postReturn := post }

/-- `first(len, n) = (0, min n len)`. -/
def firstPost (q : Query) (out : Out) : Prop :=
  match q.args with
  | [.scalar len, .scalar n] =>
    returnsRange q out 0 (min n.bits.toNat len.bits.toNat)
  | _ => False

/-- `last(len, n) = (len - m, m)` with `m = min n len`. -/
def lastPost (q : Query) (out : Out) : Prop :=
  match q.args with
  | [.scalar len, .scalar n] =>
    let m := min n.bits.toNat len.bits.toNat
    returnsRange q out (len.bits.toNat - m) m
  | _ => False

/-- `shrink(len, n, front) = (front ? m : 0, len - m)` with `m = min n len`. -/
def shrinkPost (q : Query) (out : Out) : Prop :=
  match q.args with
  | [.scalar len, .scalar n, .bool front] =>
    let m := min n.bits.toNat len.bits.toNat
    returnsRange q out (if front then m else 0) (len.bits.toNat - m)
  | _ => False

/-- `slice(len, offset, count) = (o, min count (len - o))` with
`o = min offset len`. -/
def slicePost (q : Query) (out : Out) : Prop :=
  match q.args with
  | [.scalar len, .scalar off, .scalar count] =>
    let o := min off.bits.toNat len.bits.toNat
    returnsRange q out o (min count.bits.toNat (len.bits.toNat - o))
  | _ => False

/-- `convert_len(len, from, to)`: `len * (from / to)` modulo `2^64` when
`from ≥ to`, else `len / (to / from)` (floor). Never divides by zero. -/
def convertLenPost (q : Query) (out : Out) : Prop :=
  match q.args with
  | [.scalar len, .scalar fr, .scalar to] =>
    let l := len.bits.toNat
    let f := fr.bits.toNat
    let t := to.bits.toNat
    out.callerMem = q.callerMem ∧
    isUsize out.ret (if t ≤ f then (l * (f / t)) % Nat.pow 2 64 else l / (t / f))
  | _ => False

def bodySpec (p : Program) (i : Nat) (post : Query → Out → Prop) : Prop :=
  match Trusted.MirSemantics.getElem? p.bodies i with
  | none => False
  | some body => BodySatisfiesSafeContractV2 p i body (total post)

def property (p : Program) : Prop :=
  bodySpec p 0 firstPost ∧ bodySpec p 1 lastPost ∧ bodySpec p 2 shrinkPost ∧
  bodySpec p 3 slicePost ∧ bodySpec p 4 convertLenPost

def specs : SpecsV2 := ⟨fun _ _ => True, property⟩

/-! Client sufficiency: the exact results imply the ranges stay in bounds. -/

theorem first_in_bounds (len n : Nat) : 0 + min n len ≤ len := by
  have := Nat.min_le_right n len; omega

theorem last_in_bounds (len n : Nat) :
    (len - min n len) + min n len ≤ len := by
  have := Nat.min_le_right n len; omega

theorem shrink_in_bounds (len n : Nat) (front : Bool) :
    (if front then min n len else 0) + (len - min n len) ≤ len := by
  have := Nat.min_le_right n len; cases front <;> simp <;> omega

theorem slice_in_bounds (len off count : Nat) :
    min off len + min count (len - min off len) ≤ len := by
  have := Nat.min_le_right off len
  have := Nat.min_le_right count (len - min off len); omega

end Spec

end
