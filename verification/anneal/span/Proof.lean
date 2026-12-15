module
prelude
import Init.Data.BitVec.Lemmas
import Init.Data.Int.Order
import Init.Data.Nat.Lemmas
import Init.Data.Nat.MinMax
import Init.Omega
public import Expected
import Anneal.MirWp
import Anneal.MirWp.V2Memory
import Anneal.MirWp.V2ReturnMem
import Anneal.MirWp.V2StepShield

namespace Proof

open Trusted.MirAst Trusted.MirSemantics Anneal.MirWp

/-! ## Values -/

private abbrev usizeTy : MirTy := .int .isize false
private abbrev uv (b : BitVec 128) : Val := .scalar ⟨.isize, false, b⟩
private abbrev N : LocalSlot := .immediate none
private abbrev D : LocalSlot := .dead
private abbrev I (v : Val) : LocalSlot := .immediate (some v)
private abbrev M64 : Nat := 18446744073709551616

private theorem modulus_isize : intWidthModulus .isize = M64 := rfl

/-- A truncated `usize` is below `2^64`. -/
private theorem lt_of_trunc {b : BitVec 128} (hT : truncateBits .isize b = b) :
    b.toNat < M64 := by
  have hEq := congrArg BitVec.toNat hT
  rw [toNat_truncateBits, modulus_isize] at hEq
  rw [← hEq]
  exact Nat.mod_lt _ (by decide)

private theorem toNat_ofNat {n : Nat} (h : n < M64) : (BitVec.ofNat 128 n).toNat = n :=
  Nat.mod_eq_of_lt (Nat.lt_trans h (by decide))

private theorem trunc_ofNat {n : Nat} (h : n < M64) :
    truncateBits .isize (BitVec.ofNat 128 n) = BitVec.ofNat 128 n := by
  apply bitVec_eq_of_toNat_eq
  rw [toNat_truncateBits, modulus_isize, toNat_ofNat h]
  exact Nat.mod_eq_of_lt h

private theorem chk_usize {b : BitVec 128} (hT : truncateBits .isize b = b) :
    checkValV2 (uv b) usizeTy = true := checkValV2_int_iff.mpr ⟨b, rfl, hT⟩

private theorem decode_usize {b : BitVec 128} (hT : truncateBits .isize b = b) :
    decodeScalar ⟨.isize, false, b⟩ = Int.ofNat b.toNat := by
  unfold decodeScalar; rw [hT]; rfl

private theorem chkList {a b : BitVec 128} (hTa : truncateBits .isize a = a)
    (hTb : truncateBits .isize b = b) :
    checkValV2List [uv a, uv b] [usizeTy, usizeTy] = true := by
  have ha : checkVal (uv a) usizeTy = true := chk_usize hTa
  have hb : checkVal (uv b) usizeTy = true := chk_usize hTb
  simp only [checkValV2List, checkValV2, ha, hb, Bool.and_true]

private theorem chk_tuple {a b : BitVec 128} (hTa : truncateBits .isize a = a)
    (hTb : truncateBits .isize b = b) :
    checkValV2 (.tuple [uv a, uv b]) Captured.ty_0 = true := chkList hTa hTb

/-! ## `core` operations -/

/-- `usize::min` returns the smaller argument. -/
private theorem cmpMin_spec (m : MemoryState) {a b : BitVec 128}
    (hTa : truncateBits .isize a = a) (hTb : truncateBits .isize b = b) :
    ∃ r : BitVec 128, truncateBits .isize r = r ∧ r.toNat = min a.toNat b.toNat ∧
      execCoreCallOpWithMemOutcome m (.cmpMin .isize false)
        [(usizeTy, uv a), (usizeTy, uv b)] usizeTy = .ok (uv r) m := by
  have e : execCoreCallOpWithMemOutcome m (.cmpMin .isize false)
        [(usizeTy, uv a), (usizeTy, uv b)] usizeTy =
      CoreCallOutcome.ofExcept
        (if decide (decodeScalar ⟨.isize, false, a⟩ ≤ decodeScalar ⟨.isize, false, b⟩)
          then .ok (uv a, m) else .ok (uv b, m)) := rfl
  rw [e, decode_usize hTa, decode_usize hTb]
  cases Nat.decLe a.toNat b.toNat with
  | isTrue h =>
    have hd : decide (Int.ofNat a.toNat ≤ Int.ofNat b.toNat) = true :=
      decide_eq_true (Int.ofNat_le.mpr h)
    rw [hd]
    exact ⟨a, hTa, by rw [Nat.min_def]; simp only [h, ↓reduceIte], rfl⟩
  | isFalse h =>
    have hd : decide (Int.ofNat a.toNat ≤ Int.ofNat b.toNat) = false :=
      decide_eq_false (fun h' => h (Int.ofNat_le.mp h'))
    rw [hd]
    exact ⟨b, hTb, by rw [Nat.min_def]; simp only [h, ↓reduceIte], rfl⟩

/-- `a - b` on `usize` without wrap-around when `b ≤ a`. -/
private theorem sub_ok {a b : BitVec 128} (hTa : truncateBits .isize a = a)
    (hTb : truncateBits .isize b = b) (hle : b.toNat ≤ a.toNat) :
    evalBinOp .sub (uv a) (uv b) = .ok (uv (BitVec.ofNat 128 (a.toNat - b.toNat))) := by
  have ha := lt_of_trunc hTa
  have hb := lt_of_trunc hTb
  rw [evalBinOp_sub_unsigned_eq .isize (by rw [modulus_isize]; exact ha)
    (by rw [modulus_isize]; exact hb), modulus_isize]
  have ha' : a.toNat < 18446744073709551616 := ha
  have : Nat.mod (a.toNat + (M64 - b.toNat)) M64 = a.toNat - b.toNat := by
    show (a.toNat + (18446744073709551616 - b.toNat)) % 18446744073709551616 =
      a.toNat - b.toNat
    omega
  rw [this]

/-! ## Entry -/

/-- Arguments of a body taking `(usize, usize)`. -/
private theorem args2 {q : Query} {b : Body}
    (h : checkArgsMatchV2 q.args ((b.locals.drop 1).take b.argumentCount) = true)
    (hTys : (b.locals.drop 1).take b.argumentCount = [usizeTy, usizeTy]) :
    ∃ x y : BitVec 128, q.args = [uv x, uv y] ∧
      truncateBits .isize x = x ∧ truncateBits .isize y = y := by
  rw [hTys] at h
  let ⟨v0, r0, hC0, hv0, hR0⟩ := checkArgsMatchV2_cons_iff.mp h
  let ⟨v1, r1, hC1, hv1, hR1⟩ := checkArgsMatchV2_cons_iff.mp hR0
  have hNil := checkArgsMatchV2_nil_iff.mp hR1
  subst hNil hC1
  let ⟨x, hx, hTx⟩ := checkValV2_int_iff.mp hv0
  let ⟨y, hy, hTy⟩ := checkValV2_int_iff.mp hv1
  subst hx hy
  exact ⟨x, y, hC0, hTx, hTy⟩

/-- Arguments of a body taking `(usize, usize, bool)`. -/
private theorem args3b {q : Query} {b : Body}
    (h : checkArgsMatchV2 q.args ((b.locals.drop 1).take b.argumentCount) = true)
    (hTys : (b.locals.drop 1).take b.argumentCount = [usizeTy, usizeTy, .bool]) :
    ∃ (x y : BitVec 128) (f : Bool), q.args = [uv x, uv y, .bool f] ∧
      truncateBits .isize x = x ∧ truncateBits .isize y = y := by
  rw [hTys] at h
  let ⟨v0, r0, hC0, hv0, hR0⟩ := checkArgsMatchV2_cons_iff.mp h
  let ⟨v1, r1, hC1, hv1, hR1⟩ := checkArgsMatchV2_cons_iff.mp hR0
  let ⟨v2, r2, hC2, hv2, hR2⟩ := checkArgsMatchV2_cons_iff.mp hR1
  have hNil := checkArgsMatchV2_nil_iff.mp hR2
  subst hNil hC2 hC1
  let ⟨x, hx, hTx⟩ := checkValV2_int_iff.mp hv0
  let ⟨y, hy, hTy⟩ := checkValV2_int_iff.mp hv1
  let ⟨f, hf⟩ := checkValV2_bool_iff.mp hv2
  subst hx hy hf
  exact ⟨x, y, f, hC0, hTx, hTy⟩

/-- Arguments of a body taking `(usize, usize, usize)`. -/
private theorem args3 {q : Query} {b : Body}
    (h : checkArgsMatchV2 q.args ((b.locals.drop 1).take b.argumentCount) = true)
    (hTys : (b.locals.drop 1).take b.argumentCount = [usizeTy, usizeTy, usizeTy]) :
    ∃ x y z : BitVec 128, q.args = [uv x, uv y, uv z] ∧
      truncateBits .isize x = x ∧ truncateBits .isize y = y ∧
      truncateBits .isize z = z := by
  rw [hTys] at h
  let ⟨v0, r0, hC0, hv0, hR0⟩ := checkArgsMatchV2_cons_iff.mp h
  let ⟨v1, r1, hC1, hv1, hR1⟩ := checkArgsMatchV2_cons_iff.mp hR0
  let ⟨v2, r2, hC2, hv2, hR2⟩ := checkArgsMatchV2_cons_iff.mp hR1
  have hNil := checkArgsMatchV2_nil_iff.mp hR2
  subst hNil hC2 hC1
  let ⟨x, hx, hTx⟩ := checkValV2_int_iff.mp hv0
  let ⟨y, hy, hTy⟩ := checkValV2_int_iff.mp hv1
  let ⟨z, hz, hTz⟩ := checkValV2_int_iff.mp hv2
  subst hx hy hz
  exact ⟨x, y, z, hC0, hTx, hTy, hTz⟩

/-- Turn a deterministic run into a satisfied contract. -/
private theorem post_of_runs {defId : Nat} {q : Query} {s₀ : State} {out : TerminalOut}
    {post : TerminalOut → Prop}
    (hInit : initStateV2 (entryProgForBody Captured.program defId) q = .ok s₀)
    (hRuns : RunsV2 (entryProgForBody Captured.program defId) (fun o => o = out) s₀)
    (hPost : post out) :
    SatisfiesPostV2 (entryProgForBody Captured.program defId) q post := by
  have hRes := wellFormed_and_behaviorV2_of_runsV2 hInit hRuns
  refine ⟨hRes.1, fun o hBeh => ?_⟩
  rw [behaviorV2_eq_of_runsV2 hInit hRuns hBeh]
  exact hPost

/-- The aggregate `(a, b)` of two moved-out `usize` locals. -/
private theorem agg_ok {l l' : List LocalSlot} {m : MemoryState} {bl : List MirTy}
    {vt : List VTableDesc} {ops : List Operand} {a b : BitVec 128}
    (hTa : truncateBits .isize a = a) (hTb : truncateBits .isize b = b)
    (hArgs : evalArgOperandsV2 bl l m ops = .ok ([(usizeTy, uv a), (usizeTy, uv b)], l', m)) :
    evalRvalueV2 bl l m Captured.ty_0 (.aggregateStruct Captured.ty_0 ops) vt =
      .ok (.tuple [uv a, uv b], l', m) := by
  unfold evalRvalueV2
  simp only [hArgs]
  rw [show typedArgsMatchV2 [(usizeTy, uv a), (usizeTy, uv b)] [usizeTy, usizeTy] = true
    from rfl, show argValues [(usizeTy, uv a), (usizeTy, uv b)] = [uv a, uv b] from rfl,
    chkList hTa hTb]
  rfl

/-! ## `span::first` (body 0) -/

private noncomputable abbrev prg0 : Program := entryProgForBody Captured.program 0

private theorem first_runs {cm : CallerMemory} {bl bn br : BitVec 128}
    (hCM : validCallerMemory cm = true)
    (hTl : truncateBits .isize bl = bl) (hTn : truncateBits .isize bn = bn)
    (hTr : truncateBits .isize br = br)
    (hCall : execCoreCallOpWithMemOutcome (entryMemoryWithCaller cm)
        (.cmpMin .isize false) [(usizeTy, uv bn), (usizeTy, uv bl)] usizeTy =
      .ok (uv br) (entryMemoryWithCaller cm)) :
    RunsV2 prg0 (fun o => o = .returned ⟨.tuple [uv 0, uv br], cm⟩)
      (stateV2 (frameV2 0 0 0 [N, I (uv bl), I (uv bn), D, D, D]) cm
        (entryMemoryWithCaller cm)) :=
  runsV2_step rfl <| runsV2_step rfl <|
  runsV2_step (evalStepV2_assign_local rfl rfl rfl rfl
    (evalRvalueV2_use_copy_ok rfl rfl rfl) (writePlaceDestV2_immediate_ok (chk_usize hTn) rfl rfl)) <|
  runsV2_step rfl <|
  runsV2_step (evalStepV2_assign_local rfl rfl rfl rfl
    (evalRvalueV2_use_copy_ok rfl rfl rfl) (writePlaceDestV2_immediate_ok (chk_usize hTl) rfl rfl)) <|
  runsV2_step (evalStepV2_coreCall_ok (callers := []) rfl rfl rfl rfl rfl rfl rfl rfl
    hCall (writePlaceV2_immediate_ok (chk_usize hTr) rfl rfl)) <|
  runsV2_step rfl <| runsV2_step rfl <|
  runsV2_step (evalStepV2_assign_local rfl rfl rfl rfl (agg_ok (by rfl) hTr rfl)
    (writePlaceDestV2_immediate_ok (chk_tuple (by rfl) hTr) rfl rfl)) <|
  runsV2_step rfl <|
  runsV2_done (evalStepV2_return_entry_ok hCM rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl) rfl

private theorem first_contract :
    BodySatisfiesSafeContractV2 Captured.program 0 Captured.body_0
      (Spec.total Spec.firstPost) := by
  refine ⟨rfl, by unfold BodyStaticAdmittedV2; decide, fun q hValid _ => ?_⟩
  let ⟨bl, bn, hArgs, hTl, hTn⟩ := args2 hValid.2.1 rfl
  let ctx : BodyCtx := ⟨Captured.program, 0, Captured.body_0⟩
  have hInit := ctx.initStateV2_ok_frameV2 rfl (by unfold BodyStaticAdmittedV2; decide) hValid
  rw [hArgs] at hInit
  let ⟨br, hTr, hMin, hCall⟩ := cmpMin_spec (entryMemoryWithCaller q.callerMem) hTn hTl
  refine post_of_runs hInit (first_runs hValid.1 hTl hTn hTr hCall) ?_
  unfold SafeContractV2.post Spec.total Spec.firstPost Spec.returnsRange
  dsimp only
  rw [hArgs]
  exact ⟨rfl, ⟨rfl, rfl, rfl⟩, ⟨rfl, rfl, hMin⟩⟩

/-! ## `span::last` (body 1) -/

private noncomputable abbrev prg1 : Program := entryProgForBody Captured.program 1

private theorem last_runs {cm : CallerMemory} {bl bn br : BitVec 128}
    (hCM : validCallerMemory cm = true)
    (hTl : truncateBits .isize bl = bl) (hTn : truncateBits .isize bn = bn)
    (hTr : truncateBits .isize br = br) (hle : br.toNat ≤ bl.toNat)
    (hCall : execCoreCallOpWithMemOutcome (entryMemoryWithCaller cm)
        (.cmpMin .isize false) [(usizeTy, uv bn), (usizeTy, uv bl)] usizeTy =
      .ok (uv br) (entryMemoryWithCaller cm)) :
    RunsV2 prg1 (fun o => o = .returned
        ⟨.tuple [uv (BitVec.ofNat 128 (bl.toNat - br.toNat)), uv br], cm⟩)
      (stateV2 (frameV2 1 0 0 [N, I (uv bl), I (uv bn), D, D, D, D, D, D, D]) cm
        (entryMemoryWithCaller cm)) := by
  have hdLt : bl.toNat - br.toNat < M64 :=
    Nat.lt_of_le_of_lt (Nat.sub_le _ _) (lt_of_trunc hTl)
  have hTd := trunc_ofNat hdLt
  have hSub : evalRvalueV2 Captured.body_1.locals
      [N, I (uv bl), I (uv bn), I (uv br), D, D, N, I (uv bl), I (uv br), D]
      (entryMemoryWithCaller cm) usizeTy
      (.binaryOp .sub (.move ⟨7, []⟩) (.move ⟨8, []⟩)) Captured.body_1.vtables =
      .ok (uv (BitVec.ofNat 128 (bl.toNat - br.toNat)),
        [N, I (uv bl), I (uv bn), I (uv br), D, D, N, N, N, D],
        entryMemoryWithCaller cm) := by
    have e : evalRvalueV2 Captured.body_1.locals
        [N, I (uv bl), I (uv bn), I (uv br), D, D, N, I (uv bl), I (uv br), D]
        (entryMemoryWithCaller cm) usizeTy
        (.binaryOp .sub (.move ⟨7, []⟩) (.move ⟨8, []⟩)) Captured.body_1.vtables =
        (match evalBinOp .sub (uv bl) (uv br) with
          | .error k => .error k
          | .ok res => .ok (res, [N, I (uv bl), I (uv bn), I (uv br), D, D, N, N, N, D],
              entryMemoryWithCaller cm)) := rfl
    rw [e, sub_ok hTl hTr hle]
  exact
    runsV2_step rfl <| runsV2_step rfl <|
    runsV2_step (evalStepV2_assign_local rfl rfl rfl rfl
      (evalRvalueV2_use_copy_ok rfl rfl rfl) (writePlaceDestV2_immediate_ok (chk_usize hTn) rfl rfl)) <|
    runsV2_step rfl <|
    runsV2_step (evalStepV2_assign_local rfl rfl rfl rfl
      (evalRvalueV2_use_copy_ok rfl rfl rfl) (writePlaceDestV2_immediate_ok (chk_usize hTl) rfl rfl)) <|
    runsV2_step (evalStepV2_coreCall_ok (callers := []) rfl rfl rfl rfl rfl rfl rfl rfl
      hCall (writePlaceV2_immediate_ok (chk_usize hTr) rfl rfl)) <|
    runsV2_step rfl <| runsV2_step rfl <| runsV2_step rfl <| runsV2_step rfl <|
    runsV2_step (evalStepV2_assign_local rfl rfl rfl rfl
      (evalRvalueV2_use_copy_ok rfl rfl rfl) (writePlaceDestV2_immediate_ok (chk_usize hTl) rfl rfl)) <|
    runsV2_step rfl <|
    runsV2_step (evalStepV2_assign_local rfl rfl rfl rfl
      (evalRvalueV2_use_copy_ok rfl rfl rfl) (writePlaceDestV2_immediate_ok (chk_usize hTr) rfl rfl)) <|
    runsV2_step (evalStepV2_assign_local rfl rfl rfl rfl hSub
      (writePlaceDestV2_immediate_ok (chk_usize hTd) rfl rfl)) <|
    runsV2_step rfl <| runsV2_step rfl <| runsV2_step rfl <|
    runsV2_step (evalStepV2_assign_local rfl rfl rfl rfl
      (evalRvalueV2_use_copy_ok rfl rfl rfl) (writePlaceDestV2_immediate_ok (chk_usize hTr) rfl rfl)) <|
    runsV2_step (evalStepV2_assign_local rfl rfl rfl rfl (agg_ok hTd hTr rfl)
      (writePlaceDestV2_immediate_ok (chk_tuple hTd hTr) rfl rfl)) <|
    runsV2_step rfl <| runsV2_step rfl <| runsV2_step rfl <|
    runsV2_done (evalStepV2_return_entry_ok hCM rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl) rfl

private theorem last_contract :
    BodySatisfiesSafeContractV2 Captured.program 1 Captured.body_1
      (Spec.total Spec.lastPost) := by
  refine ⟨rfl, by unfold BodyStaticAdmittedV2; decide, fun q hValid _ => ?_⟩
  let ⟨bl, bn, hArgs, hTl, hTn⟩ := args2 hValid.2.1 rfl
  let ctx : BodyCtx := ⟨Captured.program, 1, Captured.body_1⟩
  have hInit := ctx.initStateV2_ok_frameV2 rfl (by unfold BodyStaticAdmittedV2; decide) hValid
  rw [hArgs] at hInit
  let ⟨br, hTr, hMin, hCall⟩ := cmpMin_spec (entryMemoryWithCaller q.callerMem) hTn hTl
  have hle : br.toNat ≤ bl.toNat := by rw [hMin]; exact Nat.min_le_right _ _
  have hdLt : bl.toNat - br.toNat < M64 :=
    Nat.lt_of_le_of_lt (Nat.sub_le _ _) (lt_of_trunc hTl)
  refine post_of_runs hInit (last_runs hValid.1 hTl hTn hTr hle hCall) ?_
  unfold SafeContractV2.post Spec.total Spec.lastPost Spec.returnsRange
  dsimp only
  rw [hArgs]
  exact ⟨rfl, ⟨rfl, rfl, by rw [toNat_ofNat hdLt, hMin]⟩, ⟨rfl, rfl, hMin⟩⟩

/-! ## `span::shrink` (body 2) -/

private noncomputable abbrev prg2 : Program := entryProgForBody Captured.program 2

private theorem sub_rv2 {cm : CallerMemory} {bl bn br bo : BitVec 128} {f : Bool}
    (hTl : truncateBits .isize bl = bl) (hTr : truncateBits .isize br = br)
    (hle : br.toNat ≤ bl.toNat) :
    evalRvalueV2 Captured.body_2.locals
      [N, I (uv bl), I (uv bn), I (.bool f), I (uv br), D, D, I (uv bo), D, N,
        I (uv bl), I (uv br)]
      (entryMemoryWithCaller cm) usizeTy
      (.binaryOp .sub (.move ⟨10, []⟩) (.move ⟨11, []⟩)) Captured.body_2.vtables =
      .ok (uv (BitVec.ofNat 128 (bl.toNat - br.toNat)),
        [N, I (uv bl), I (uv bn), I (.bool f), I (uv br), D, D, I (uv bo), D, N, N, N],
        entryMemoryWithCaller cm) := by
  have e : evalRvalueV2 Captured.body_2.locals
      [N, I (uv bl), I (uv bn), I (.bool f), I (uv br), D, D, I (uv bo), D, N,
        I (uv bl), I (uv br)]
      (entryMemoryWithCaller cm) usizeTy
      (.binaryOp .sub (.move ⟨10, []⟩) (.move ⟨11, []⟩)) Captured.body_2.vtables =
      (match evalBinOp .sub (uv bl) (uv br) with
        | .error k => .error k
        | .ok res => .ok (res,
            [N, I (uv bl), I (uv bn), I (.bool f), I (uv br), D, D, I (uv bo), D, N, N, N],
            entryMemoryWithCaller cm)) := rfl
  rw [e, sub_ok hTl hTr hle]

private theorem shrink_runs {cm : CallerMemory} {bl bn br : BitVec 128} (f : Bool)
    (hCM : validCallerMemory cm = true)
    (hTl : truncateBits .isize bl = bl) (hTn : truncateBits .isize bn = bn)
    (hTr : truncateBits .isize br = br) (hle : br.toNat ≤ bl.toNat)
    (hCall : execCoreCallOpWithMemOutcome (entryMemoryWithCaller cm)
        (.cmpMin .isize false) [(usizeTy, uv bn), (usizeTy, uv bl)] usizeTy =
      .ok (uv br) (entryMemoryWithCaller cm)) :
    RunsV2 prg2 (fun o => o = .returned
        ⟨.tuple [uv (if f then br else 0), uv (BitVec.ofNat 128 (bl.toNat - br.toNat))], cm⟩)
      (stateV2 (frameV2 2 0 0 [N, I (uv bl), I (uv bn), I (.bool f), D, D, D, D, D, D, D, D])
        cm (entryMemoryWithCaller cm)) := by
  have hdLt : bl.toNat - br.toNat < M64 :=
    Nat.lt_of_le_of_lt (Nat.sub_le _ _) (lt_of_trunc hTl)
  have hTd := trunc_ofNat hdLt
  have hTo : truncateBits .isize (if f then br else 0) = (if f then br else 0) := by
    cases f
    · rfl
    · exact hTr
  have hBool : checkValV2 (.bool f) .bool = true := checkValV2_bool_iff.mpr ⟨f, rfl⟩
  -- Everything up to the `switchInt` on `front`.
  have hPre : ∀ {post : TerminalOut → Prop},
      RunsV2 prg2 post (stateV2 (frameV2 2 1 5
        [N, I (uv bl), I (uv bn), I (.bool f), I (uv br), D, D, N, I (.bool f), D, D, D])
        cm (entryMemoryWithCaller cm)) →
      RunsV2 prg2 post (stateV2 (frameV2 2 0 0
        [N, I (uv bl), I (uv bn), I (.bool f), D, D, D, D, D, D, D, D])
        cm (entryMemoryWithCaller cm)) := fun hRest =>
    runsV2_step rfl <| runsV2_step rfl <|
    runsV2_step (evalStepV2_assign_local rfl rfl rfl rfl
      (evalRvalueV2_use_copy_ok rfl rfl rfl) (writePlaceDestV2_immediate_ok (chk_usize hTn) rfl rfl)) <|
    runsV2_step rfl <|
    runsV2_step (evalStepV2_assign_local rfl rfl rfl rfl
      (evalRvalueV2_use_copy_ok rfl rfl rfl) (writePlaceDestV2_immediate_ok (chk_usize hTl) rfl rfl)) <|
    runsV2_step (evalStepV2_coreCall_ok (callers := []) rfl rfl rfl rfl rfl rfl rfl rfl
      hCall (writePlaceV2_immediate_ok (chk_usize hTr) rfl rfl)) <|
    runsV2_step rfl <| runsV2_step rfl <| runsV2_step rfl <| runsV2_step rfl <|
    runsV2_step (evalStepV2_assign_local rfl rfl rfl rfl
      (evalRvalueV2_use_copy_ok rfl rfl rfl) (writePlaceDestV2_immediate_ok hBool rfl rfl)) <|
    hRest
  -- Block 4, after `_7` holds the offset.
  have hPost : RunsV2 prg2 (fun o => o = .returned
        ⟨.tuple [uv (if f then br else 0), uv (BitVec.ofNat 128 (bl.toNat - br.toNat))], cm⟩)
      (stateV2 (frameV2 2 4 0
        [N, I (uv bl), I (uv bn), I (.bool f), I (uv br), D, D, I (uv (if f then br else 0)), N,
          D, D, D])
        cm (entryMemoryWithCaller cm)) :=
    runsV2_step rfl <| runsV2_step rfl <| runsV2_step rfl <|
    runsV2_step (evalStepV2_assign_local rfl rfl rfl rfl
      (evalRvalueV2_use_copy_ok rfl rfl rfl) (writePlaceDestV2_immediate_ok (chk_usize hTl) rfl rfl)) <|
    runsV2_step rfl <|
    runsV2_step (evalStepV2_assign_local rfl rfl rfl rfl
      (evalRvalueV2_use_copy_ok rfl rfl rfl) (writePlaceDestV2_immediate_ok (chk_usize hTr) rfl rfl)) <|
    runsV2_step (evalStepV2_assign_local rfl rfl rfl rfl (sub_rv2 hTl hTr hle)
      (writePlaceDestV2_immediate_ok (chk_usize hTd) rfl rfl)) <|
    runsV2_step rfl <| runsV2_step rfl <|
    runsV2_step (evalStepV2_assign_local rfl rfl rfl rfl (agg_ok hTo hTd rfl)
      (writePlaceDestV2_immediate_ok (chk_tuple hTo hTd) rfl rfl)) <|
    runsV2_step rfl <| runsV2_step rfl <| runsV2_step rfl <|
    runsV2_done (evalStepV2_return_entry_ok hCM rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl) rfl
  cases f with
  | true =>
    exact hPre <| runsV2_step rfl <|
      runsV2_step (evalStepV2_assign_local rfl rfl rfl rfl
        (evalRvalueV2_use_copy_ok rfl rfl rfl) (writePlaceDestV2_immediate_ok (chk_usize hTr) rfl rfl)) <|
      runsV2_step rfl hPost
  | false =>
    exact hPre <| runsV2_step rfl <| runsV2_step rfl <| runsV2_step rfl hPost

private theorem shrink_contract :
    BodySatisfiesSafeContractV2 Captured.program 2 Captured.body_2
      (Spec.total Spec.shrinkPost) := by
  refine ⟨rfl, by unfold BodyStaticAdmittedV2; decide, fun q hValid _ => ?_⟩
  let ⟨bl, bn, f, hArgs, hTl, hTn⟩ := args3b hValid.2.1 rfl
  let ctx : BodyCtx := ⟨Captured.program, 2, Captured.body_2⟩
  have hInit := ctx.initStateV2_ok_frameV2 rfl (by unfold BodyStaticAdmittedV2; decide) hValid
  rw [hArgs] at hInit
  let ⟨br, hTr, hMin, hCall⟩ := cmpMin_spec (entryMemoryWithCaller q.callerMem) hTn hTl
  have hle : br.toNat ≤ bl.toNat := by rw [hMin]; exact Nat.min_le_right _ _
  have hdLt : bl.toNat - br.toNat < M64 :=
    Nat.lt_of_le_of_lt (Nat.sub_le _ _) (lt_of_trunc hTl)
  refine post_of_runs hInit (shrink_runs f hValid.1 hTl hTn hTr hle hCall) ?_
  unfold SafeContractV2.post Spec.total Spec.shrinkPost Spec.returnsRange
  dsimp only
  rw [hArgs]
  refine ⟨rfl, ⟨rfl, rfl, ?_⟩, ⟨rfl, rfl, by rw [toNat_ofNat hdLt, hMin]⟩⟩
  cases f
  · rfl
  · exact hMin

/-! ## `span::slice` (body 3, calls `shrink`) -/

private noncomputable abbrev prg3 : Program := entryProgForBody Captured.program 3

/-- The caller frame of `slice` while `shrink` runs. -/
private abbrev sliceCaller (bl bo bc : BitVec 128) : FrameState :=
  frameV2 3 0 5 [N, I (uv bl), I (uv bo), I (uv bc), D, D, N, N, N, D, D, D, D]

private theorem slice_runs {cm : CallerMemory} {bl bo bc bm bk : BitVec 128}
    (hCM : validCallerMemory cm = true)
    (hTl : truncateBits .isize bl = bl) (hTo : truncateBits .isize bo = bo)
    (hTc : truncateBits .isize bc = bc)
    (hTm : truncateBits .isize bm = bm) (hle : bm.toNat ≤ bl.toNat)
    (hCall1 : execCoreCallOpWithMemOutcome (entryMemoryWithCaller cm)
        (.cmpMin .isize false) [(usizeTy, uv bo), (usizeTy, uv bl)] usizeTy =
      .ok (uv bm) (entryMemoryWithCaller cm))
    (hTk : truncateBits .isize bk = bk)
    (hCall2 : execCoreCallOpWithMemOutcome (entryMemoryWithCaller cm)
        (.cmpMin .isize false)
        [(usizeTy, uv bc), (usizeTy, uv (BitVec.ofNat 128 (bl.toNat - bm.toNat)))] usizeTy =
      .ok (uv bk) (entryMemoryWithCaller cm)) :
    RunsV2 prg3 (fun o => o = .returned ⟨.tuple [uv bm, uv bk], cm⟩)
      (stateV2 (frameV2 3 0 0 [N, I (uv bl), I (uv bo), I (uv bc), D, D, D, D, D, D, D, D, D])
        cm (entryMemoryWithCaller cm)) := by
  have hdLt : bl.toNat - bm.toNat < M64 :=
    Nat.lt_of_le_of_lt (Nat.sub_le _ _) (lt_of_trunc hTl)
  have hTd := trunc_ofNat hdLt
  have hBool : checkValV2 (.bool true) .bool = true := rfl
  exact
    runsV2_step rfl <| runsV2_step rfl <|
    runsV2_step (evalStepV2_assign_local rfl rfl rfl rfl
      (evalRvalueV2_use_copy_ok rfl rfl rfl) (writePlaceDestV2_immediate_ok (chk_usize hTl) rfl rfl)) <|
    runsV2_step rfl <|
    runsV2_step (evalStepV2_assign_local rfl rfl rfl rfl
      (evalRvalueV2_use_copy_ok rfl rfl rfl) (writePlaceDestV2_immediate_ok (chk_usize hTo) rfl rfl)) <|
    -- call `shrink(len, offset, true)`
    runsV2_step (evalStepV2_call_ok_imm (callers := []) rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl
      rfl rfl rfl
      (checkArgsMatchV2_cons_iff.mpr ⟨_, _, rfl, chk_usize hTl,
        checkArgsMatchV2_cons_iff.mpr ⟨_, _, rfl, chk_usize hTo,
          checkArgsMatchV2_cons_iff.mpr ⟨_, _, rfl, rfl, rfl⟩⟩⟩)
      rfl rfl rfl rfl rfl rfl) <|
    -- inside `shrink`
    runsV2_step rfl <| runsV2_step rfl <|
    runsV2_step (evalStepV2_assign_local_callers rfl rfl rfl rfl
      (evalRvalueV2_use_copy_ok rfl rfl rfl) (writePlaceDestV2_immediate_ok (chk_usize hTo) rfl rfl)) <|
    runsV2_step rfl <|
    runsV2_step (evalStepV2_assign_local_callers rfl rfl rfl rfl
      (evalRvalueV2_use_copy_ok rfl rfl rfl) (writePlaceDestV2_immediate_ok (chk_usize hTl) rfl rfl)) <|
    runsV2_step (evalStepV2_coreCall_ok rfl rfl rfl rfl rfl rfl rfl rfl
      hCall1 (writePlaceV2_immediate_ok (chk_usize hTm) rfl rfl)) <|
    runsV2_step rfl <| runsV2_step rfl <| runsV2_step rfl <| runsV2_step rfl <|
    runsV2_step (evalStepV2_assign_local_callers rfl rfl rfl rfl
      (evalRvalueV2_use_copy_ok rfl rfl rfl) (writePlaceDestV2_immediate_ok hBool rfl rfl)) <|
    runsV2_step rfl <|
    runsV2_step (evalStepV2_assign_local_callers rfl rfl rfl rfl
      (evalRvalueV2_use_copy_ok rfl rfl rfl) (writePlaceDestV2_immediate_ok (chk_usize hTm) rfl rfl)) <|
    runsV2_step rfl <|
    runsV2_step rfl <| runsV2_step rfl <| runsV2_step rfl <|
    runsV2_step (evalStepV2_assign_local_callers rfl rfl rfl rfl
      (evalRvalueV2_use_copy_ok rfl rfl rfl) (writePlaceDestV2_immediate_ok (chk_usize hTl) rfl rfl)) <|
    runsV2_step rfl <|
    runsV2_step (evalStepV2_assign_local_callers rfl rfl rfl rfl
      (evalRvalueV2_use_copy_ok rfl rfl rfl) (writePlaceDestV2_immediate_ok (chk_usize hTm) rfl rfl)) <|
    runsV2_step (evalStepV2_assign_local_callers rfl rfl rfl rfl (sub_rv2 (f := true) (bo := bm) hTl hTm hle)
      (writePlaceDestV2_immediate_ok (chk_usize hTd) rfl rfl)) <|
    runsV2_step rfl <| runsV2_step rfl <|
    runsV2_step (evalStepV2_assign_local_callers rfl rfl rfl rfl (agg_ok hTm hTd rfl)
      (writePlaceDestV2_immediate_ok (chk_tuple hTm hTd) rfl rfl)) <|
    runsV2_step rfl <| runsV2_step rfl <| runsV2_step rfl <|
    -- return into `slice`
    runsV2_step (evalStepV2_return_call_ok rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl
      rfl rfl rfl rfl rfl rfl (writePlaceV2_immediate_ok (chk_tuple hTm hTd) rfl rfl)) <|
    -- back in `slice`
    runsV2_step rfl <| runsV2_step rfl <| runsV2_step rfl <| runsV2_step rfl <|
    runsV2_step (evalStepV2_assign_local rfl rfl rfl rfl rfl
      (writePlaceDestV2_immediate_ok (chk_usize hTm) rfl rfl)) <|
    runsV2_step rfl <|
    runsV2_step (evalStepV2_assign_local rfl rfl rfl rfl rfl
      (writePlaceDestV2_immediate_ok (chk_usize hTd) rfl rfl)) <|
    runsV2_step rfl <| runsV2_step rfl <|
    runsV2_step (evalStepV2_assign_local rfl rfl rfl rfl
      (evalRvalueV2_use_copy_ok rfl rfl rfl) (writePlaceDestV2_immediate_ok (chk_usize hTm) rfl rfl)) <|
    runsV2_step rfl <| runsV2_step rfl <|
    runsV2_step (evalStepV2_assign_local rfl rfl rfl rfl
      (evalRvalueV2_use_copy_ok rfl rfl rfl) (writePlaceDestV2_immediate_ok (chk_usize hTc) rfl rfl)) <|
    runsV2_step rfl <|
    runsV2_step (evalStepV2_assign_local rfl rfl rfl rfl
      (evalRvalueV2_use_copy_ok rfl rfl rfl) (writePlaceDestV2_immediate_ok (chk_usize hTd) rfl rfl)) <|
    runsV2_step (evalStepV2_coreCall_ok (callers := []) rfl rfl rfl rfl rfl rfl rfl rfl
      hCall2 (writePlaceV2_immediate_ok (chk_usize hTk) rfl rfl)) <|
    runsV2_step rfl <| runsV2_step rfl <|
    runsV2_step (evalStepV2_assign_local rfl rfl rfl rfl (agg_ok hTm hTk rfl)
      (writePlaceDestV2_immediate_ok (chk_tuple hTm hTk) rfl rfl)) <|
    runsV2_step rfl <| runsV2_step rfl <| runsV2_step rfl <| runsV2_step rfl <|
    runsV2_done (evalStepV2_return_entry_ok hCM rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl) rfl

private theorem slice_contract :
    BodySatisfiesSafeContractV2 Captured.program 3 Captured.body_3
      (Spec.total Spec.slicePost) := by
  refine ⟨rfl, by unfold BodyStaticAdmittedV2; decide, fun q hValid _ => ?_⟩
  let ⟨bl, bo, bc, hArgs, hTl, hTo, hTc⟩ := args3 hValid.2.1 rfl
  let ctx : BodyCtx := ⟨Captured.program, 3, Captured.body_3⟩
  have hInit := ctx.initStateV2_ok_frameV2 rfl (by unfold BodyStaticAdmittedV2; decide) hValid
  rw [hArgs] at hInit
  let m := entryMemoryWithCaller q.callerMem
  let ⟨bm, hTm, hMin1, hCall1⟩ := cmpMin_spec m hTo hTl
  have hle : bm.toNat ≤ bl.toNat := by rw [hMin1]; exact Nat.min_le_right _ _
  have hdLt : bl.toNat - bm.toNat < M64 :=
    Nat.lt_of_le_of_lt (Nat.sub_le _ _) (lt_of_trunc hTl)
  let ⟨bk, hTk, hMin2, hCall2⟩ := cmpMin_spec m hTc (trunc_ofNat hdLt)
  refine post_of_runs hInit
    (slice_runs hValid.1 hTl hTo hTc hTm hle hCall1 hTk hCall2) ?_
  unfold SafeContractV2.post Spec.total Spec.slicePost Spec.returnsRange
  dsimp only
  rw [hArgs]
  refine ⟨rfl, ⟨rfl, rfl, hMin1⟩, ⟨rfl, rfl, ?_⟩⟩
  rw [hMin2, toNat_ofNat hdLt, hMin1]

public theorem verify : Expected.claim := by
  refine ⟨rfl, rfl, rfl, rfl, rfl, by decide, ?_, first_contract, last_contract, shrink_contract, slice_contract, sorry⟩
  sorry

end Proof
