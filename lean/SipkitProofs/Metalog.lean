module

public import Mathlib.Analysis.SpecialFunctions.Log.Deriv
public import Mathlib.Analysis.Calculus.Deriv.MeanValue

/-!
# Metalog basis and monotonicity

Keelin (2016) metalog basis on `(0, 1)`: `g₁ = 1`, `g₂ = logit`, `g₃ = (y - 1/2) · logit`.
A metalog quantile function is feasible iff it is strictly increasing on `(0, 1)`.

## Proven in this module

- The logit derivative and strict monotonicity; the 2-term metalog is
  strictly increasing iff `a₂ > 0`.
- The 3-term derivative formula, and strict monotonicity from pointwise
  positivity of the derivative.
- An explicit non-monotone 3-term metalog (`a = (0, 1, -10)`): the
  derivative is negative on `(0.9, 1)`, so the quantile decreases there.
  There is no simple coefficient condition for 3-term monotonicity — the
  fit does not guarantee monotone quantiles (the 4- and 5-term Sudan fits dip,
  `fit.rs` tests pin this), and this counterexample is the reason.
- The bound transforms of `Metalog::quantile` (`Lower`, `Upper`,
  `Bounded`) are strictly monotone in the basis sum, with the stated
  ranges, so a bounded quantile is strictly increasing iff the unbounded
  basis sum is.

## Test-pinned

- The 4- and 5-term Sudan dips and the `Lower(0)` non-negativity checks
  (`fit.rs` / `metalog.rs` tests).
-/

@[expose] public section

namespace SipkitProofs

/-- `logit y = ln (y / (1 - y))`; only meaningful on `(0, 1)`. -/
noncomputable def logit (y : ℝ) : ℝ := Real.log (y / (1 - y))

/-- Metalog basis functions `g₁`, `g₂`, `g₃`. -/
noncomputable def g₁ (_ : ℝ) : ℝ := 1
noncomputable def g₂ (y : ℝ) : ℝ := logit y
noncomputable def g₃ (y : ℝ) : ℝ := (y - 1/2) * logit y

/-- Unbounded 3-term metalog quantile function. -/
noncomputable def metalog3 (a₁ a₂ a₃ : ℝ) (y : ℝ) : ℝ :=
  a₁ * g₁ y + a₂ * g₂ y + a₃ * g₃ y

/-- `d/dy ln (y / (1 - y)) = 1 / (y (1 - y))` on `(0, 1)`. -/
theorem hasDerivAt_logit {y : ℝ} (hy0 : 0 < y) (hy1 : y < 1) :
    HasDerivAt logit (1 / (y * (1 - y))) y := by
  have h0 : y ≠ 0 := hy0.ne'
  have h1 : 1 - y ≠ 0 := sub_ne_zero.mpr hy1.ne'
  have hq : HasDerivAt (fun x => x / (1 - x)) ((1 * (1 - y) - y * -1) / (1 - y) ^ 2) y :=
    (hasDerivAt_id' y).fun_div ((hasDerivAt_id' y).const_sub 1) h1
  show HasDerivAt (fun x => Real.log (x / (1 - x))) _ y
  convert hq.log (div_ne_zero h0 h1) using 1
  field_simp
  ring

theorem logit_strictMonoOn : StrictMonoOn logit (Set.Ioo 0 1) := by
  have hd : ∀ y ∈ Set.Ioo (0 : ℝ) 1, HasDerivAt logit (1 / (y * (1 - y))) y :=
    fun y hy => hasDerivAt_logit hy.1 hy.2
  refine strictMonoOn_of_deriv_pos (convex_Ioo 0 1)
    (fun y hy => (hd y hy).continuousAt.continuousWithinAt) fun y hy => ?_
  rw [interior_Ioo] at hy
  rw [(hd y hy).deriv]
  exact one_div_pos.mpr (mul_pos hy.1 (sub_pos.mpr hy.2))

/-- A 2-term metalog is strictly increasing on `(0, 1)` iff its spread coefficient `a₂` is
positive. -/
theorem metalog2_strictMonoOn_iff (a₁ a₂ : ℝ) :
    StrictMonoOn (fun y => a₁ * g₁ y + a₂ * g₂ y) (Set.Ioo 0 1) ↔ 0 < a₂ := by
  constructor
  · intro h
    have hq : (1 / 4 : ℝ) ∈ Set.Ioo (0 : ℝ) 1 := by constructor <;> norm_num
    have hh : (1 / 2 : ℝ) ∈ Set.Ioo (0 : ℝ) 1 := by constructor <;> norm_num
    have hlt : (1 / 4 : ℝ) < 1 / 2 := by norm_num
    have hl := logit_strictMonoOn hq hh hlt
    have h0 : logit (1 / 2) = 0 := by norm_num [logit]
    have hf := h hq hh hlt
    simp only [g₁, g₂, h0] at hf hl
    nlinarith
  · intro ha y hy z hz hyz
    have hl := logit_strictMonoOn hy hz hyz
    simp only [g₁, g₂]
    nlinarith

theorem metalog2_strictly_monotonic (a₁ a₂ : ℝ) (ha₂ : 0 < a₂) :
    StrictMonoOn (fun y => a₁ * g₁ y + a₂ * g₂ y) (Set.Ioo 0 1) :=
  (metalog2_strictMonoOn_iff a₁ a₂).mpr ha₂

/-- `d/dy [(y - 1/2) · logit y] = logit y + (y - 1/2) / (y (1 - y))` on `(0, 1)`. -/
theorem hasDerivAt_g₃ {y : ℝ} (hy0 : 0 < y) (hy1 : y < 1) :
    HasDerivAt g₃ (logit y + (y - 1 / 2) * (1 / (y * (1 - y)))) y := by
  have h1 : HasDerivAt (fun x => x - 1 / 2) 1 y := (hasDerivAt_id' y).sub_const (1 / 2)
  have h2 := hasDerivAt_logit hy0 hy1
  have h := h1.mul h2
  convert h using 1
  · rfl
  · simp

/-- The 3-term metalog derivative: `M'(y) = (a₂ + a₃(y - 1/2)) / (y(1 - y)) + a₃ · logit y`. -/
theorem hasDerivAt_metalog3 {y : ℝ} (a₁ a₂ a₃ : ℝ) (hy0 : 0 < y) (hy1 : y < 1) :
    HasDerivAt (metalog3 a₁ a₂ a₃)
      ((a₂ + a₃ * (y - 1 / 2)) / (y * (1 - y)) + a₃ * logit y) y := by
  have hy0' : y ≠ 0 := hy0.ne'
  have hy1' : 1 - y ≠ 0 := sub_ne_zero.mpr hy1.ne'
  have hprod : y * (1 - y) ≠ 0 := mul_ne_zero hy0' hy1'
  have h1 : HasDerivAt (fun x => a₁ * g₁ x) 0 y := by
    have hc : HasDerivAt (fun _ : ℝ => a₁) 0 y := hasDerivAt_const y a₁
    simpa [g₁] using hc
  have h2 : HasDerivAt (fun x => a₂ * g₂ x) (a₂ * (1 / (y * (1 - y)))) y := by
    simpa [g₂] using (hasDerivAt_logit hy0 hy1).const_mul a₂
  have h3 : HasDerivAt (fun x => a₃ * g₃ x)
      (a₃ * (logit y + (y - 1 / 2) * (1 / (y * (1 - y))))) y := by
    simpa [g₃] using (hasDerivAt_g₃ hy0 hy1).const_mul a₃
  have h := (h1.add h2).add h3
  convert h using 1
  · rfl
  · field_simp
    ring

/-- The 3-term metalog derivative, as a function. -/
noncomputable def metalog3deriv (a₂ a₃ : ℝ) (y : ℝ) : ℝ :=
  (a₂ + a₃ * (y - 1 / 2)) / (y * (1 - y)) + a₃ * logit y

/-- A 3-term metalog with everywhere-positive derivative is strictly
increasing on `(0, 1)`. -/
theorem metalog3_strictMonoOn_of_deriv_pos (a₁ a₂ a₃ : ℝ)
    (h : ∀ y ∈ Set.Ioo (0 : ℝ) 1, 0 < metalog3deriv a₂ a₃ y) :
    StrictMonoOn (metalog3 a₁ a₂ a₃) (Set.Ioo 0 1) := by
  apply strictMonoOn_of_deriv_pos (convex_Ioo 0 1)
  · intro y hy
    exact (hasDerivAt_metalog3 a₁ a₂ a₃ hy.1 hy.2).continuousAt.continuousWithinAt
  · intro y hy
    rw [interior_Ioo] at hy
    rw [(hasDerivAt_metalog3 a₁ a₂ a₃ hy.1 hy.2).deriv]
    exact h y ⟨hy.1, hy.2⟩

/-- The 3-term metalog with `a = (0, 1, -10)` is not strictly increasing:
its derivative is negative throughout `(0.9, 1)` — both terms are
negative there — so it decreases on `[0.9, 0.99]` by the mean value theorem.
This is the honest form of the open question: the fit does not guarantee
monotone quantiles for 3+ terms. -/
theorem metalog3_not_strictMonoOn :
    ¬ StrictMonoOn (metalog3 0 1 (-10)) (Set.Ioo (0 : ℝ) 1) := by
  intro hmono
  have hderiv : ∀ y ∈ Set.Ioo (0.9 : ℝ) 0.99, deriv (metalog3 0 1 (-10)) y < 0 := by
    intro y hy
    rw [(hasDerivAt_metalog3 0 1 (-10) (by linarith [hy.1]) (by linarith [hy.2])).deriv]
    have hlog : 0 < logit y := by
      rw [logit]
      apply Real.log_pos
      rw [one_lt_div (by linarith [hy.2] : (0 : ℝ) < 1 - y)]
      linarith [hy.1]
    have hterm1 : (1 + (-10) * (y - 1 / 2)) / (y * (1 - y)) < 0 := by
      apply div_neg_of_neg_of_pos
      · linarith [hy.1]
      · exact mul_pos (by linarith [hy.1]) (by linarith [hy.2])
    have hterm2 : (-10) * logit y < 0 :=
      mul_neg_of_neg_of_pos (by norm_num) hlog
    linarith [hterm1, hterm2]
  have hcont : ContinuousOn (metalog3 0 1 (-10)) (Set.Icc (0.9 : ℝ) 0.99) := by
    intro y hy
    exact (hasDerivAt_metalog3 0 1 (-10) (by linarith [hy.1]) (by linarith [hy.2])
      ).continuousAt.continuousWithinAt
  have hdiff : DifferentiableOn ℝ (metalog3 0 1 (-10)) (Set.Ioo (0.9 : ℝ) 0.99) := by
    intro y hy
    exact (hasDerivAt_metalog3 0 1 (-10) (by linarith [hy.1]) (by linarith [hy.2])
      ).differentiableAt.differentiableWithinAt
  obtain ⟨ξ, hξ, hξeq⟩ := exists_deriv_eq_slope (metalog3 0 1 (-10))
    (by norm_num : (0.9 : ℝ) < 0.99) hcont hdiff
  have hneg := hderiv ξ hξ
  rw [hξeq] at hneg
  have hlt : metalog3 0 1 (-10) 0.99 < metalog3 0 1 (-10) 0.9 := by
    have h09 : (0 : ℝ) < 0.99 - 0.9 := by norm_num
    rw [div_neg_iff] at hneg
    rcases hneg with ⟨-, h2⟩ | ⟨h1, -⟩
    · linarith
    · linarith
  have hmem09 : (0.9 : ℝ) ∈ Set.Ioo (0 : ℝ) 1 := ⟨by norm_num, by norm_num⟩
  have hmem099 : (0.99 : ℝ) ∈ Set.Ioo (0 : ℝ) 1 := ⟨by norm_num, by norm_num⟩
  exact absurd (hmono hmem09 hmem099 (by norm_num)) (not_lt_of_gt hlt)

/-- Composing with a globally strictly monotone transform preserves (and
reflects) strict monotonicity on a set. -/
theorem strictMonoOn_comp_iff {T M : ℝ → ℝ} {s : Set ℝ} (hT : StrictMono T) :
    StrictMonoOn (T ∘ M) s ↔ StrictMonoOn M s := by
  constructor
  · intro h y hy z hz hyz
    by_contra hcon
    push Not at hcon
    have hle : T (M z) ≤ T (M y) := hT.monotone hcon
    exact absurd (lt_of_lt_of_le (h hy hz hyz) hle) (lt_irrefl _)
  · intro h y hy z hz hyz
    exact hT (h hy hz hyz)

/-- `Lower(b)` transform of `Metalog::quantile`: `M ↦ b + exp M`. -/
noncomputable def lowerTransform (b : ℝ) (m : ℝ) : ℝ := b + Real.exp m

theorem strictMono_lowerTransform (b : ℝ) : StrictMono (lowerTransform b) := by
  intro x y hxy
  have h := Real.exp_strictMono hxy
  simp only [lowerTransform]
  linarith

theorem lowerTransform_gt (b m : ℝ) : b < lowerTransform b m := by
  simp only [lowerTransform]
  linarith [Real.exp_pos m]

theorem metalog3_lower_strictMonoOn_iff (a₁ a₂ a₃ b : ℝ) :
    StrictMonoOn (fun y => lowerTransform b (metalog3 a₁ a₂ a₃ y)) (Set.Ioo 0 1) ↔
      StrictMonoOn (metalog3 a₁ a₂ a₃) (Set.Ioo 0 1) :=
  strictMonoOn_comp_iff (strictMono_lowerTransform b)

/-- `Upper(b)` transform of `Metalog::quantile`: `M ↦ b - exp(-M)`. -/
noncomputable def upperTransform (b : ℝ) (m : ℝ) : ℝ := b - Real.exp (-m)

theorem strictMono_upperTransform (b : ℝ) : StrictMono (upperTransform b) := by
  intro x y hxy
  have h : Real.exp (-y) < Real.exp (-x) := Real.exp_strictMono (neg_lt_neg hxy)
  simp only [upperTransform]
  linarith

theorem upperTransform_lt (b m : ℝ) : upperTransform b m < b := by
  simp only [upperTransform]
  linarith [Real.exp_pos (-m)]

theorem metalog3_upper_strictMonoOn_iff (a₁ a₂ a₃ b : ℝ) :
    StrictMonoOn (fun y => upperTransform b (metalog3 a₁ a₂ a₃ y)) (Set.Ioo 0 1) ↔
      StrictMonoOn (metalog3 a₁ a₂ a₃) (Set.Ioo 0 1) :=
  strictMonoOn_comp_iff (strictMono_upperTransform b)

/-- `Bounded(l, u)` transform of `Metalog::quantile`:
`M ↦ l + (u - l) / (1 + exp(-M))`, the logistic in `M`. -/
noncomputable def boundedTransform (l u : ℝ) (m : ℝ) : ℝ :=
  l + (u - l) / (1 + Real.exp (-m))

theorem strictMono_boundedTransform {l u : ℝ} (hlu : l < u) :
    StrictMono (boundedTransform l u) := by
  intro x y hxy
  have hexp : Real.exp (-y) < Real.exp (-x) := Real.exp_strictMono (neg_lt_neg hxy)
  have hdiv : (u - l) / (1 + Real.exp (-x)) < (u - l) / (1 + Real.exp (-y)) :=
    div_lt_div_of_pos_left (by linarith : 0 < u - l)
      (by positivity : (0 : ℝ) < 1 + Real.exp (-y)) (by linarith [hexp])
  simp only [boundedTransform]
  linarith

theorem boundedTransform_mem_Ioo {l u : ℝ} (hlu : l < u) (m : ℝ) :
    boundedTransform l u m ∈ Set.Ioo l u := by
  constructor
  · have h1 : 0 < (u - l) / (1 + Real.exp (-m)) :=
      div_pos (by linarith) (by positivity)
    simp only [boundedTransform]
    linarith
  · have h2 : (u - l) / (1 + Real.exp (-m)) < u - l := by
      rw [div_lt_iff₀ (by positivity : (0 : ℝ) < 1 + Real.exp (-m))]
      have h4 : 0 < (u - l) * Real.exp (-m) :=
        mul_pos (sub_pos.mpr hlu) (Real.exp_pos _)
      have h5 : (u - l) * (1 + Real.exp (-m)) = (u - l) + (u - l) * Real.exp (-m) := by
        ring
      linarith
    simp only [boundedTransform]
    linarith

theorem metalog3_bounded_strictMonoOn_iff (a₁ a₂ a₃ l u : ℝ) (hlu : l < u) :
    StrictMonoOn (fun y => boundedTransform l u (metalog3 a₁ a₂ a₃ y))
        (Set.Ioo 0 1) ↔
      StrictMonoOn (metalog3 a₁ a₂ a₃) (Set.Ioo 0 1) :=
  strictMonoOn_comp_iff (strictMono_boundedTransform hlu)

end SipkitProofs
