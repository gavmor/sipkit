module

public import Mathlib.LinearAlgebra.Matrix.DotProduct
public import Mathlib.LinearAlgebra.Matrix.PosDef
public import Mathlib.LinearAlgebra.Matrix.Symmetric
public import Mathlib.LinearAlgebra.Matrix.Invertible

/-!
# Least squares and the normal equations

`fit.rs` fits a Metalog to quantile points by linear least squares on the
metalog basis: with design matrix `X` (rows `basis_row y`) and targets `t`,
it solves the normal equations `XᵀX a = Xᵀt` by Cholesky.

## Proven in this module

- `leastSquares_minimizer_iff`: `a` minimizes the least-squares objective
  `Q a = ∑ i, (X *ᵥ a - t) i ^ 2` if and only if it satisfies the normal
  equations `Xᵀ *ᵥ (X *ᵥ a - t) = 0`.
- `leastSquares_minimizer_unique`: when `Xᵀ * X` is invertible (full column
  rank), the minimizer is unique.
- `gram_symmetric` / `gram_posSemidef`: `Xᵀ * X` is symmetric and positive
  semidefinite for every `X` — which is why the Cholesky solve in `fit.rs`
  can only fail on a singular design, never on a non-PSD matrix.
- `gram_posDef_iff`: `Xᵀ * X` is positive definite iff `X` has full column
  rank (injective `mulVec`).

## Stated specification (tested, not proven here)

- The Rust fit solves the normal equations by Cholesky (`fit.rs`,
  `solve_cholesky`). The factor exists because `Xᵀ * X` is positive
  semidefinite — see `Copula.lean` for the factorisation itself.
- The smoothing behaviour of the fit (fitted values vs stated points,
  the Sudan 3-term monotone / 4- and 5-term non-monotone pins) is a Rust
  test property (`fit.rs` tests), not a theorem.

## Test-pinned

- Interpolation in the square case, the Sudan fit behaviour, singular-design
  errors (`fit.rs` tests).
-/


@[expose] public section

namespace SipkitProofs

open Matrix Finset

variable {m k : Type*} [Fintype m] [Fintype k] [DecidableEq m] [DecidableEq k]

/-- Least-squares objective for design `X` and targets `t`: the sum of
squared residuals `∑ i, (X *ᵥ a - t) i ^ 2`. -/
noncomputable def leastSquaresObj (X : Matrix m k ℝ) (t : m → ℝ) (a : k → ℝ) : ℝ :=
  ∑ i, (X *ᵥ a - t) i ^ 2

omit [DecidableEq m] [DecidableEq k] in
/-- Dot product against a matrix-vector product, moved across the transpose:
`(A *ᵥ d) ⬝ᵥ r = d ⬝ᵥ (Aᵀ *ᵥ r)`. -/
lemma dotProduct_mulVec_transpose (A : Matrix m k ℝ) (d : k → ℝ) (r : m → ℝ) :
    (A *ᵥ d) ⬝ᵥ r = d ⬝ᵥ (Aᵀ *ᵥ r) := by
  rw [dotProduct_comm, dotProduct_mulVec, ← Matrix.mulVec_transpose,
    dotProduct_comm]

omit [DecidableEq m] [DecidableEq k] in
/-- The Gram quadratic form is a sum of squares: `v ⬝ᵥ (XᵀX) *ᵥ v = ‖X *ᵥ v‖²`. -/
lemma dotProduct_gram (X : Matrix m k ℝ) (v : k → ℝ) :
    v ⬝ᵥ (Xᵀ * X) *ᵥ v = ∑ i, (X *ᵥ v) i ^ 2 := by
  rw [← Matrix.mulVec_mulVec, ← dotProduct_mulVec_transpose]
  simp [dotProduct, pow_two]

omit [DecidableEq m] in
/-- Dot product against a negated scaled vector. -/
lemma dotProduct_neg_smul (x y : m → ℝ) (c : ℝ) :
    (-(c • x)) ⬝ᵥ y = -(c * (x ⬝ᵥ y)) := by
  show ∑ i, (-(c • x)) i * y i = -(c * ∑ i, x i * y i)
  simp only [Pi.neg_apply, Pi.smul_apply, smul_eq_mul]
  rw [Finset.mul_sum, ← Finset.sum_neg_distrib]
  apply Finset.sum_congr rfl
  intro i _
  ring

omit [DecidableEq m] [DecidableEq k] in
/-- The expansion identity: moving from `a` to `b` changes the objective by
a squared term plus twice the cross term against the residual at `a`. -/
theorem leastSquaresObj_sub (X : Matrix m k ℝ) (t : m → ℝ) (a b : k → ℝ) :
    leastSquaresObj X t b - leastSquaresObj X t a =
      ∑ i, (X *ᵥ (b - a)) i ^ 2
        + 2 * ((X *ᵥ (b - a)) ⬝ᵥ (X *ᵥ a - t)) := by
  have h : ∀ i, (X *ᵥ b - t) i = (X *ᵥ (b - a)) i + (X *ᵥ a - t) i := by
    intro i
    have hX : X *ᵥ (b - a) + X *ᵥ a = X *ᵥ b := by
      rw [← Matrix.mulVec_add, sub_add_cancel]
    rw [← hX]
    simp only [Pi.sub_apply, Pi.add_apply]
    ring
  unfold leastSquaresObj
  rw [← Finset.sum_sub_distrib]
  simp only [h]
  have hexp : ∀ i, ((X *ᵥ (b - a)) i + (X *ᵥ a - t) i) ^ 2 - (X *ᵥ a - t) i ^ 2
      = (X *ᵥ (b - a)) i ^ 2 + 2 * ((X *ᵥ (b - a)) i * (X *ᵥ a - t) i) := by
    intro i
    ring
  simp only [hexp]
  rw [Finset.sum_add_distrib]
  show ∑ i, (X *ᵥ (b - a)) i ^ 2 + ∑ i, 2 * ((X *ᵥ (b - a)) i * (X *ᵥ a - t) i)
      = ∑ i, (X *ᵥ (b - a)) i ^ 2 + 2 * ((X *ᵥ (b - a)) ⬝ᵥ (X *ᵥ a - t))
  congr 1
  show ∑ i, 2 * ((X *ᵥ (b - a)) i * (X *ᵥ a - t) i)
      = 2 * ∑ i, (X *ᵥ (b - a)) i * (X *ᵥ a - t) i
  rw [Finset.mul_sum]

omit [DecidableEq m] [DecidableEq k] in
/-- The cross term vanishes exactly when the normal equations hold: moving
along any direction changes the objective by the squared term alone. -/
theorem leastSquaresObj_sub_of_normalEq (X : Matrix m k ℝ) (t : m → ℝ) (a b : k → ℝ)
    (h : Xᵀ *ᵥ (X *ᵥ a - t) = 0) :
    leastSquaresObj X t b - leastSquaresObj X t a = ∑ i, (X *ᵥ (b - a)) i ^ 2 := by
  rw [leastSquaresObj_sub]
  have hcross : (X *ᵥ (b - a)) ⬝ᵥ (X *ᵥ a - t) = 0 := by
    rw [dotProduct_mulVec_transpose, h]
    simp [dotProduct]
  rw [hcross]
  simp

omit [DecidableEq m] [DecidableEq k] in
/-- `a` minimizes the least-squares objective if and only if it satisfies
the normal equations. -/
theorem leastSquares_minimizer_iff (X : Matrix m k ℝ) (t : m → ℝ) (a : k → ℝ) :
    (∀ b, leastSquaresObj X t a ≤ leastSquaresObj X t b) ↔
      Xᵀ *ᵥ (X *ᵥ a - t) = 0 := by
  constructor
  · intro hmin
    by_contra hne
    -- `d = Xᵀ *ᵥ r` is nonzero, and `(X *ᵥ d) ⬝ᵥ r = ‖d‖² > 0`.
    set r := X *ᵥ a - t with hr
    set d := Xᵀ *ᵥ r with hd
    have hdne : d ≠ 0 := hne
    have hpos : 0 < d ⬝ᵥ d := by
      have hsum : 0 < ∑ i, d i ^ 2 := by
        apply Finset.sum_pos'
        · intro i _
          exact sq_nonneg _
        · obtain ⟨i, hi⟩ : ∃ i, d i ≠ 0 := by
            by_contra hcon
            push Not at hcon
            exact hdne (funext hcon)
          exact ⟨i, Finset.mem_univ i, sq_pos_of_ne_zero hi⟩
      have h2 : d ⬝ᵥ d = ∑ i, d i ^ 2 := by
        simp [dotProduct, pow_two]
      rw [h2]
      exact hsum
    have hcross : (X *ᵥ d) ⬝ᵥ r = d ⬝ᵥ d := by
      rw [dotProduct_mulVec_transpose]
    -- Move from `a` by `ε d` with `ε = ‖d‖² / (‖X d‖² + 1)`: the objective
    -- strictly decreases, contradicting minimality.
    set s := ∑ i, (X *ᵥ d) i ^ 2 with hs
    set c := d ⬝ᵥ d with hc
    have hs0 : 0 ≤ s := Finset.sum_nonneg (fun i _ => sq_nonneg _)
    set ε := c / (s + 1) with hε
    have hεpos : 0 < ε := by
      rw [hε]
      exact div_pos hpos (by linarith)
    have hstep := leastSquaresObj_sub X t a (a - ε • d)
    have hsub : (a - ε • d) - a = -(ε • d) := by
      ext i
      simp
    rw [hsub] at hstep
    have hmul : X *ᵥ (-(ε • d)) = -(ε • (X *ᵥ d)) := by
      rw [Matrix.mulVec_neg, Matrix.mulVec_smul]
    rw [hmul] at hstep
    have hsq : ∑ i, (-(ε • (X *ᵥ d))) i ^ 2 = ε ^ 2 * s := by
      simp only [Pi.neg_apply, Pi.smul_apply, smul_eq_mul, neg_sq]
      rw [Finset.mul_sum]
      apply Finset.sum_congr rfl
      intro i _
      ring
    have hcr : (-(ε • (X *ᵥ d))) ⬝ᵥ r = -(ε * c) := by
      rw [dotProduct_neg_smul, hcross]
    rw [hsq, hcr] at hstep
    have hlt : ε ^ 2 * s + 2 * (-(ε * c)) < 0 := by
      have h1 : ε * (s + 1) = c := by
        rw [hε]
        exact div_mul_cancel₀ c (ne_of_gt (by linarith : (0 : ℝ) < s + 1))
      have h3 : ε * s < 2 * c := by nlinarith [h1, hεpos, hs0, hpos]
      have h2 : ε ^ 2 * s < 2 * (ε * c) := by
        calc ε ^ 2 * s = ε * (ε * s) := by ring
          _ < ε * (2 * c) := mul_lt_mul_of_pos_left h3 hεpos
          _ = 2 * (ε * c) := by ring
      linarith
    have hle := hmin (a - ε • d)
    linarith [hstep, hlt]
  · intro h b
    have hsub := leastSquaresObj_sub_of_normalEq X t a b h
    have hnonneg : 0 ≤ ∑ i, (X *ᵥ (b - a)) i ^ 2 :=
      Finset.sum_nonneg (fun i _ => sq_nonneg _)
    linarith

omit [Fintype k] [DecidableEq m] [DecidableEq k] in
/-- `Xᵀ * X` is symmetric. -/
theorem gram_symmetric (X : Matrix m k ℝ) : (Xᵀ * X).IsSymm := by
  show (Xᵀ * X)ᵀ = Xᵀ * X
  rw [Matrix.transpose_mul, Matrix.transpose_transpose]

omit [DecidableEq m] [DecidableEq k] in
/-- `Xᵀ * X` is positive semidefinite: `v ⬝ᵥ (XᵀX) *ᵥ v = ‖X *ᵥ v‖² ≥ 0`. -/
theorem gram_posSemidef (X : Matrix m k ℝ) : (Xᵀ * X).PosSemidef := by
  apply Matrix.PosSemidef.of_dotProduct_mulVec_nonneg
  · exact Matrix.isHermitian_iff_isSymm.mpr (gram_symmetric X)
  · intro x
    simp only [star_trivial]
    rw [dotProduct_gram]
    exact Finset.sum_nonneg (fun i _ => sq_nonneg _)

omit [DecidableEq m] [DecidableEq k] in
/-- `Xᵀ * X` is positive definite iff `X` has full column rank. -/
theorem gram_posDef_iff (X : Matrix m k ℝ) :
    (Xᵀ * X).PosDef ↔ Function.Injective X.mulVec := by
  constructor
  · intro hpd u v huv
    by_contra hne
    have hsub : X *ᵥ (u - v) = 0 := by
      rw [Matrix.mulVec_sub, huv, sub_self]
    have hne' : u - v ≠ 0 := sub_ne_zero.mpr hne
    have hpos := hpd.dotProduct_mulVec_pos hne'
    simp only [star_trivial] at hpos
    rw [dotProduct_gram, hsub] at hpos
    simp at hpos
  · intro hinj
    apply Matrix.PosDef.of_dotProduct_mulVec_pos
    · exact Matrix.isHermitian_iff_isSymm.mpr (gram_symmetric X)
    · intro v hv
      simp only [star_trivial]
      rw [dotProduct_gram]
      have hne : X *ᵥ v ≠ 0 := by
        intro hzero
        apply hv
        have hxv : X *ᵥ v = X *ᵥ 0 := by rw [hzero, Matrix.mulVec_zero]
        exact hinj hxv
      apply Finset.sum_pos'
      · intro i _
        exact sq_nonneg _
      · obtain ⟨i, hi⟩ : ∃ i, (X *ᵥ v) i ≠ 0 := by
          by_contra hcon
          push Not at hcon
          exact hne (funext hcon)
        exact ⟨i, Finset.mem_univ i, sq_pos_of_ne_zero hi⟩

omit [DecidableEq m] in
/-- When `Xᵀ * X` is invertible, the least-squares minimizer is unique:
two minimizers both satisfy the normal equations, and their difference
lies in the kernel of `Xᵀ * X`. -/
theorem leastSquares_minimizer_unique (X : Matrix m k ℝ) (t : m → ℝ)
    (hinv : Invertible (Xᵀ * X)) {a b : k → ℝ}
    (ha : ∀ c, leastSquaresObj X t a ≤ leastSquaresObj X t c)
    (hb : ∀ c, leastSquaresObj X t b ≤ leastSquaresObj X t c) :
    a = b := by
  have hna := (leastSquares_minimizer_iff X t a).mp ha
  have hnb := (leastSquares_minimizer_iff X t b).mp hb
  have hdiff : (Xᵀ * X) *ᵥ (a - b) = 0 := by
    have h1 : Xᵀ *ᵥ (X *ᵥ a - t) - Xᵀ *ᵥ (X *ᵥ b - t) = 0 := by
      rw [hna, hnb, sub_self]
    have hsub : (X *ᵥ a - t) - (X *ᵥ b - t) = X *ᵥ a - X *ᵥ b := by abel
    have h2 : Xᵀ *ᵥ (X *ᵥ a - t) - Xᵀ *ᵥ (X *ᵥ b - t)
        = (Xᵀ * X) *ᵥ (a - b) := by
      rw [← Matrix.mulVec_sub, hsub, ← Matrix.mulVec_sub, Matrix.mulVec_mulVec]
    rw [h2] at h1
    exact h1
  have hker : a - b = 0 := by
    have h0 : hinv.invOf *ᵥ ((Xᵀ * X) *ᵥ (a - b)) = 0 := by
      rw [hdiff, Matrix.mulVec_zero]
    rw [Matrix.mulVec_mulVec, hinv.invOf_mul_self, Matrix.one_mulVec] at h0
    exact h0
  exact sub_eq_zero.mp hker

end SipkitProofs
