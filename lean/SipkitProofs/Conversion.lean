module

public import Mathlib.Data.List.Sort
public import Mathlib.Data.List.GetD
public import Mathlib.Analysis.SpecialFunctions.Trigonometric.Inverse
public import SipkitProofs.Rank

/-!
# Stored-array → virtual conversion (#23)

`convert.rs` turns a stored-array Slurp into a virtual one: each
stored SIP's marginal is fitted from its empirical quantiles
(`fit_from_quantiles`, #11) and the Gaussian copula is calibrated
from the stored Spearman matrix (#16). This module formalizes the
two pieces of that pipeline that are algebra, not I/O.

## Proven in this module

- The calibration inverts the stated Gaussian Spearman identity:
  `calibrateRho (gaussianImpliedSpearman ρ) = ρ` for `|ρ| ≤ 1`
  (`calibrate_gaussianImpliedSpearman`). The identity itself is
  stated, not proven — see below — so the theorem is conditional:
  *if* the Spearman value is the one the Gaussian identity implies,
  the calibration recovers the correlation.
- The nearest-rank empirical quantile (`empiricalQuantile`, the Lean
  form of `Sip::percentile`): it is one of the trials
  (`empiricalQuantile_mem`), and it is monotone nondecreasing in the
  probability (`empiricalQuantile_mono`). The quantiles are computed
  over `ℚ` so the definition is executable and feeds the fixture
  (`ConversionFixture.lean`).

## Stated specification (tested, not proven here)

- The Gaussian-copula identity `Spearman = (6/π)·asin(ρ/2)` itself:
  a genuine theorem, deferred as a scoping choice (it needs
  bivariate-normal orthant probabilities, which Mathlib does not
  have in ready form). See `Rank.lean`. The calibration theorem
  above assumes it.
- The conversion's lossiness: the Gaussian copula reproduces the
  rank correlation, not the joint distribution, and the Metalog
  marginals are least-squares fits, not the stored trials. That is
  a statement about what the Rust operation does (`convert.rs`
  docs, `LOSSY_NOTE` in the comparison output), not a Lean theorem.

## Test-pinned

- The version bump rule (`bump_version`: a trailing integer is
  incremented, otherwise `"-v2"` is appended), the pipeline's error
  cases (no stored SIPs, unequal stored lengths, constant stored
  SIPs, colliding seed sets), the round-trip of a converted bundle,
  and the before/after comparison values (`convert.rs` tests).
- The fixture cross-check: Lean's `empiricalQuantile` generates
  `fixtures/conversion-empirical-quantiles.json`, and the Rust test
  `lean_fixture_empirical_quantiles` checks `Sip::percentile`
  against it exactly.
-/

@[expose] public section

namespace SipkitProofs

/-- The Spearman→Gaussian-rho calibration: `ρ = 2·sin(π·s/6)`, the
inverse of the Gaussian-copula identity `Spearman = (6/π)·asin(ρ/2)`. -/
noncomputable def calibrateRho (s : ℝ) : ℝ := 2 * Real.sin (Real.pi * s / 6)

/-- The calibration inverts the stated Gaussian Spearman identity:
if `s` is the Spearman value a Gaussian copula with correlation `ρ`
implies, calibrating `s` recovers `ρ`. The identity is assumed (see
the module header); the proof is the `sin`/`arcsin` inverse plus
the `π` arithmetic. -/
theorem calibrate_gaussianImpliedSpearman (ρ : ℝ) (hρ : |ρ| ≤ 1) :
    calibrateRho (gaussianImpliedSpearman ρ) = ρ := by
  have hρ2 : -1 ≤ ρ / 2 ∧ ρ / 2 ≤ 1 := by
    have h := abs_le.mp hρ
    constructor <;> linarith
  have h2 : Real.pi * (6 / Real.pi * Real.arcsin (ρ / 2)) / 6
      = Real.arcsin (ρ / 2) := by
    field_simp
  unfold calibrateRho gaussianImpliedSpearman
  rw [h2, Real.sin_arcsin hρ2.1 hρ2.2]
  ring

/-- Nearest-rank empirical quantile of a trial list, the Lean form of
`Sip::percentile`: sort the trials and take the element at rank
`⌈y·n⌉` (1-based). `y` is expected in `(0, 1)` and the list
non-empty; outside that the value is junk (`0`), matching the Rust
side's typed errors by staying out of the theorems' hypotheses. -/
def empiricalQuantile (xs : List ℚ) (y : ℚ) : ℚ :=
  let sorted := xs.mergeSort (· ≤ ·)
  let n := sorted.length
  sorted.getD (Nat.ceil (y * n) - 1) 0

/-- The rank `⌈y·n⌉` lies in `[1, n]` for `y ∈ (0, 1)` and `n > 0`:
the index the empirical quantile reads is in range. -/
theorem ceil_rank_mem_range {n : ℕ} (hn : 0 < n) {y : ℚ}
    (hy0 : 0 < y) (hy1 : y < 1) :
    1 ≤ Nat.ceil (y * n) ∧ Nat.ceil (y * n) ≤ n := by
  have hnq : (0 : ℚ) < n := by exact_mod_cast hn
  constructor
  · exact Nat.ceil_pos.mpr (mul_pos hy0 hnq)
  · apply Nat.ceil_le.mpr
    exact le_of_lt (by
      have hlt := mul_lt_mul_of_pos_right hy1 hnq
      rwa [one_mul] at hlt)

/-- The empirical quantile is one of the trials. -/
theorem empiricalQuantile_mem {xs : List ℚ} {y : ℚ}
    (hy0 : 0 < y) (hy1 : y < 1) (hne : xs ≠ []) :
    empiricalQuantile xs y ∈ xs := by
  unfold empiricalQuantile
  set sorted := xs.mergeSort (· ≤ ·) with hsorted
  have hlen : sorted.length = xs.length := List.length_mergeSort xs
  have hn : 0 < sorted.length := by
    rw [hlen]; exact Nat.pos_of_ne_zero (by simpa using hne)
  have hrank := ceil_rank_mem_range hn hy0 hy1
  have hidx : Nat.ceil (y * sorted.length) - 1 < sorted.length := by omega
  rw [List.getD_eq_getElem _ _ hidx]
  exact (List.mergeSort_perm xs _).mem_iff.mp (List.getElem_mem hidx)

/-- The empirical quantile is monotone nondecreasing in the
probability: a larger `y` cannot read an earlier trial. -/
theorem empiricalQuantile_mono {xs : List ℚ} {y₁ y₂ : ℚ}
    (hy0 : 0 < y₁) (hy2 : y₂ < 1) (hne : xs ≠ []) (h : y₁ ≤ y₂) :
    empiricalQuantile xs y₁ ≤ empiricalQuantile xs y₂ := by
  unfold empiricalQuantile
  set sorted := xs.mergeSort (· ≤ ·) with hsorted
  have hlen : sorted.length = xs.length := List.length_mergeSort xs
  have hn : 0 < sorted.length := by
    rw [hlen]; exact Nat.pos_of_ne_zero (by simpa using hne)
  have hrank₁ := ceil_rank_mem_range hn hy0 (lt_of_le_of_lt h hy2)
  have hrank₂ := ceil_rank_mem_range hn (lt_of_lt_of_le hy0 h) hy2
  have hidx₁ : Nat.ceil (y₁ * sorted.length) - 1 < sorted.length := by omega
  have hidx₂ : Nat.ceil (y₂ * sorted.length) - 1 < sorted.length := by omega
  have hceil : Nat.ceil (y₁ * sorted.length) ≤ Nat.ceil (y₂ * sorted.length) :=
    Nat.ceil_mono (mul_le_mul_of_nonneg_right h (by positivity))
  rw [List.getD_eq_getElem _ _ hidx₁, List.getD_eq_getElem _ _ hidx₂]
  have hget : Monotone sorted.get :=
    List.sortedLE_iff_monotone_get.mp List.sortedLE_mergeSort
  exact hget (show (⟨Nat.ceil (y₁ * sorted.length) - 1, hidx₁⟩ : Fin sorted.length)
      ≤ ⟨Nat.ceil (y₂ * sorted.length) - 1, hidx₂⟩ from
    Nat.sub_le_sub_right hceil 1)

end SipkitProofs
