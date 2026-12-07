module

public import Mathlib.Probability.Distributions.Gaussian.Real
public import Mathlib.Probability.CDF
public import Mathlib.MeasureTheory.Measure.Stieltjes
public import Mathlib.Topology.Order.IntermediateValue
public import Mathlib.Topology.Order.LeftRightLim

/-!
# Standard normal CDF and quantile

The standard normal CDF `Φ` is the CDF of `gaussianReal 0 1`, and the
quantile `Q` is its inverse on `(0, 1)`. This module is the Lean spec for
`normal.rs`: the CDF there is `½·erfc(−x/√2)` and the quantile is Wichura's
AS 241 rational approximation (`distrs::Normal::ppf`).

## Proven in this module

- `Φ` is strictly increasing (the Gaussian has an everywhere-positive
  density, so every nonempty open interval has positive mass).
- Symmetry: `Φ(−x) = 1 − Φ(x)` (the Gaussian is symmetric under negation).
- `0 < Φ(x) < 1` for every `x`.
- `Φ` is continuous (right-continuous as a Stieltjes function, and
  left-continuous because the Gaussian has no atoms), hence surjective
  onto `(0, 1)`, and the quantile `Q = invFun Φ` satisfies
  `Φ(Q p) = p` for `p ∈ (0, 1)` and `Q(Φ x) = x`, with the symmetry
  `Q(1 − p) = −Q(p)`.

## Stated specification (not proven here)

- The AS 241 error bound: see `NormalAS241.lean`. The 4.6e-16 figure in
  `fixtures/normal-accuracy.json` is a measured property of the
  floating-point evaluation; the Lean bound there is the real-arithmetic
  approximation error, proved separately from any rounding error.
- The identity of this `Φ` with the `erfc` formula in `normal.rs`:
  Mathlib has no `erf`/`erfc`, so the equivalence is a stated spec, not a
  theorem. What is proven is the CDF of the standard Gaussian, which is
  the object the Rust CDF computes.
-/


@[expose] public section

open MeasureTheory Measure Set Filter ProbabilityTheory

open scoped Topology

namespace SipkitProofs

/-- The standard normal CDF, as the CDF of `gaussianReal 0 1`. -/
noncomputable def normalCDF (x : ℝ) : ℝ := ProbabilityTheory.cdf (gaussianReal 0 1) x

/-- `Φ(x) = μ(Iic x)` for the standard Gaussian measure. -/
theorem normalCDF_eq_measureReal (x : ℝ) :
    normalCDF x = (gaussianReal 0 1).real (Set.Iic x) :=
  ProbabilityTheory.cdf_eq_real _ x

/-- The Gaussian gives positive mass to every nonempty open interval:
the density `gaussianPDFReal` is everywhere positive. -/
theorem gaussianReal_Ioc_pos {a b : ℝ} (hab : a < b) :
    (0 : ℝ) < (gaussianReal 0 1).real (Set.Ioc a b) := by
  have hμ : (0 : ENNReal) < (gaussianReal 0 1) (Set.Ioc a b) := by
    rw [gaussianReal_apply 0 (by norm_num : (1 : NNReal) ≠ 0) (Set.Ioc a b)]
    rw [setLIntegral_pos_iff (measurable_gaussianPDF 0 1)]
    have hsupp : Function.support (gaussianPDF (0 : ℝ) 1) ∩ Set.Ioc a b = Set.Ioc a b := by
      rw [support_gaussianPDF (μ := (0 : ℝ)) (v := 1) (by norm_num), Set.univ_inter]
    rw [hsupp, Real.volume_Ioc]
    exact ENNReal.ofReal_pos.mpr (sub_pos.mpr hab)
  have htop : (gaussianReal 0 1) (Set.Ioc a b) ≠ ⊤ := measure_ne_top _ _
  rw [show (gaussianReal 0 1).real (Set.Ioc a b)
      = ((gaussianReal 0 1) (Set.Ioc a b)).toReal from rfl]
  exact ENNReal.toReal_pos hμ.ne' htop

/-- `Φ` is strictly increasing. -/
theorem strictMono_normalCDF : StrictMono normalCDF := by
  intro a b hab
  have hsplit : (gaussianReal 0 1).real (Set.Iic b) =
      (gaussianReal 0 1).real (Set.Iic a) + (gaussianReal 0 1).real (Set.Ioc a b) := by
    have hmeas : (gaussianReal 0 1) (Set.Iic b) =
        (gaussianReal 0 1) (Set.Iic a) + (gaussianReal 0 1) (Set.Ioc a b) := by
      rw [← Set.Iic_union_Ioc_eq_Iic hab.le]
      exact measure_union
        (Set.disjoint_left.mpr (fun x hx1 hx2 => absurd (lt_of_lt_of_le hx2.1 hx1) (lt_irrefl _)))
        measurableSet_Ioc
    have h1 : (gaussianReal 0 1) (Set.Iic a) ≠ ⊤ := measure_ne_top _ _
    have h2 : (gaussianReal 0 1) (Set.Ioc a b) ≠ ⊤ := measure_ne_top _ _
    show ((gaussianReal 0 1) (Set.Iic b)).toReal
      = ((gaussianReal 0 1) (Set.Iic a)).toReal + ((gaussianReal 0 1) (Set.Ioc a b)).toReal
    rw [hmeas, ENNReal.toReal_add h1 h2]
  rw [normalCDF_eq_measureReal, normalCDF_eq_measureReal, hsplit]
  exact lt_add_of_pos_right _ (gaussianReal_Ioc_pos hab)

/-- The Gaussian is symmetric under negation. -/
theorem gaussianReal_map_neg :
    (gaussianReal 0 1).map (fun a : ℝ => -a) = gaussianReal 0 1 := by
  have h := gaussianReal_map_const_mul (μ := (0 : ℝ)) (v := (1 : NNReal)) (-1)
  have hfun : (fun x : ℝ => (-1 : ℝ) * x) = (fun a : ℝ => -a) :=
    funext fun x => neg_one_mul x
  rw [hfun] at h
  have h0 : (-1 : ℝ) * (0 : ℝ) = 0 := by ring
  have h1 : (NNReal.mk ((-1 : ℝ) ^ 2) (sq_nonneg (-1 : ℝ)) : NNReal) * 1 = 1 := by
    apply NNReal.eq
    simp only [NNReal.coe_mul, NNReal.coe_mk, NNReal.coe_one]
    norm_num
  rw [h0, h1] at h
  exact h

/-- Symmetry of the standard normal CDF: `Φ(−x) = 1 − Φ(x)`. -/
theorem normalCDF_neg (x : ℝ) : normalCDF (-x) = 1 - normalCDF x := by
  have hnoatom : (gaussianReal 0 1) ({x} : Set ℝ) = 0 :=
    (nullSingletonClass_gaussianReal (by norm_num : (1 : NNReal) ≠ 0)).measure_singleton x
  have hIci : (gaussianReal 0 1).real (Set.Ici x) = 1 - (gaussianReal 0 1).real (Set.Iic x) := by
    have hIoi : (gaussianReal 0 1).real (Set.Ioi x) = 1 - (gaussianReal 0 1).real (Set.Iic x) := by
      have h1 : (gaussianReal 0 1) (Set.Ioi x) + (gaussianReal 0 1) (Set.Iic x) = 1 := by
        have hunion : Set.Ioi x ∪ Set.Iic x = Set.univ := by
          ext y
          simp only [Set.mem_union, Set.mem_Ioi, Set.mem_Iic, Set.mem_univ, iff_true]
          exact lt_or_ge x y
        have hdisj : Disjoint (Set.Ioi x) (Set.Iic x) :=
          Set.disjoint_left.mpr (fun y hy1 hy2 => absurd (lt_of_lt_of_le hy1 hy2) (lt_irrefl _))
        have h : (gaussianReal 0 1) (Set.Ioi x ∪ Set.Iic x)
            = (gaussianReal 0 1) (Set.Ioi x) + (gaussianReal 0 1) (Set.Iic x) :=
          measure_union hdisj measurableSet_Iic
        rw [hunion, measure_univ] at h
        exact h.symm
      have h2 : (gaussianReal 0 1) (Set.Ioi x) ≠ ⊤ := measure_ne_top _ _
      have h3 : (gaussianReal 0 1) (Set.Iic x) ≠ ⊤ := measure_ne_top _ _
      show ((gaussianReal 0 1) (Set.Ioi x)).toReal
        = 1 - ((gaussianReal 0 1) (Set.Iic x)).toReal
      have h4 : ((gaussianReal 0 1) (Set.Ioi x)).toReal
          + ((gaussianReal 0 1) (Set.Iic x)).toReal = 1 := by
        rw [← ENNReal.toReal_add h2 h3, h1]
        simp
      linarith
    have hIci_eq : (gaussianReal 0 1) (Set.Ici x) = (gaussianReal 0 1) (Set.Ioi x) := by
      have hdisj : Disjoint (Set.Ioi x) ({x} : Set ℝ) :=
        Set.disjoint_singleton_right.mpr (by simp)
      have hunion : Set.Ioi x ∪ ({x} : Set ℝ) = Set.Ici x := by
        ext y
        simp only [Set.mem_union, Set.mem_Ioi, Set.mem_singleton_iff, Set.mem_Ici]
        constructor
        · rintro (h | rfl)
          · exact le_of_lt h
          · exact le_rfl
        · intro h
          rcases lt_or_eq_of_le h with h | h
          · exact Or.inl h
          · exact Or.inr h.symm
      rw [← hunion, measure_union hdisj (measurableSet_singleton x), hnoatom, add_zero]
    rw [show (gaussianReal 0 1).real (Set.Ici x)
        = ((gaussianReal 0 1) (Set.Ici x)).toReal from rfl]
    rw [hIci_eq]
    exact hIoi
  have hpre : Set.Iic (-x) = (fun a : ℝ => -a) ⁻¹' (Set.Ici x) := by
    ext y
    simp only [Set.mem_Iic, Set.mem_preimage, Set.mem_Ici]
    constructor
    · intro h
      have h2 := neg_le_neg h
      simpa using h2
    · intro h; exact le_neg.mp h
  rw [normalCDF_eq_measureReal, normalCDF_eq_measureReal, hpre]
  show ((gaussianReal 0 1) ((fun a : ℝ => -a) ⁻¹' Set.Ici x)).toReal
    = 1 - ((gaussianReal 0 1) (Set.Iic x)).toReal
  rw [← Measure.map_apply measurable_neg measurableSet_Ici, gaussianReal_map_neg]
  exact hIci

/-- `Φ` takes values strictly between 0 and 1. -/
theorem normalCDF_mem_Ioo (x : ℝ) : normalCDF x ∈ Set.Ioo (0 : ℝ) 1 := by
  constructor
  · have h := strictMono_normalCDF (show x - 1 < x by linarith)
    have h0 : 0 ≤ normalCDF (x - 1) := ProbabilityTheory.cdf_nonneg _ _
    linarith
  · have h := strictMono_normalCDF (show x < x + 1 by linarith)
    have h1 : normalCDF (x + 1) ≤ 1 := ProbabilityTheory.cdf_le_one _ _
    linarith

/-- `Φ` is continuous: right-continuous as a Stieltjes function, and
left-continuous because the Gaussian has no atoms. -/
theorem continuous_normalCDF : Continuous normalCDF := by
  rw [continuous_iff_continuousAt]
  intro x
  have hleft : ContinuousWithinAt normalCDF (Set.Iio x) x := by
    apply (Monotone.continuousWithinAt_Iio_iff_leftLim_eq
      (ProbabilityTheory.monotone_cdf _)).mpr
    have hnoatom : (gaussianReal 0 1) ({x} : Set ℝ) = 0 :=
      (nullSingletonClass_gaussianReal (by norm_num : (1 : NNReal) ≠ 0)).measure_singleton x
    have hmeas : (ProbabilityTheory.cdf (gaussianReal 0 1)).measure ({x} : Set ℝ) = 0 := by
      rw [ProbabilityTheory.measure_cdf]
      exact hnoatom
    rw [StieltjesFunction.measure_singleton] at hmeas
    have hle : Function.leftLim (ProbabilityTheory.cdf (gaussianReal 0 1)) x
        ≤ ProbabilityTheory.cdf (gaussianReal 0 1) x :=
      Monotone.leftLim_le (ProbabilityTheory.monotone_cdf _) le_rfl
    have h0 : ProbabilityTheory.cdf (gaussianReal 0 1) x
        - Function.leftLim (ProbabilityTheory.cdf (gaussianReal 0 1)) x ≤ 0 :=
      ENNReal.ofReal_eq_zero.mp hmeas
    exact le_antisymm hle (by linarith)
  have hright : ContinuousWithinAt normalCDF (Set.Ici x) x :=
    (ProbabilityTheory.cdf (gaussianReal 0 1)).right_continuous x
  have hunion : Set.Iio x ∪ Set.Ici x = Set.univ := by
    ext y
    simp only [Set.mem_union, Set.mem_Iio, Set.mem_Ici, Set.mem_univ, iff_true]
    exact lt_or_ge y x
  rw [← continuousWithinAt_univ, ← hunion]
  exact hleft.union hright

/-- `Φ` is surjective onto `(0, 1)`: it tends to 0 at `−∞` and to 1 at `+∞`. -/
theorem normalCDF_surjective_Ioo (p : ℝ) (hp : p ∈ Set.Ioo (0 : ℝ) 1) :
    ∃ x, normalCDF x = p := by
  have htend0 : Filter.Tendsto normalCDF Filter.atBot (𝓝 0) :=
    ProbabilityTheory.tendsto_cdf_atBot _
  have htend1 : Filter.Tendsto normalCDF Filter.atTop (𝓝 1) :=
    ProbabilityTheory.tendsto_cdf_atTop _
  obtain ⟨a, ha⟩ : ∃ a, normalCDF a < p := by
    have h : ∀ᶠ y in Filter.atBot, normalCDF y < p :=
      htend0.eventually (Iio_mem_nhds hp.1)
    obtain ⟨a, ha⟩ := Filter.eventually_atBot.1 h
    exact ⟨a, ha a le_rfl⟩
  obtain ⟨b, hb⟩ : ∃ b, p < normalCDF b := by
    have h : ∀ᶠ y in Filter.atTop, p < normalCDF y :=
      htend1.eventually (lt_mem_nhds hp.2)
    obtain ⟨b, hb⟩ := Filter.eventually_atTop.1 h
    exact ⟨b, hb b le_rfl⟩
  have hab : a ≤ b := by
    by_contra hcon
    push Not at hcon
    have hlt := strictMono_normalCDF hcon
    linarith
  have hmem : p ∈ Set.Ioo (normalCDF a) (normalCDF b) := ⟨ha, hb⟩
  obtain ⟨x, -, hx⟩ := intermediate_value_Ioo hab
    (continuous_normalCDF.continuousOn) hmem
  exact ⟨x, hx⟩

/-- The standard normal quantile function, the inverse of `Φ` on `(0, 1)`. -/
noncomputable def normalQuantile (p : ℝ) : ℝ := Function.invFun normalCDF p

/-- `Φ(Q p) = p` for `p ∈ (0, 1)`. -/
theorem normalCDF_normalQuantile {p : ℝ} (hp : p ∈ Set.Ioo (0 : ℝ) 1) :
    normalCDF (normalQuantile p) = p :=
  Function.invFun_eq (normalCDF_surjective_Ioo p hp)

/-- `Q(Φ x) = x`. -/
theorem normalQuantile_normalCDF (x : ℝ) : normalQuantile (normalCDF x) = x :=
  Function.leftInverse_invFun (StrictMono.injective strictMono_normalCDF) x

/-- Quantile symmetry: `Q(1 − p) = −Q(p)`. -/
theorem normalQuantile_one_sub {p : ℝ} (hp : p ∈ Set.Ioo (0 : ℝ) 1) :
    normalQuantile (1 - p) = -normalQuantile p := by
  have hp' : (1 - p) ∈ Set.Ioo (0 : ℝ) 1 := ⟨by linarith [hp.2], by linarith [hp.1]⟩
  apply StrictMono.injective strictMono_normalCDF
  rw [normalCDF_normalQuantile hp', normalCDF_neg, normalCDF_normalQuantile hp]

end SipkitProofs
