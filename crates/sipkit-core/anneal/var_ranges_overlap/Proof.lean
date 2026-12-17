module
prelude
import Init.Omega
import Init.Data.Nat.Lemmas
import Init.Data.Int.Order
public import Expected
import Anneal.MirWp
import Anneal.AiPcc.MirPcc
import Anneal.MirSymExecCall
import Anneal.MirSymExec.SymTree

namespace Proof

open Trusted.MirAst Trusted.MirSemantics Anneal.MirWp Anneal.MirSymExec
open Anneal.MirSymExec.SymTree Anneal.MirSymExecCall Anneal.MirTotal

private theorem toNat_ofNat_128 {n : Nat} (h : n < Nat.pow 2 128) :
    (BitVec.ofNat 128 n).toNat = n := Nat.mod_eq_of_lt h

private theorem lt128_of_lt64 {n : Nat} (h : n < Nat.pow 2 64) : n < Nat.pow 2 128 :=
  Nat.lt_trans h (by decide)

private theorem lt128_of_lt32 {n : Nat} (h : n < Nat.pow 2 32) : n < Nat.pow 2 128 :=
  Nat.lt_trans h (by decide)

/-! ## The symbolic path tree (one `rfl`) -/

private noncomputable abbrev sA0 : SymScalar := .cast .i64 false (.var 0 .i32 false)
private noncomputable abbrev sAL : SymScalar := .var 1 .i64 false
private noncomputable abbrev sB0 : SymScalar := .cast .i64 false (.var 2 .i32 false)
private noncomputable abbrev sBL : SymScalar := .var 3 .i64 false
private noncomputable abbrev sA1 : SymScalar := .binOp .add sA0 sAL
private noncomputable abbrev sB1 : SymScalar := .binOp .add sB0 sBL

/-- The eagerly evaluated `nonempty && overlap` checks, as the executor reports them. -/
private theorem overlap_tree :
    symProgExecTree (entryProgForBody Captured.program 0) [] 100
      (symProgEntry 0 Captured.body_0
        [.scalar (.var 0 .i32 false), .scalar (.var 1 .i64 false),
         .scalar (.var 2 .i32 false), .scalar (.var 3 .i64 false)]) =
    some (.splitBool (.cmp .lt sA0 sA1)
      (.splitBool (.cmp .lt sA0 sB1)
        (.ret (.conc (.bool false)) [])
        (.ret (.conc (.bool false)) []))
      (.splitBool (.cmp .lt sA0 sB1)
        (.splitBool (.cmp .lt sB0 sB1)
          (.ret (.conc (.bool false)) [])
          (.ret (.conc (.bool false)) []))
        (.splitBool (.cmp .lt sB0 sB1)
          (.ret (.conc (.bool false)) [])
          (.ret (.bool (.cmp .lt sB0 sA1)) [])))) := rfl

/-! ## Evaluating the symbolic scalars -/

private noncomputable def env (a0 al b0 bl : Nat) : SymEnv := fun i =>
  cond (Nat.beq i 0) (Spec.u32Val a0)
    (cond (Nat.beq i 1) (Spec.u64Val al)
      (cond (Nat.beq i 2) (Spec.u32Val b0) (Spec.u64Val bl)))

private theorem eval_cast32 (e : SymEnv) (i n : Nat) (h : n < Nat.pow 2 32)
    (hE : e i = Spec.u32Val n) :
    (SymScalar.cast .i64 false (.var i .i32 false)).eval e =
      ⟨.i64, false, BitVec.ofNat 128 n⟩ := by
  have hT : truncateBits .i32 (BitVec.ofNat 128 n) = BitVec.ofNat 128 n :=
    truncateBits_of_toNat_lt (by rw [toNat_ofNat_128 (lt128_of_lt32 h)]; exact h)
  dsimp only [SymScalar.eval]
  rw [hE]
  dsimp only [Spec.u32Val]
  rw [truncateBitsComp_eq, hT, evalIntToIntCastComp_eq, evalIntToIntCast_unsigned]
  dsimp only
  have h1 : Nat.mod n (intWidthModulus .i32) = n := Nat.mod_eq_of_lt h
  have h2 : Nat.mod n (intWidthModulus .i64) = n := Nat.mod_eq_of_lt (Nat.lt_trans h (by decide))
  rw [toNat_ofNat_128 (lt128_of_lt32 h), h1, h2]

private theorem eval_var64 (e : SymEnv) (i n : Nat) (h : n < Nat.pow 2 64)
    (hE : e i = Spec.u64Val n) :
    (SymScalar.var i .i64 false).eval e = ⟨.i64, false, BitVec.ofNat 128 n⟩ := by
  dsimp only [SymScalar.eval]
  rw [hE]
  dsimp only [Spec.u64Val]
  rw [truncateBitsComp_eq, truncateBits_i64_ofNat_lt h]

private theorem eval_add64 (e : SymEnv) (x y : SymScalar) (m n : Nat)
    (hm : m < Nat.pow 2 64) (hn : n < Nat.pow 2 64)
    (hx : x.eval e = ⟨.i64, false, BitVec.ofNat 128 m⟩)
    (hy : y.eval e = ⟨.i64, false, BitVec.ofNat 128 n⟩) :
    (SymScalar.binOp .add x y).eval e =
      ⟨.i64, false, BitVec.ofNat 128 (Nat.mod (m + n) (Nat.pow 2 64))⟩ := by
  have hlx : (BitVec.ofNat 128 m).toNat < intWidthModulus .i64 := by
    rw [toNat_ofNat_128 (lt128_of_lt64 hm)]; exact hm
  have hly : (BitVec.ofNat 128 n).toNat < intWidthModulus .i64 := by
    rw [toNat_ofNat_128 (lt128_of_lt64 hn)]; exact hn
  dsimp only [SymScalar.eval]
  rw [hx, hy, evalBinOpComp_eq, evalBinOp_add_unsigned_eq .i64 hlx hly]
  dsimp only
  rw [toNat_ofNat_128 (lt128_of_lt64 hm), toNat_ofNat_128 (lt128_of_lt64 hn)]
  rfl

private theorem eval_lt64 (e : SymEnv) (x y : SymScalar) (m n : Nat)
    (hm : m < Nat.pow 2 64) (hn : n < Nat.pow 2 64)
    (hx : x.eval e = ⟨.i64, false, BitVec.ofNat 128 m⟩)
    (hy : y.eval e = ⟨.i64, false, BitVec.ofNat 128 n⟩) :
    (SymBool.cmp .lt x y).eval e = decide (m < n) := by
  have hlx : (BitVec.ofNat 128 m).toNat < intWidthModulus .i64 := by
    rw [toNat_ofNat_128 (lt128_of_lt64 hm)]; exact hm
  have hly : (BitVec.ofNat 128 n).toNat < intWidthModulus .i64 := by
    rw [toNat_ofNat_128 (lt128_of_lt64 hn)]; exact hn
  dsimp only [SymBool.eval]
  rw [hx, hy, evalBinOpComp_eq, (evalBinOp_cmp_eq .i64 false _ _).2.2.1,
    decodeScalar_unsigned_of_lt hlx, decodeScalar_unsigned_of_lt hly,
    toNat_ofNat_128 (lt128_of_lt64 hm), toNat_ofNat_128 (lt128_of_lt64 hn)]
  dsimp only
  exact decide_eq_decide.mpr Int.ofNat_lt

private theorem eval_var32 (e : SymEnv) (i n : Nat) (h : n < Nat.pow 2 32)
    (hE : e i = Spec.u32Val n) :
    (SymScalar.var i .i32 false).eval e = ⟨.i32, false, BitVec.ofNat 128 n⟩ := by
  have hT : truncateBits .i32 (BitVec.ofNat 128 n) = BitVec.ofNat 128 n :=
    truncateBits_of_toNat_lt (by rw [toNat_ofNat_128 (lt128_of_lt32 h)]; exact h)
  dsimp only [SymScalar.eval]
  rw [hE]
  dsimp only [Spec.u32Val]
  rw [truncateBitsComp_eq, hT]

/-- The exact value, for every input in range. -/
private theorem overlap_holds : Spec.overlapProperty Captured.program := by
  intro a0 al b0 bl h0 h1 h2 h3
  have hA0 : a0 < Nat.pow 2 64 := Nat.lt_trans h0 (by decide)
  have hB0 : b0 < Nat.pow 2 64 := Nat.lt_trans h2 (by decide)
  have hMod : ∀ x : Nat, Nat.mod x (Nat.pow 2 64) < Nat.pow 2 64 :=
    fun x => Nat.mod_lt x (by decide)
  let e := env a0 al b0 bl
  have hsA0 : sA0.eval e = ⟨.i64, false, BitVec.ofNat 128 a0⟩ := eval_cast32 e 0 a0 h0 rfl
  have hsAL : sAL.eval e = ⟨.i64, false, BitVec.ofNat 128 al⟩ := eval_var64 e 1 al h1 rfl
  have hsB0 : sB0.eval e = ⟨.i64, false, BitVec.ofNat 128 b0⟩ := eval_cast32 e 2 b0 h2 rfl
  have hsBL : sBL.eval e = ⟨.i64, false, BitVec.ofNat 128 bl⟩ := eval_var64 e 3 bl h3 rfl
  have hsA1 := eval_add64 e sA0 sAL a0 al hA0 h1 hsA0 hsAL
  have hsB1 := eval_add64 e sB0 sBL b0 bl hB0 h3 hsB0 hsBL
  have c1 := eval_lt64 e sA0 sB1 a0 (Nat.mod (b0 + bl) (Nat.pow 2 64)) hA0 (hMod _) hsA0 hsB1
  have c2 := eval_lt64 e sB0 sA1 b0 (Nat.mod (a0 + al) (Nat.pow 2 64)) hB0 (hMod _) hsB0 hsA1
  have c3 := eval_lt64 e sA0 sA1 a0 (Nat.mod (a0 + al) (Nat.pow 2 64)) hA0 (hMod _) hsA0 hsA1
  have c4 := eval_lt64 e sB0 sB1 b0 (Nat.mod (b0 + bl) (Nat.pow 2 64)) hB0 (hMod _) hsB0 hsB1
  let r : Bool :=
    decide (a0 < Nat.mod (a0 + al) (Nat.pow 2 64)) &&
      decide (a0 < Nat.mod (b0 + bl) (Nat.pow 2 64)) &&
      decide (b0 < Nat.mod (b0 + bl) (Nat.pow 2 64)) &&
      decide (b0 < Nat.mod (a0 + al) (Nat.pow 2 64))
  have hMap :
      ([.scalar (.var 0 .i32 false), .scalar (.var 1 .i64 false),
        .scalar (.var 2 .i32 false), .scalar (.var 3 .i64 false)] : List SymVal).map
        (SymVal.eval e) = (Spec.overlapQuery a0 al b0 bl).args := by
    dsimp only [List.map, SymVal.eval, Spec.overlapQuery, Spec.u32Val, Spec.u64Val]
    rw [eval_var32 e 0 a0 h0 rfl, eval_var64 e 1 al h1 rfl,
      eval_var32 e 2 b0 h2 rfl, eval_var64 e 3 bl h3 rfl]
  have hValid : ValidEntryArgs Captured.body_0
      (([.scalar (.var 0 .i32 false), .scalar (.var 1 .i64 false),
         .scalar (.var 2 .i32 false), .scalar (.var 3 .i64 false)] : List SymVal).map
        (SymVal.eval e)) := by
    rw [hMap]
    change (checkVal (Spec.u32Val a0) (.int .i32 false) &&
      (checkVal (Spec.u64Val al) (.int .i64 false) &&
      (checkVal (Spec.u32Val b0) (.int .i32 false) &&
      (checkVal (Spec.u64Val bl) (.int .i64 false) && true)))) = true
    dsimp only [Spec.u32Val, Spec.u64Val]
    rw [checkVal_scalar_of_toNat_lt (w := .i32) (s := false) (by
          rw [toNat_ofNat_128 (lt128_of_lt32 h0)]; exact h0),
        checkVal_scalar_of_toNat_lt (w := .i64) (s := false) (by
          rw [toNat_ofNat_128 (lt128_of_lt64 h1)]; exact h1),
        checkVal_scalar_of_toNat_lt (w := .i32) (s := false) (by
          rw [toNat_ofNat_128 (lt128_of_lt32 h2)]; exact h2),
        checkVal_scalar_of_toNat_lt (w := .i64) (s := false) (by
          rw [toNat_ofNat_128 (lt128_of_lt64 h3)]; exact h3)]
    rfl
  have hHolds : SymTreeHolds (entryProgForBody Captured.program 0) e
      (fun v => v = Val.bool r)
      (.splitBool (.cmp .lt sA0 sA1)
        (.splitBool (.cmp .lt sA0 sB1)
          (.ret (.conc (.bool false)) [])
          (.ret (.conc (.bool false)) []))
        (.splitBool (.cmp .lt sA0 sB1)
          (.splitBool (.cmp .lt sB0 sB1)
            (.ret (.conc (.bool false)) [])
            (.ret (.conc (.bool false)) []))
          (.splitBool (.cmp .lt sB0 sB1)
            (.ret (.conc (.bool false)) [])
            (.ret (.bool (.cmp .lt sB0 sA1)) [])))) := by
    refine ⟨fun hF => ?_, fun hT => ?_⟩
    · have h3F : decide (a0 < Nat.mod (a0 + al) (Nat.pow 2 64)) = false := by
        rw [← c3]; exact hF
      refine ⟨fun _ => ⟨rfl, ?_⟩, fun _ => ⟨rfl, ?_⟩⟩
      · dsimp only [SymVal.eval, r]
        rw [h3F]
        rfl
      · dsimp only [SymVal.eval, r]
        rw [h3F]
        rfl
    · have h3T : decide (a0 < Nat.mod (a0 + al) (Nat.pow 2 64)) = true := by
        rw [← c3]; exact hT
      refine ⟨fun h1F => ?_, fun h1T => ?_⟩
      · have h1F' : decide (a0 < Nat.mod (b0 + bl) (Nat.pow 2 64)) = false := by
          rw [← c1]; exact h1F
        refine ⟨fun _ => ⟨rfl, ?_⟩, fun _ => ⟨rfl, ?_⟩⟩
        · dsimp only [SymVal.eval, r]
          rw [h3T, h1F']
          rfl
        · dsimp only [SymVal.eval, r]
          rw [h3T, h1F']
          rfl
      · have h1T' : decide (a0 < Nat.mod (b0 + bl) (Nat.pow 2 64)) = true := by
          rw [← c1]; exact h1T
        refine ⟨fun h4F => ⟨rfl, ?_⟩, fun h4T => ⟨rfl, ?_⟩⟩
        · have h4F' : decide (b0 < Nat.mod (b0 + bl) (Nat.pow 2 64)) = false := by
            rw [← c4]; exact h4F
          dsimp only [SymVal.eval, r]
          rw [h3T, h1T', h4F']
          rfl
        · have h4T' : decide (b0 < Nat.mod (b0 + bl) (Nat.pow 2 64)) = true := by
            rw [← c4]; exact h4T
          dsimp only [SymVal.eval, r]
          rw [c2, h3T, h1T', h4T']
          rfl
  have hRes := symProgExecTree_entry_eq_behavior (p := Captured.program) (defId := 0)
    (cuts := []) (fuel := 100) rfl rfl e hValid overlap_tree hHolds
  rw [hMap] at hRes
  let ⟨hWf, hBeh, hNDiv, hSat⟩ := hRes
  refine ⟨r, hSat _ rfl, hBeh, hNDiv, ?_⟩
  intro hA hB
  have hAm : Nat.mod (a0 + al) (Nat.pow 2 64) = a0 + al := Nat.mod_eq_of_lt hA
  have hBm : Nat.mod (b0 + bl) (Nat.pow 2 64) = b0 + bl := Nat.mod_eq_of_lt hB
  have hrEq : r =
      (decide (a0 < a0 + al) && decide (a0 < b0 + bl) &&
        decide (b0 < b0 + bl) && decide (b0 < a0 + al)) := by
    show (decide (a0 < Nat.mod (a0 + al) (Nat.pow 2 64)) &&
      decide (a0 < Nat.mod (b0 + bl) (Nat.pow 2 64)) &&
      decide (b0 < Nat.mod (b0 + bl) (Nat.pow 2 64)) &&
      decide (b0 < Nat.mod (a0 + al) (Nat.pow 2 64))) = _
    rw [hAm, hBm]
  rw [hrEq]
  dsimp only [Spec.RangesShareValue]
  constructor
  · intro hr
    simp only [Bool.and_eq_true, decide_eq_true_eq] at hr
    cases Nat.le_total a0 b0 with
    | inl hle => exact ⟨b0, by omega, by omega, by omega, by omega⟩
    | inr hge => exact ⟨a0, by omega, by omega, by omega, by omega⟩
  · intro hex
    let ⟨v, hv1, hv2, hv3, hv4⟩ := hex
    simp only [Bool.and_eq_true, decide_eq_true_eq]
    omega

private theorem body0_verified :
    BodyVerified Captured.program 0 Captured.body_0
      (Spec.specs.safety Captured.body_0.identity) :=
  Anneal.AiPcc.AutoProve.bodyVerified_of_autoVerifyAcyclic rfl rfl rfl

public theorem verify : Expected.claim := by
  refine ⟨rfl, rfl, rfl, rfl, rfl, rfl, ?_, overlap_holds⟩
  intro defId body found
  cases defId with
  | zero =>
    have same : Captured.body_0 = body := Option.some.inj found
    subst same
    exact body0_verified
  | succ _ => cases found

end Proof
