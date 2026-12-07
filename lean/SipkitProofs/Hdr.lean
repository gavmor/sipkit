module

public import Mathlib.Basic.Real.Basic
public import Mathlib.Data.Rat.Cast.Order
public import Mathlib.Algebra.Order.Archimedean.Real.Basic
public import Mathlib.Tactic.Linarith

/-!
# HDR 2.0 counter-based PRNG — executable Lean reference

The Hubbard Decision Research HDR 2.0 construction (`hdr.rs`,
ProbabilityManagement.org seed standard): from integer seeds
`(entity, var_id, seed3, seed4)` and a trial `counter`, two linear
combinations feed a modular reduction that yields 32 bits, and the
uniform is `(bits + 1/2) / 2^32`.

## Proven in this module

- The offsets are the stated linear combinations of the seeds.
- The output bits are `< 2^32`, so the uniform is in the open unit
  interval `(0, 1)` (as an exact rational).
- On the validated domain (counter and all seeds `≤ 99_999_999`)
  every intermediate product stays below `2^53` — the fact the Rust
  comment relies on for bit-exact agreement with the reference
  spreadsheet (`u64` arithmetic never overflows).

## The LDD link

`HdrFixture` (the `hdr-fixture` executable) evaluates this reference
and writes `fixtures/hdr-2.0-lean.json` — the same seeds and counters
as the spreadsheet golden `fixtures/hdr-2.0-seed-standard.json` — and
the Rust test `lean_fixture_matches` checks `hdr_uniform` against it
to `1e-15`. The Lean values are exact rationals; the Rust `f64`
values are exactly representable (`bits + 0.5` and `/ 2^32` are exact
in `f64`), so the comparison is exact up to the parse.

## Stated specification (not proven here)

- Uniformity of the outputs is statistical, not a theorem. No claim
  is made that distinct counters give distinct uniforms, or that the
  sequence passes any randomness test — that is the spreadsheet's
  claim, checked by the fixture, not by a proof.
-/


@[expose] public section

namespace SipkitProofs

/-- Largest admissible counter or seed value (8 decimal digits). -/
def hdrMaxSeed : ℕ := 99999999

/-- The HDR 2.0 constant `K`. -/
def hdrK : ℕ := 999999999999989

/-- First offset: `v·1800451 + e·2000371 + s3·1796777 + s4·2299603`. -/
def hdrOffset1 (varId entity seed3 seed4 : ℕ) : ℕ :=
  varId * 1800451 + entity * 2000371 + seed3 * 1796777 + seed4 * 2299603

/-- Second offset: `v·2399993 + e·2100869 + s3·1918303 + s4·1624729`. -/
def hdrOffset2 (varId entity seed3 seed4 : ℕ) : ℕ :=
  varId * 2399993 + entity * 2100869 + seed3 * 1918303 + seed4 * 1624729

/-- `x1 = (counter·2499997 + o1) % 7450589`. -/
def hdrX1 (counter o1 : ℕ) : ℕ := (counter * 2499997 + o1) % 7450589

/-- `t1 = ((K % (x1·4658 + 7450581))·383) % 99991`. -/
def hdrT1 (x1 : ℕ) : ℕ := ((hdrK % (x1 * 4658 + 7450581)) * 383) % 99991

/-- `x2 = (counter·2246527 + o2) % 7450987`. -/
def hdrX2 (counter o2 : ℕ) : ℕ := (counter * 2246527 + o2) % 7450987

/-- `t2 = ((K % (x2·7580 + 7560584))·17669) % 7440893`. -/
def hdrT2 (x2 : ℕ) : ℕ := ((hdrK % (x2 * 7580 + 7560584)) * 17669) % 7440893

/-- `bits = ((t1·7440893 + t2)·1343) % 2^32`. -/
def hdrBits (t1 t2 : ℕ) : ℕ := ((t1 * 7440893 + t2) * 1343) % 4294967296

/-- The 32 output bits for one trial counter and one seed set. -/
def hdrUniformNat (counter varId entity seed3 seed4 : ℕ) : ℕ :=
  hdrBits
    (hdrT1 (hdrX1 counter (hdrOffset1 varId entity seed3 seed4)))
    (hdrT2 (hdrX2 counter (hdrOffset2 varId entity seed3 seed4)))

/-- The HDR 2.0 uniform for one trial, as an exact rational:
`(bits + 1/2) / 2^32`. -/
def hdrUniformRat (counter varId entity seed3 seed4 : ℕ) : ℚ :=
  (hdrUniformNat counter varId entity seed3 seed4 + 1 / 2) / 4294967296

theorem hdrX1_lt (counter o1 : ℕ) : hdrX1 counter o1 < 7450589 :=
  Nat.mod_lt _ (by norm_num)

theorem hdrX2_lt (counter o2 : ℕ) : hdrX2 counter o2 < 7450987 :=
  Nat.mod_lt _ (by norm_num)

theorem hdrT1_lt (x1 : ℕ) : hdrT1 x1 < 99991 :=
  Nat.mod_lt _ (by norm_num)

theorem hdrT2_lt (x2 : ℕ) : hdrT2 x2 < 7440893 :=
  Nat.mod_lt _ (by norm_num)

theorem hdrBits_lt (t1 t2 : ℕ) : hdrBits t1 t2 < 4294967296 :=
  Nat.mod_lt _ (by norm_num)

/-- The uniform is in the open unit interval. -/
theorem hdrUniformRat_mem_Ioo (counter varId entity seed3 seed4 : ℕ) :
    hdrUniformRat counter varId entity seed3 seed4 ∈ Set.Ioo (0 : ℚ) 1 := by
  have hb : hdrUniformNat counter varId entity seed3 seed4 < 4294967296 := hdrBits_lt _ _
  unfold hdrUniformRat
  constructor
  · apply div_pos _ (by norm_num)
    have h0 : (0 : ℚ) ≤ (hdrUniformNat counter varId entity seed3 seed4 : ℚ) :=
      Nat.cast_nonneg _
    linarith
  · rw [div_lt_one (by norm_num : (0 : ℚ) < 4294967296)]
    -- `linarith` cannot use that the cast is an integer, so bound it by
    -- the predecessor first: `bits ≤ 2^32 - 1` gives `bits + 1/2 < 2^32`.
    have h2 : (hdrUniformNat counter varId entity seed3 seed4 : ℚ) ≤ 4294967295 := by
      exact_mod_cast Nat.lt_succ_iff.mp hb
    linarith

/-- On the validated domain every intermediate product stays below `2^53`,
so the `u64` arithmetic in `hdr.rs` cannot overflow. -/
theorem hdr_intermediates_lt_two_pow_53 {counter varId entity seed3 seed4 : ℕ}
    (hc : counter ≤ hdrMaxSeed) (hv : varId ≤ hdrMaxSeed)
    (he : entity ≤ hdrMaxSeed) (h3 : seed3 ≤ hdrMaxSeed) (h4 : seed4 ≤ hdrMaxSeed) :
    counter * 2499997 < 2 ^ 53 ∧
      counter * 2246527 < 2 ^ 53 ∧
      hdrOffset1 varId entity seed3 seed4 < 2 ^ 53 ∧
      hdrOffset2 varId entity seed3 seed4 < 2 ^ 53 ∧
      hdrX1 counter (hdrOffset1 varId entity seed3 seed4) * 4658 + 7450581 < 2 ^ 53 ∧
      (hdrK % (hdrX1 counter (hdrOffset1 varId entity seed3 seed4) * 4658 + 7450581)) * 383
        < 2 ^ 53 ∧
      hdrX2 counter (hdrOffset2 varId entity seed3 seed4) * 7580 + 7560584 < 2 ^ 53 ∧
      (hdrK % (hdrX2 counter (hdrOffset2 varId entity seed3 seed4) * 7580 + 7560584)) * 17669
        < 2 ^ 53 ∧
      (hdrT1 (hdrX1 counter (hdrOffset1 varId entity seed3 seed4)) * 7440893 +
        hdrT2 (hdrX2 counter (hdrOffset2 varId entity seed3 seed4))) * 1343 < 2 ^ 53 := by
  have hc' : counter ≤ 99999999 := hc
  have hv' : varId ≤ 99999999 := hv
  have he' : entity ≤ 99999999 := he
  have h3' : seed3 ≤ 99999999 := h3
  have h4' : seed4 ≤ 99999999 := h4
  have hx1 := hdrX1_lt counter (hdrOffset1 varId entity seed3 seed4)
  have hx2 := hdrX2_lt counter (hdrOffset2 varId entity seed3 seed4)
  have ht1 := hdrT1_lt (hdrX1 counter (hdrOffset1 varId entity seed3 seed4))
  have ht2 := hdrT2_lt (hdrX2 counter (hdrOffset2 varId entity seed3 seed4))
  have hmod1 : hdrK % (hdrX1 counter (hdrOffset1 varId entity seed3 seed4) * 4658 + 7450581)
      < hdrX1 counter (hdrOffset1 varId entity seed3 seed4) * 4658 + 7450581 :=
    Nat.mod_lt _ (by omega)
  have hmod2 : hdrK % (hdrX2 counter (hdrOffset2 varId entity seed3 seed4) * 7580 + 7560584)
      < hdrX2 counter (hdrOffset2 varId entity seed3 seed4) * 7580 + 7560584 :=
    Nat.mod_lt _ (by omega)
  have ho1 : hdrOffset1 varId entity seed3 seed4 < 2 ^ 53 := by
    simp only [hdrOffset1]
    omega
  have ho2 : hdrOffset2 varId entity seed3 seed4 < 2 ^ 53 := by
    simp only [hdrOffset2]
    omega
  exact ⟨by omega, by omega, ho1, ho2, by omega, by omega, by omega, by omega, by omega⟩

/-- Decimal digits of `num / den` after the point, stopping at remainder
`0` (at most 40 digits; the denominator here is a power of two, so the
expansion terminates well within that). -/
def decimalDigits (num den : ℕ) : List ℕ :=
  let rec go (r fuel : ℕ) : List ℕ :=
    match fuel with
    | 0 => []
    | fuel' + 1 =>
      if r = 0 then []
      else
        let r' := r * 10
        (r' / den) :: go (r' % den) fuel'
  go num 40

/-- The exact decimal expansion of the HDR uniform for one trial,
e.g. `"0.7263179625151679"`. The denominator is a power of two, so the
expansion terminates; trailing zeros are trimmed. -/
def hdrUniformDecimal (counter varId entity seed3 seed4 : ℕ) : String :=
  let bits := hdrUniformNat counter varId entity seed3 seed4
  let num := 2 * bits + 1
  let den := 4294967296 * 2
  let digits := decimalDigits num den
  let chars := digits.map (fun d => Char.ofNat (d + 48))
  let trimmed := chars.reverse.dropWhile (· = '0') |>.reverse
  "0." ++ String.ofList (if trimmed.isEmpty then ['0'] else trimmed)

end SipkitProofs
