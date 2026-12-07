module

public import SipkitProofs.Normal
public import Mathlib.Analysis.Complex.ExponentialBounds
public import Mathlib.MeasureTheory.Integral.IntervalIntegral.Basic
public import Mathlib.Tactic.Linarith

/-!
# Wichura AS 241 (PPND16) — the normal quantile, in real arithmetic

`normal.rs` computes the standard normal quantile with Wichura's
Algorithm AS 241 (PPND16, Applied Statistics 37 (1988) 477–484), via
`distrs::Normal::ppf`. This module formalizes that algorithm exactly:
the three regions (central `|q| < 0.425`, near tail `r < 5`, far tail
`r ≥ 5`, where `q = p - 1/2` and `r = √(-log p)` or `√(-log (1-p))`),
with the published coefficients as exact rationals and Horner
evaluation in real arithmetic. The coefficient lists were extracted
from the `distrs` 0.2.3 source (`Normal::ppf`); the Lean lists are
exact fractions, not floats.

## Two separate statements, and the rounding decision

The measured figure — max scaled error **4.627e-16**, scaled error
`|approx - true| / max(1, |true|)`, measured 2026-11-24 against
mpmath 60-digit references (`fixtures/normal-accuracy.json`,
`quantile_tol`; worst at `p ≈ 0.075`, just below the `|q| = 0.425`
boundary, in every branch down to `p = 1e-300`) — is a property of
the **floating-point** evaluation (f64 Horner in `distrs`). It
includes rounding, and it describes a different object from the
real-valued rational functions formalized here.

So the two statements are kept separate, as specified:

- **Approximation error (the target of this module):** the exact
  rational function, evaluated in real arithmetic with the published
  coefficients as exact rationals, is within `ε` of the true inverse
  normal CDF in each region. This is the statement a proof here is
  about. It is expected to be much smaller than 4.6e-16 — the
  measured figure is dominated by rounding — but no concrete
  real-arithmetic `ε` is claimed yet (see below).
- **Rounding error (decided: deferred, not formalized):** a
  floating-point evaluation of Horner's scheme stays within a few
  ulps of the real-valued result. This is where most of the measured
  4.6e-16 comes from, and matching that figure would need this
  statement too, using a floating-point model. No such model is
  formalized here. The real-arithmetic results below are therefore
  **not** presented as the floating-point bound: they are a stronger
  and more honest result about a different object.

## Proven in this module

- The algorithm is well-defined on `(0, 1)`: every denominator is
  positive on its region (all coefficients are positive; the central
  radius `0.180625 - q² ≥ 0`; the near-tail radius is `≥ 1.6`, proved
  from Mathlib's ten-digit bounds on `log 2`, `log 3`, `log 5`, so
  `r - 1.6 ≥ 0`; the far-tail shift `r - 5 ≥ 0` is the branch
  condition itself).
- Symmetry: `ppnd16 (1 - p) = -ppnd16 p`; `ppnd16 (1/2) = 0`; the
  approximation has the sign of `p - 1/2`.
- The tail radius is strictly monotone on each tail (decreasing in
  `p` on the lower tail, increasing on the upper tail).
- Region boundaries are explicit: at `|q| = 0.425` the tail branch
  applies (the central test is strict); at `r = 5` the far-tail
  branch applies (the near-tail test is strict).
- The conversion lemma `quantile_error_of_residual`: if the
  forward-map residual `|Φ(x) - p|` is at most `δ`, and the density
  is at least `m > 0` on the interval between `x` and the true
  quantile, then `|x - Q(p)| ≤ δ / m`. This is the tractable half of
  the approximation-error bound, proved here via the CDF-difference
  identity `Φ(b) - Φ(a) = ∫ a..b φ`.

## Stated specification (not proven here)

- The approximation-error bound itself: a concrete `ε` with
  `|ppnd16 p - normalQuantile p| ≤ ε · max(1, |normalQuantile p|)`
  for all `p ∈ (0, 1)`. The remaining work is a bound on the
  forward-map residual `|Φ(ppnd16 p) - p|`, converted by the lemma
  above. That needs rigorous `Φ` enclosures (Taylor series on
  interior intervals, a continued fraction or asymptotic bound in
  the tails), rigorous `log`/`sqrt` enclosures in the tail branches,
  and interval subdivision with a derivative (Lipschitz) bound on
  each piece — the standard computer-assisted route. Mathlib has the
  Gaussian integral but no tight, usable numeric enclosures of `Φ`,
  so that machinery has to be built first; it is a large
  formalization in its own right and is deferred, not attempted
  here. The conversion lemma is the bridge it will use.

## Test-pinned

- The measured 4.627e-16 figure and the per-branch accuracy against
  mpmath (`fixtures/normal-accuracy.json`,
  `normal_matches_accuracy_fixture` in `crates/sipkit/tests/copula.rs`).
- The identity of this `Φ` with the `erfc` formula in `normal.rs`:
  Mathlib has no `erf`/`erfc` (see `Normal.lean`).
-/


@[expose] public section

open MeasureTheory Measure Set Filter ProbabilityTheory

open scoped Topology

namespace SipkitProofs

def ppnd16CoeffsP : List ℚ :=
  [((25090809287301226727 : ℚ) / 10000000000000000), ((6686115116717625621 : ℚ) / 200000000000000), ((67265770927008700853 : ℚ) / 1000000000000000), ((45921953931549871457 : ℚ) / 1000000000000000), ((109853550124075689 : ℚ) / 8000000000000), ((19715909503065514427 : ℚ) / 10000000000000000), ((2662833357835687549 : ℚ) / 20000000000000000), ((211695804549772913 : ℚ) / 62500000000000000)]

def ppnd16CoeffsQ : List ℚ :=
  [((5226495278852854561 : ℚ) / 1000000000000000), ((14364542867860971337 : ℚ) / 500000000000000), ((3930789580009271061 : ℚ) / 100000000000000), ((21213794301586595867 : ℚ) / 1000000000000000), ((53941960214247511077 : ℚ) / 10000000000000000), ((6871870074920579083 : ℚ) / 10000000000000000), ((10578332675400227813 : ℚ) / 250000000000000000), (1 : ℚ)]

def ppnd16CoeffsP2 : List ℚ :=
  [((19363625356958535191 : ℚ) / 25000000000000000000000), ((227238449892691845833 : ℚ) / 10000000000000000000000), ((24178072517745061177 : ℚ) / 100000000000000000000), ((63522912622618419129 : ℚ) / 50000000000000000000), ((45598104059540057563 : ℚ) / 12500000000000000000), ((11538994442921382811 : ℚ) / 2000000000000000000), ((46303378461565452959 : ℚ) / 10000000000000000000), ((71171855537484178867 : ℚ) / 50000000000000000000)]

def ppnd16CoeffsQ2 : List ℚ :=
  [((26268751791110421081 : ℚ) / 25000000000000000000000000000), ((2737969042497672473 : ℚ) / 5000000000000000000000), ((75993332818082285983 : ℚ) / 5000000000000000000000), ((14810397642748007459 : ℚ) / 100000000000000000000), ((13795346699702000091 : ℚ) / 20000000000000000000), ((8381924150919019247 : ℚ) / 5000000000000000000), ((205319162663775882187 : ℚ) / 100000000000000000000), (1 : ℚ)]

def ppnd16CoeffsP3 : List ℚ :=
  [((40206687985845762653 : ℚ) / 200000000000000000000000000), ((54231111374869751563 : ℚ) / 2000000000000000000000000), ((6213304736940392193 : ℚ) / 5000000000000000000000), ((26532189526576123093 : ℚ) / 1000000000000000000000), ((29656057182850489123 : ℚ) / 100000000000000000000), ((8924132699586456679 : ℚ) / 5000000000000000000), ((54637849111641143699 : ℚ) / 10000000000000000000), ((16644761608752759443 : ℚ) / 2500000000000000000)]

def ppnd16CoeffsQ3 : List ℚ :=
  [((51106577584748494641 : ℚ) / 25000000000000000000000000000000000), ((14215117583164458887 : ℚ) / 100000000000000000000000000), ((9231591587550273409 : ℚ) / 500000000000000000000000), ((7868691311456132591 : ℚ) / 10000000000000000000000), ((5950144516340245941 : ℚ) / 400000000000000000000), ((13692988092273580531 : ℚ) / 100000000000000000000), ((59983220655588793769 : ℚ) / 100000000000000000000), (1 : ℚ)]

/-- Horner evaluation of a coefficient list (highest degree first,
constant last) at `r`, in real arithmetic with the coefficients as
exact rationals. -/
noncomputable def hornerEval (coeffs : List ℚ) (r : ℝ) : ℝ :=
  coeffs.foldl (fun (acc : ℝ) (c : ℚ) => acc * r + (c : ℝ)) 0

theorem hornerEval_foldl_pos {coeffs : List ℚ} {r : ℝ} (hr : 0 ≤ r) :
    ∀ (_h : ∀ e ∈ coeffs, 0 < e) {acc : ℝ}, 0 < acc →
      0 < coeffs.foldl (fun (a : ℝ) (d : ℚ) => a * r + (d : ℝ)) acc := by
  induction coeffs with
  | nil => intro _ _ hacc; exact hacc
  | cons c cs ih =>
    intro h acc hacc
    rw [List.foldl_cons]
    apply ih
    · intro e he
      exact h e (List.mem_cons_of_mem c he)
    · have hc : (0 : ℝ) < (c : ℝ) := by exact_mod_cast h c (List.mem_cons_self)
      have hnn : 0 ≤ acc * r := mul_nonneg (le_of_lt hacc) hr
      linarith

/-- A Horner evaluation with all-positive coefficients at a nonnegative
point is positive — so no PPND16 denominator can vanish on its region. -/
theorem hornerEval_pos {coeffs : List ℚ} (h : ∀ e ∈ coeffs, 0 < e) {r : ℝ} (hr : 0 ≤ r)
    (hne : coeffs ≠ []) : 0 < hornerEval coeffs r := by
  cases coeffs with
  | nil => exact absurd rfl hne
  | cons c cs =>
    unfold hornerEval
    rw [List.foldl_cons]
    apply hornerEval_foldl_pos hr
    · intro e he
      exact h e (List.mem_cons_of_mem c he)
    · have hc : (0 : ℝ) < (c : ℝ) := by exact_mod_cast h c (List.mem_cons_self)
      simpa using hc

theorem ppnd16CoeffsP_pos : ∀ c ∈ ppnd16CoeffsP, 0 < c := by
  intro c hc
  simp only [ppnd16CoeffsP, List.mem_cons, List.not_mem_nil, or_false] at hc
  rcases hc with rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl <;> norm_num
theorem ppnd16CoeffsQ_pos : ∀ c ∈ ppnd16CoeffsQ, 0 < c := by
  intro c hc
  simp only [ppnd16CoeffsQ, List.mem_cons, List.not_mem_nil, or_false] at hc
  rcases hc with rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl <;> norm_num
theorem ppnd16CoeffsP2_pos : ∀ c ∈ ppnd16CoeffsP2, 0 < c := by
  intro c hc
  simp only [ppnd16CoeffsP2, List.mem_cons, List.not_mem_nil, or_false] at hc
  rcases hc with rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl <;> norm_num
theorem ppnd16CoeffsQ2_pos : ∀ c ∈ ppnd16CoeffsQ2, 0 < c := by
  intro c hc
  simp only [ppnd16CoeffsQ2, List.mem_cons, List.not_mem_nil, or_false] at hc
  rcases hc with rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl <;> norm_num
theorem ppnd16CoeffsP3_pos : ∀ c ∈ ppnd16CoeffsP3, 0 < c := by
  intro c hc
  simp only [ppnd16CoeffsP3, List.mem_cons, List.not_mem_nil, or_false] at hc
  rcases hc with rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl <;> norm_num
theorem ppnd16CoeffsQ3_pos : ∀ c ∈ ppnd16CoeffsQ3, 0 < c := by
  intro c hc
  simp only [ppnd16CoeffsQ3, List.mem_cons, List.not_mem_nil, or_false] at hc
  rcases hc with rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl <;> norm_num

theorem hornerEval_ppnd16CoeffsP_pos {r : ℝ} (hr : 0 ≤ r) :
    0 < hornerEval ppnd16CoeffsP r :=
  hornerEval_pos ppnd16CoeffsP_pos hr (by decide)
theorem hornerEval_ppnd16CoeffsQ_pos {r : ℝ} (hr : 0 ≤ r) :
    0 < hornerEval ppnd16CoeffsQ r :=
  hornerEval_pos ppnd16CoeffsQ_pos hr (by decide)
theorem hornerEval_ppnd16CoeffsP2_pos {r : ℝ} (hr : 0 ≤ r) :
    0 < hornerEval ppnd16CoeffsP2 r :=
  hornerEval_pos ppnd16CoeffsP2_pos hr (by decide)
theorem hornerEval_ppnd16CoeffsQ2_pos {r : ℝ} (hr : 0 ≤ r) :
    0 < hornerEval ppnd16CoeffsQ2 r :=
  hornerEval_pos ppnd16CoeffsQ2_pos hr (by decide)
theorem hornerEval_ppnd16CoeffsP3_pos {r : ℝ} (hr : 0 ≤ r) :
    0 < hornerEval ppnd16CoeffsP3 r :=
  hornerEval_pos ppnd16CoeffsP3_pos hr (by decide)
theorem hornerEval_ppnd16CoeffsQ3_pos {r : ℝ} (hr : 0 ≤ r) :
    0 < hornerEval ppnd16CoeffsQ3 r :=
  hornerEval_pos ppnd16CoeffsQ3_pos hr (by decide)

/-- `q = p - 1/2`. -/
noncomputable def ppnd16Q (p : ℝ) : ℝ := p - 1 / 2

/-- The tail radius `r = √(-log p)` (lower tail) or `√(-log (1 - p))`
(upper tail). -/
noncomputable def ppnd16R (p : ℝ) : ℝ :=
  Real.sqrt (-Real.log (if ppnd16Q p < 0 then p else 1 - p))

/-- The tail sign: `-1` in the lower tail, `+1` in the upper tail. -/
noncomputable def ppnd16Sign (p : ℝ) : ℝ := if ppnd16Q p < 0 then -1 else 1

/-- The central rational piece: `q · P(r) / Q(r)` with `r = 0.180625 - q²`. -/
noncomputable def ppnd16Central (q : ℝ) : ℝ :=
  q * hornerEval ppnd16CoeffsP (0.180625 - q ^ 2) /
    hornerEval ppnd16CoeffsQ (0.180625 - q ^ 2)

/-- The near-tail piece: `sign · P2(r - 1.6) / Q2(r - 1.6)`. -/
noncomputable def ppnd16Near (r sign : ℝ) : ℝ :=
  sign * hornerEval ppnd16CoeffsP2 (r - 1.6) / hornerEval ppnd16CoeffsQ2 (r - 1.6)

/-- The far-tail piece: `sign · P3(r - 5) / Q3(r - 5)`. -/
noncomputable def ppnd16Far (r sign : ℝ) : ℝ :=
  sign * hornerEval ppnd16CoeffsP3 (r - 5) / hornerEval ppnd16CoeffsQ3 (r - 5)

/-- Wichura's AS 241 (PPND16) in real arithmetic: the exact rational
function, with the published coefficients as exact rationals. The
domain is `(0, 1)`; outside it the Rust code returns NaN. -/
noncomputable def ppnd16 (p : ℝ) : ℝ :=
  if |ppnd16Q p| < 0.425 then ppnd16Central (ppnd16Q p)
  else if ppnd16R p < 5 then ppnd16Near (ppnd16R p) (ppnd16Sign p)
  else ppnd16Far (ppnd16R p) (ppnd16Sign p)

theorem ppnd16_central {p : ℝ} (h : |ppnd16Q p| < 0.425) :
    ppnd16 p = ppnd16Central (ppnd16Q p) := by
  unfold ppnd16
  rw [ite_eq_left h]

theorem ppnd16_near {p : ℝ} (h1 : ¬ |ppnd16Q p| < 0.425) (h2 : ppnd16R p < 5) :
    ppnd16 p = ppnd16Near (ppnd16R p) (ppnd16Sign p) := by
  unfold ppnd16
  rw [ite_eq_right h1, ite_eq_left h2]

theorem ppnd16_far {p : ℝ} (h1 : ¬ |ppnd16Q p| < 0.425) (h2 : ¬ ppnd16R p < 5) :
    ppnd16 p = ppnd16Far (ppnd16R p) (ppnd16Sign p) := by
  unfold ppnd16
  rw [ite_eq_right h1, ite_eq_right h2]

/-- Region boundary `|q| = 0.425`: the central test is strict, so the
tail branch applies. -/
theorem ppnd16_boundary_q {p : ℝ} (h : |ppnd16Q p| = 0.425) :
    ppnd16 p = if ppnd16R p < 5 then ppnd16Near (ppnd16R p) (ppnd16Sign p)
      else ppnd16Far (ppnd16R p) (ppnd16Sign p) := by
  unfold ppnd16
  rw [ite_eq_right (by rw [h]; norm_num)]

/-- Region boundary `r = 5`: the near-tail test is strict, so the
far-tail branch applies. -/
theorem ppnd16_boundary_r {p : ℝ} (h1 : ¬ |ppnd16Q p| < 0.425) (h2 : ppnd16R p = 5) :
    ppnd16 p = ppnd16Far (ppnd16R p) (ppnd16Sign p) := by
  unfold ppnd16
  rw [ite_eq_right h1, ite_eq_right (by rw [h2]; norm_num)]

theorem ppnd16Q_one_sub (p : ℝ) : ppnd16Q (1 - p) = -ppnd16Q p := by
  unfold ppnd16Q
  ring

theorem ppnd16R_one_sub (p : ℝ) : ppnd16R (1 - p) = ppnd16R p := by
  unfold ppnd16R
  by_cases h : ppnd16Q p < 0
  · have h' : ¬ ppnd16Q (1 - p) < 0 := by
      rw [ppnd16Q_one_sub, neg_lt_zero]
      exact not_lt.mpr (le_of_lt h)
    rw [ite_eq_left h, ite_eq_right h']
    rw [show (1 : ℝ) - (1 - p) = p by ring]
  · by_cases h0 : ppnd16Q p = 0
    · have h' : ¬ ppnd16Q (1 - p) < 0 := by
        rw [ppnd16Q_one_sub, h0, neg_zero]
        exact not_lt.mpr (le_refl 0)
      rw [ite_eq_right h, ite_eq_right h']
      rw [show (1 : ℝ) - (1 - p) = p by ring]
      have hp : p = 1 / 2 := by unfold ppnd16Q at h0; linarith
      rw [hp, show (1 : ℝ) - 1 / 2 = 1 / 2 by norm_num]
    · have hq : 0 < ppnd16Q p := lt_of_le_of_ne (not_lt.mp h) (Ne.symm h0)
      have h' : ppnd16Q (1 - p) < 0 := by
        rw [ppnd16Q_one_sub, neg_lt_zero]
        exact hq
      rw [ite_eq_right h, ite_eq_left h']

/-- The tail sign is antisymmetric away from `p = 1/2` (at `p = 1/2`
both sides are `+1`, but the approximation is `0` there, so the sign
does not matter). -/
theorem ppnd16Sign_one_sub_of_ne {p : ℝ} (h : ppnd16Q p ≠ 0) :
    ppnd16Sign (1 - p) = -ppnd16Sign p := by
  unfold ppnd16Sign
  by_cases hq : ppnd16Q p < 0
  · have h' : ¬ ppnd16Q (1 - p) < 0 := by
      rw [ppnd16Q_one_sub, neg_lt_zero]
      exact not_lt.mpr (le_of_lt hq)
    rw [ite_eq_left hq, ite_eq_right h']
    norm_num
  · have hq' : 0 < ppnd16Q p := lt_of_le_of_ne (not_lt.mp hq) (Ne.symm h)
    have h' : ppnd16Q (1 - p) < 0 := by
      rw [ppnd16Q_one_sub, neg_lt_zero]
      exact hq'
    rw [ite_eq_right hq, ite_eq_left h']

/-- The approximation is odd about `p = 1/2`. -/
theorem ppnd16_one_sub (p : ℝ) : ppnd16 (1 - p) = -ppnd16 p := by
  by_cases hq0 : ppnd16Q p = 0
  · have hp : p = 1 / 2 := by unfold ppnd16Q at hq0; linarith
    rw [hp]
    have h12 : (1 : ℝ) - 1 / 2 = 1 / 2 := by norm_num
    rw [h12]
    have hQ : ppnd16Q (1 / 2 : ℝ) = 0 := by unfold ppnd16Q; ring
    have hc : |ppnd16Q (1 / 2 : ℝ)| < 0.425 := by rw [hQ]; norm_num
    rw [ppnd16_central hc]
    unfold ppnd16Central
    rw [hQ]
    simp
  · by_cases hc : |ppnd16Q p| < 0.425
    · have hc' : |ppnd16Q (1 - p)| < 0.425 := by
        rw [ppnd16Q_one_sub, abs_neg]; exact hc
      rw [ppnd16_central hc, ppnd16_central hc', ppnd16Q_one_sub]
      simp only [ppnd16Central]
      ring_nf
    · have hR : ppnd16R (1 - p) = ppnd16R p := ppnd16R_one_sub p
      have hS : ppnd16Sign (1 - p) = -ppnd16Sign p := ppnd16Sign_one_sub_of_ne hq0
      by_cases hr : ppnd16R p < 5
      · have hr' : ppnd16R (1 - p) < 5 := by rw [hR]; exact hr
        have h1 : ¬ |ppnd16Q (1 - p)| < 0.425 := by
          rw [ppnd16Q_one_sub, abs_neg]; exact hc
        rw [ppnd16_near hc hr, ppnd16_near h1 hr', hR, hS]
        simp only [ppnd16Near]
        ring
      · have hr' : ¬ ppnd16R (1 - p) < 5 := by rw [hR]; exact hr
        have h1 : ¬ |ppnd16Q (1 - p)| < 0.425 := by
          rw [ppnd16Q_one_sub, abs_neg]; exact hc
        rw [ppnd16_far hc hr, ppnd16_far h1 hr', hR, hS]
        simp only [ppnd16Far]
        ring

theorem ppnd16_half : ppnd16 (1 / 2) = 0 := by
  have hQ : ppnd16Q (1 / 2 : ℝ) = 0 := by unfold ppnd16Q; ring
  have hc : |ppnd16Q (1 / 2 : ℝ)| < 0.425 := by rw [hQ]; norm_num
  rw [ppnd16_central hc]
  unfold ppnd16Central
  rw [hQ]
  simp

/-- `log 0.075 < -2.56`, from Mathlib's ten-digit bounds on `log 2`,
`log 3` and `log 5`. -/
theorem log_0075_lt : Real.log 0.075 < -2.56 := by
  have h1 : Real.log (0.075 : ℝ) = Real.log 3 - 3 * Real.log 2 - Real.log 5 := by
    have e1 : (0.075 : ℝ) = 3 / 40 := by norm_num
    rw [e1, Real.log_div (by norm_num) (by norm_num)]
    have e2 : (40 : ℝ) = 8 * 5 := by norm_num
    rw [e2, Real.log_mul (by norm_num) (by norm_num)]
    have e3 : (8 : ℝ) = 2 ^ 3 := by norm_num
    rw [e3, Real.log_pow]
    ring
  rw [h1]
  have h2 := Real.log_two_gt_d9
  have h3 := Real.log_three_lt_d9
  have h5 := Real.log_five_gt_d9
  linarith

/-- The tail radius at a point `t ≤ 0.075` is at least `1.6`, so the
near-tail shift `r - 1.6` stays nonnegative. -/
theorem sqrt_neg_log_ge_one_point_six {t : ℝ} (ht0 : 0 < t) (ht : t ≤ 0.075) :
    1.6 ≤ Real.sqrt (-Real.log t) := by
  have hlog : Real.log t ≤ Real.log 0.075 :=
    Real.strictMonoOn_log.monotoneOn ht0 (by norm_num) ht
  have h1 : (2.56 : ℝ) ≤ -Real.log t := by linarith [log_0075_lt]
  have h2 : Real.sqrt 2.56 ≤ Real.sqrt (-Real.log t) := Real.sqrt_le_sqrt h1
  have h3 : Real.sqrt (2.56 : ℝ) = 1.6 := by
    have he : (2.56 : ℝ) = 1.6 ^ 2 := by norm_num
    rw [he, Real.sqrt_sq (by norm_num)]
  rw [h3] at h2
  exact h2

/-- In the tail (`|q| ≥ 0.425`) the radius is at least `1.6`. -/
theorem tailR_ge_of_abs {p : ℝ} (hp0 : 0 < p) (hp1 : p < 1)
    (h : 0.425 ≤ |ppnd16Q p|) : 1.6 ≤ ppnd16R p := by
  rcases le_total p (1 / 2) with hp | hp
  · have hq : ppnd16Q p ≤ 0 := by unfold ppnd16Q; linarith
    have hp075 : p ≤ 0.075 := by
      rw [abs_of_nonpos hq] at h
      unfold ppnd16Q at h
      linarith
    have hq' : ppnd16Q p < 0 := by
      by_contra hcon
      push Not at hcon
      rw [abs_of_nonpos hq] at h
      unfold ppnd16Q at h hcon
      linarith
    unfold ppnd16R
    rw [ite_eq_left hq']
    exact sqrt_neg_log_ge_one_point_six hp0 hp075
  · have hq : 0 ≤ ppnd16Q p := by unfold ppnd16Q; linarith
    have hp075 : 1 - p ≤ 0.075 := by
      rw [abs_of_nonneg hq] at h
      unfold ppnd16Q at h
      linarith
    have hq' : ¬ ppnd16Q p < 0 := not_lt.mpr hq
    unfold ppnd16R
    rw [ite_eq_right hq']
    exact sqrt_neg_log_ge_one_point_six (by linarith) hp075

/-- In the lower tail the radius is strictly decreasing in `p`: deeper
in the tail, larger `r`. -/
theorem ppnd16R_strictAntiOn_lower {a b : ℝ} (ha : 0 < a) (hab : a < b) (hb : b < 1 / 2) :
    ppnd16R b < ppnd16R a := by
  have hqa : ppnd16Q a < 0 := by unfold ppnd16Q; linarith
  have hqb : ppnd16Q b < 0 := by unfold ppnd16Q; linarith
  unfold ppnd16R
  rw [ite_eq_left hqa, ite_eq_left hqb]
  apply Real.sqrt_lt_sqrt _ _
  · have hlogb : Real.log b ≤ 0 :=
      Real.log_nonpos (le_of_lt (lt_trans ha hab)) (by linarith)
    linarith
  · have hlog : Real.log a < Real.log b := Real.log_lt_log ha hab
    linarith

/-- In the upper tail the radius is strictly increasing in `p`, by
symmetry with the lower tail. -/
theorem ppnd16R_strictMonoOn_upper {a b : ℝ} (ha : 1 / 2 < a) (hab : a < b) (hb : b < 1) :
    ppnd16R a < ppnd16R b := by
  have h1 : ppnd16R a = ppnd16R (1 - (1 - a)) := by rw [sub_sub_cancel]
  have h2 : ppnd16R b = ppnd16R (1 - (1 - b)) := by rw [sub_sub_cancel]
  rw [h1, h2, ppnd16R_one_sub (1 - a), ppnd16R_one_sub (1 - b)]
  apply ppnd16R_strictAntiOn_lower (by linarith) (by linarith) (by linarith)

/-- A positive factor does not change the sign of a product. -/
theorem pos_mul_pos_iff {a b : ℝ} (hb : 0 < b) : 0 < a * b ↔ 0 < a :=
  ⟨fun h => pos_of_mul_pos_left h (le_of_lt hb), fun h => mul_pos h hb⟩

/-- The approximation has the sign of `p - 1/2`. -/
theorem ppnd16_pos_iff {p : ℝ} (hp0 : 0 < p) (hp1 : p < 1) :
    0 < ppnd16 p ↔ 1 / 2 < p := by
  by_cases hc : |ppnd16Q p| < 0.425
  · rw [ppnd16_central hc]
    unfold ppnd16Central
    have hr : (0 : ℝ) ≤ 0.180625 - ppnd16Q p ^ 2 := by
      have hq : ppnd16Q p ^ 2 ≤ 0.425 ^ 2 := by
        have habs := abs_le.mp (le_of_lt hc)
        exact sq_le_sq' habs.1 habs.2
      norm_num at hq ⊢
      linarith
    have hP : 0 < hornerEval ppnd16CoeffsP (0.180625 - ppnd16Q p ^ 2) :=
      hornerEval_ppnd16CoeffsP_pos hr
    have hQ : 0 < hornerEval ppnd16CoeffsQ (0.180625 - ppnd16Q p ^ 2) :=
      hornerEval_ppnd16CoeffsQ_pos hr
    have hPQ : 0 < hornerEval ppnd16CoeffsP (0.180625 - ppnd16Q p ^ 2) /
        hornerEval ppnd16CoeffsQ (0.180625 - ppnd16Q p ^ 2) := div_pos hP hQ
    rw [mul_div_assoc, pos_mul_pos_iff hPQ]
    unfold ppnd16Q
    constructor <;> intro h <;> linarith
  · have hR : 1.6 ≤ ppnd16R p := tailR_ge_of_abs hp0 hp1 (not_lt.mp hc)
    have hsign : 0 < ppnd16Sign p ↔ 1 / 2 < p := by
      unfold ppnd16Sign
      by_cases hq : ppnd16Q p < 0
      · rw [ite_eq_left hq]
        constructor
        · intro h; norm_num at h
        · intro h; unfold ppnd16Q at hq; linarith
      · rw [ite_eq_right hq]
        constructor
        · intro _
          have habs : 0.425 ≤ |ppnd16Q p| := not_lt.mp hc
          rw [abs_of_nonneg (not_lt.mp hq)] at habs
          unfold ppnd16Q at habs
          linarith
        · intro _; norm_num
    by_cases hr : ppnd16R p < 5
    · rw [ppnd16_near hc hr]
      unfold ppnd16Near
      have hP : 0 < hornerEval ppnd16CoeffsP2 (ppnd16R p - 1.6) :=
        hornerEval_ppnd16CoeffsP2_pos (by linarith)
      have hQ : 0 < hornerEval ppnd16CoeffsQ2 (ppnd16R p - 1.6) :=
        hornerEval_ppnd16CoeffsQ2_pos (by linarith)
      have hPQ : 0 < hornerEval ppnd16CoeffsP2 (ppnd16R p - 1.6) /
          hornerEval ppnd16CoeffsQ2 (ppnd16R p - 1.6) := div_pos hP hQ
      rw [mul_div_assoc, pos_mul_pos_iff hPQ]
      exact hsign
    · rw [ppnd16_far hc hr]
      unfold ppnd16Far
      have hP : 0 < hornerEval ppnd16CoeffsP3 (ppnd16R p - 5) :=
        hornerEval_ppnd16CoeffsP3_pos (by linarith)
      have hQ : 0 < hornerEval ppnd16CoeffsQ3 (ppnd16R p - 5) :=
        hornerEval_ppnd16CoeffsQ3_pos (by linarith)
      have hPQ : 0 < hornerEval ppnd16CoeffsP3 (ppnd16R p - 5) /
          hornerEval ppnd16CoeffsQ3 (ppnd16R p - 5) := div_pos hP hQ
      rw [mul_div_assoc, pos_mul_pos_iff hPQ]
      exact hsign

/-- The forward-map residual: `Φ(ppnd16 p) - p`. The approximation-error
bound is a bound on this residual, converted to a quantile error by
`quantile_error_of_residual` below. -/
noncomputable def ppnd16Residual (p : ℝ) : ℝ := normalCDF (ppnd16 p) - p

/-- The CDF difference over an interval is the integral of the density
over that interval. -/
theorem normalCDF_sub_eq_intervalIntegral {a b : ℝ} (hab : a ≤ b) :
    normalCDF b - normalCDF a = ∫ t in a..b, gaussianPDFReal 0 1 t := by
  have h1 : (gaussianReal 0 1) (Set.Ioc a b) =
      ENNReal.ofReal (normalCDF b - normalCDF a) := by
    have h := StieltjesFunction.measure_Ioc (f := ProbabilityTheory.cdf (gaussianReal 0 1)) a b
    rw [ProbabilityTheory.measure_cdf] at h
    exact h
  have h2 : (gaussianReal 0 1) (Set.Ioc a b) =
      ENNReal.ofReal (∫ t in Set.Ioc a b, gaussianPDFReal 0 1 t) :=
    gaussianReal_apply_eq_integral 0 (by norm_num : (1 : NNReal) ≠ 0) (Set.Ioc a b)
  have h3 : normalCDF b - normalCDF a = ∫ t in Set.Ioc a b, gaussianPDFReal 0 1 t := by
    have hAB : ENNReal.ofReal (normalCDF b - normalCDF a) =
        ENNReal.ofReal (∫ t in Set.Ioc a b, gaussianPDFReal 0 1 t) := h1.symm.trans h2
    have hA0 : 0 ≤ normalCDF b - normalCDF a := by
      have hmono := strictMono_normalCDF.monotone hab
      linarith
    have hB0 : 0 ≤ ∫ t in Set.Ioc a b, gaussianPDFReal 0 1 t := by
      apply MeasureTheory.integral_nonneg_of_ae
      filter_upwards with t
      exact gaussianPDFReal_nonneg 0 1 t
    have hto := congrArg ENNReal.toReal hAB
    rwa [ENNReal.toReal_ofReal hA0, ENNReal.toReal_ofReal hB0] at hto
  rw [h3, intervalIntegral.integral_of_le hab]

/-- The conversion lemma (the tractable half of the AS 241 bound): if
the forward-map residual at `x` is at most `δ`, and the density is at
least `m > 0` on the whole interval between `x` and the true quantile,
then `x` is within `δ / m` of the true quantile. The density lower
bound is a hypothesis here; supplying it for a concrete interval is
part of the remaining residual-bound work. -/
theorem quantile_error_of_residual {p x δ m : ℝ} (hp : p ∈ Set.Ioo (0 : ℝ) 1)
    (hm : 0 < m) (hres : |normalCDF x - p| ≤ δ)
    (hden : ∀ ξ ∈ Set.uIcc x (normalQuantile p), m ≤ gaussianPDFReal 0 1 ξ) :
    |x - normalQuantile p| ≤ δ / m := by
  have hΦy : normalCDF (normalQuantile p) = p := normalCDF_normalQuantile hp
  have hpdf : Integrable (gaussianPDFReal 0 1) := integrable_gaussianPDFReal 0 1
  rcases le_total x (normalQuantile p) with hle | hle
  · have hdiff : normalCDF (normalQuantile p) - normalCDF x =
        ∫ t in x..(normalQuantile p), gaussianPDFReal 0 1 t :=
      normalCDF_sub_eq_intervalIntegral hle
    have hmono : ∫ _ in x..(normalQuantile p), (m : ℝ) ≤
        ∫ t in x..(normalQuantile p), gaussianPDFReal 0 1 t := by
      apply intervalIntegral.integral_mono_on hle intervalIntegrable_const
        hpdf.intervalIntegrable
      intro ξ hξ
      apply hden ξ
      rw [Set.uIcc_of_le hle]
      exact hξ
    have hconst : ∫ _ in x..(normalQuantile p), (m : ℝ) =
        (normalQuantile p - x) * m := by
      rw [intervalIntegral.integral_const, smul_eq_mul]
    have hle1 : (normalQuantile p - x) * m ≤ p - normalCDF x := by
      have hA : (normalQuantile p - x) * m ≤
          ∫ t in x..(normalQuantile p), gaussianPDFReal 0 1 t := by
        rw [← hconst]; exact hmono
      rw [← hdiff, hΦy] at hA
      exact hA
    have hle2 : p - normalCDF x ≤ δ := by
      have h := le_abs_self (p - normalCDF x)
      rw [abs_sub_comm] at h
      exact le_trans h hres
    have hle3 : (normalQuantile p - x) * m ≤ δ := le_trans hle1 hle2
    rw [abs_sub_comm x (normalQuantile p), abs_of_nonneg (sub_nonneg.mpr hle),
      le_div_iff₀ hm]
    exact hle3
  · have hdiff : normalCDF x - normalCDF (normalQuantile p) =
        ∫ t in (normalQuantile p)..x, gaussianPDFReal 0 1 t :=
      normalCDF_sub_eq_intervalIntegral hle
    have hmono : ∫ _ in (normalQuantile p)..x, (m : ℝ) ≤
        ∫ t in (normalQuantile p)..x, gaussianPDFReal 0 1 t := by
      apply intervalIntegral.integral_mono_on hle intervalIntegrable_const
        hpdf.intervalIntegrable
      intro ξ hξ
      apply hden ξ
      rw [Set.uIcc_of_ge hle]
      exact hξ
    have hconst : ∫ _ in (normalQuantile p)..x, (m : ℝ) =
        (x - normalQuantile p) * m := by
      rw [intervalIntegral.integral_const, smul_eq_mul]
    have hle1 : (x - normalQuantile p) * m ≤ normalCDF x - p := by
      have hA : (x - normalQuantile p) * m ≤
          ∫ t in (normalQuantile p)..x, gaussianPDFReal 0 1 t := by
        rw [← hconst]; exact hmono
      rw [← hdiff, hΦy] at hA
      exact hA
    have hle2 : normalCDF x - p ≤ δ := le_trans (le_abs_self _) hres
    have hle3 : (x - normalQuantile p) * m ≤ δ := le_trans hle1 hle2
    rw [abs_of_nonneg (sub_nonneg.mpr hle), le_div_iff₀ hm]
    exact hle3

end SipkitProofs
