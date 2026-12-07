module

public import Mathlib.LinearAlgebra.Matrix.PosDef
public import Mathlib.LinearAlgebra.Matrix.DotProduct
public import Mathlib.LinearAlgebra.Matrix.Notation
public import Mathlib.Analysis.Real.Sqrt
public import SipkitProofs.Fit

/-!
# Gaussian copula and Cholesky factors

`copula.rs` builds a Gaussian copula from a correlation matrix `Σ` by a
Cholesky factor `L` with `L * Lᵀ = Σ`: with `z` a vector of independent
standard normals, `w = L *ᵥ z` has the target correlation structure, and
the Rust code accepts the semidefinite boundary `ρ = 1`.

## Coverage

* **Proven.** The explicit 2×2 Cholesky factor and its product
  `L * Lᵀ = Σ`; the semidefinite case `ρ = 1`, where the second
  component of `L *ᵥ z` equals the first (`Z₂ = Z₁`); for any `L`,
  `L * Lᵀ` is positive semidefinite, and positive definite when `L`
  is invertible.
* **Stated specification.** General Cholesky *existence*: every
  positive-definite `Σ` has a lower-triangular factor with positive
  diagonal. Mathlib has no Cholesky construction (checked 2026-12-06),
  so existence is not proved here; the Rust `cholesky` is tested
  against known factors instead.
* **Stated specification.** The Gaussian part of the copula: that
  `w = L *ᵥ z` has standard-normal marginals and
  `Corr(wᵢ, wⱼ) = (L * Lᵀ)ᵢⱼ`. The matrix algebra behind it is proven
  here; the probabilistic claim (linear maps preserve Gaussianity,
  `E[z zᵀ] = I`) is the tested specification — it is checked by the
  Rust copula-parity fixture, not by a Lean probability proof.
* **Test-pinned.** The Rust Cholesky accepts semidefinite input
  (`ρ = 1`) and rejects a non-PSD matrix; the pivot tolerance
  (`PIVOT_TOL = 1e-12`) is a numerical parameter, not a theorem.

Lean proves mathematical facts in isolation; it does not verify the
Rust code. The link is the spec above: Rust implements the factor
whose algebra is proven here.
-/


@[expose] public section

namespace SipkitProofs

open Matrix Finset

variable {n : Type*} [Fintype n]

/-- The explicit 2×2 Cholesky factor of `!![1, ρ; ρ, 1]`. -/
noncomputable def chol2 (ρ : ℝ) : Matrix (Fin 2) (Fin 2) ℝ :=
  !![1, 0; ρ, Real.sqrt (1 - ρ ^ 2)]

/-- The 2×2 Cholesky factor multiplies out to the correlation matrix. -/
theorem chol2_mul_transpose {ρ : ℝ} (h : ρ ^ 2 ≤ 1) :
    chol2 ρ * (chol2 ρ)ᵀ = !![1, ρ; ρ, 1] := by
  have h0 : 0 ≤ 1 - ρ ^ 2 := by linarith
  ext i j
  fin_cases i <;> fin_cases j <;>
    simp [chol2, Matrix.mul_apply, Fin.sum_univ_two, Real.mul_self_sqrt h0]; ring

/-- The (0, 1) entry of `L * Lᵀ` is the correlation `ρ`. -/
theorem chol2_corr {ρ : ℝ} (h : ρ ^ 2 ≤ 1) :
    (chol2 ρ * (chol2 ρ)ᵀ) 0 1 = ρ := by
  rw [chol2_mul_transpose h]
  simp

/-- At `ρ = 1` the factor degenerates: both rows are `(1, 0)`. -/
theorem chol2_one : chol2 1 = !![1, 0; 1, 0] := by
  simp [chol2]

/-- The semidefinite boundary: at `ρ = 1` the second component of
`L *ᵥ z` equals the first, i.e. `Z₂ = Z₁` almost surely. -/
theorem chol2_one_mulVec_snd_eq_fst (z : Fin 2 → ℝ) :
    (chol2 1 *ᵥ z) 1 = (chol2 1 *ᵥ z) 0 := by
  rw [chol2_one]
  simp [Matrix.mulVec]

/-- `L * Lᵀ` is symmetric. -/
theorem gram_mul_transpose_symmetric (L : Matrix n n ℝ) :
    (L * Lᵀ).IsSymm := by
  show (L * Lᵀ)ᵀ = L * Lᵀ
  rw [Matrix.transpose_mul, Matrix.transpose_transpose]

/-- `L * Lᵀ` is positive semidefinite for any `L`: the quadratic form
is a sum of squares. -/
theorem gram_mul_transpose_posSemidef (L : Matrix n n ℝ) :
    (L * Lᵀ).PosSemidef := by
  apply Matrix.PosSemidef.of_dotProduct_mulVec_nonneg
  · exact Matrix.isHermitian_iff_isSymm.mpr (gram_mul_transpose_symmetric L)
  · intro v
    simp only [star_trivial]
    have h := dotProduct_gram (Lᵀ) v
    rw [Matrix.transpose_transpose] at h
    rw [h]
    exact Finset.sum_nonneg (fun i _ => sq_nonneg _)

/-- `L * Lᵀ` is positive definite when `L` is invertible: the quadratic
form is a sum of squares, and `Lᵀ *ᵥ v` is nonzero for `v ≠ 0`. -/
theorem gram_mul_transpose_posDef (L : Matrix n n ℝ) [DecidableEq n]
    [Invertible L] : (L * Lᵀ).PosDef := by
  apply Matrix.PosDef.of_dotProduct_mulVec_pos
  · exact Matrix.isHermitian_iff_isSymm.mpr (gram_mul_transpose_symmetric L)
  · intro v hv
    simp only [star_trivial]
    have h := dotProduct_gram (Lᵀ) v
    rw [Matrix.transpose_transpose] at h
    rw [h]
    have hne : Lᵀ *ᵥ v ≠ 0 := by
      intro h0
      apply hv
      have h1 : v = ⅟(Lᵀ) *ᵥ (Lᵀ *ᵥ v) := by
        rw [Matrix.mulVec_mulVec, invOf_mul_self, Matrix.one_mulVec]
      rw [h1, h0, Matrix.mulVec_zero]
    apply Finset.sum_pos'
    · intro i _
      exact sq_nonneg _
    · obtain ⟨i, hi⟩ : ∃ i, (Lᵀ *ᵥ v) i ≠ 0 := by
        by_contra hcon
        push Not at hcon
        exact hne (funext hcon)
      exact ⟨i, Finset.mem_univ i, sq_pos_of_ne_zero hi⟩

end SipkitProofs
