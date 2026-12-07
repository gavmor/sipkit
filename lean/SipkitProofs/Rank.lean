module

public import Mathlib.Algebra.Order.BigOperators.Ring.Finset
public import Mathlib.Analysis.SpecialFunctions.Trigonometric.Inverse

/-!
# Rank correlation (Spearman)

`rank.rs` computes Spearman rank correlation as the Pearson correlation of
average ranks (ties share the average of the ranks they span). It is a
diagnostic for a Gaussian-copula SLURP: the copula fixes the rank
correlation, while Pearson is attenuated by skewed marginals.

## Proven in this module

- `pearson_mem_Icc`: Pearson correlation lies in `[-1, 1]` (Cauchy–Schwarz).
- `avgRank_sum`: the average ranks sum to `n * (n + 1) / 2`, hence their mean
  is `(n + 1) / 2` — the same mean as the no-tie ranks `1, …, n`.
- `avgRank_eq_of_eq` / `avgRank_lt_of_lt`: tied values share ranks; a
  strictly smaller value has a strictly smaller rank.
- `spearman_mem_Icc`: Spearman lies in `[-1, 1]` whenever it is defined
  (non-constant inputs).
- `spearman_eq_one_iff` / `spearman_eq_neg_one_iff` (no ties): Spearman is
  `1` iff the two rank vectors agree (perfectly monotone increasing), and
  `-1` iff they sum to `n + 1` pointwise (perfectly reversed).
- `gaussianImpliedSpearman`: the specification value, see below.

## Stated specification (tested, not proven here)

- The Gaussian-copula identity `Spearman = (6/π)·asin(ρ/2)` is a genuine
  theorem, deferred as a scoping choice, not because it is unprovable: it
  needs bivariate-normal orthant probabilities, which Mathlib does not have
  in ready form. It is stated as the value `gaussianImpliedSpearman ρ`
  that the Rust acceptance test checks the recomputed Spearman against
  (ρ = 0.5 → ≈ 0.4826, tolerance ±0.05, `rank.rs` test
  `gaussian_copula_pair_matches_implied_spearman`).
- The diagnostic-not-proof limit: Spearman cannot show row alignment or
  that two SIPs came from the same run (`rank.rs` docs).

## Test-pinned

- Ties take average ranks (hand-computed `4.5 / √(4.5 · 5.0)`), perfect
  `+1` / `-1` cases, matrix symmetry and unit diagonal, the error cases
  for unequal-length and constant inputs (`rank.rs` tests).
-/


@[expose] public section

namespace SipkitProofs

open Finset

variable {n : ℕ}

/-- Mean of a finite sample. -/
noncomputable def mean (x : Fin n → ℝ) : ℝ := (∑ i, x i) / n

/-- Pearson correlation of two finite samples, as a ratio of the covariance
to the product of the standard deviations. It is a junk value (`0 / 0 = 0`
in Lean) when either sample is constant; the theorems below carry the
non-degeneracy as hypotheses, matching the typed errors in `rank.rs`. -/
noncomputable def pearson (x y : Fin n → ℝ) : ℝ :=
  (∑ i, (x i - mean x) * (y i - mean y)) /
    Real.sqrt ((∑ i, (x i - mean x) ^ 2) * (∑ i, (y i - mean y) ^ 2))

/-- The Spearman value a Gaussian copula with Pearson correlation `ρ`
implies: `(6/π)·asin(ρ/2)`. Specification only — see the module header. -/
noncomputable def gaussianImpliedSpearman (ρ : ℝ) : ℝ :=
  6 / Real.pi * Real.arcsin (ρ / 2)

/-- Pearson correlation lies in `[-1, 1]` whenever both samples vary. -/
theorem pearson_mem_Icc {x y : Fin n → ℝ}
    (hx : 0 < ∑ i, (x i - mean x) ^ 2) (hy : 0 < ∑ i, (y i - mean y) ^ 2) :
    |pearson x y| ≤ 1 := by
  have hcs := Finset.sum_mul_sq_le_sq_mul_sq Finset.univ
    (fun i => x i - mean x) (fun i => y i - mean y)
  have hden : 0 < Real.sqrt ((∑ i, (x i - mean x) ^ 2) * (∑ i, (y i - mean y) ^ 2)) :=
    Real.sqrt_pos.mpr (mul_pos hx hy)
  rw [pearson, abs_div, abs_of_pos hden, div_le_one hden]
  rw [← Real.sqrt_sq_eq_abs]
  apply Real.sqrt_le_sqrt
  exact hcs

/-- Average rank of `x i`: `1` plus the count of strictly smaller values,
plus half the count of tied values beyond the first — i.e. the average of
the ranks the tied group spans. Written with `≤` counts so the sum lemma
below is a clean double count:
`rank i = (#{j : x j < x i} + #{j : x j ≤ x i} + 1) / 2`. -/
noncomputable def avgRank (x : Fin n → ℝ) (i : Fin n) : ℝ :=
  (((Finset.univ.filter (fun j => x j < x i)).card
      + (Finset.univ.filter (fun j => x j ≤ x i)).card + 1 : ℕ) : ℝ) / 2

/-- Tied values share ranks. -/
theorem avgRank_eq_of_eq {x : Fin n → ℝ} {i j : Fin n} (h : x i = x j) :
    avgRank x i = avgRank x j := by
  unfold avgRank
  rw [h]

/-- A strictly smaller value has a strictly smaller rank. -/
theorem avgRank_lt_of_lt {x : Fin n → ℝ} {i j : Fin n} (h : x i < x j) :
    avgRank x i < avgRank x j := by
  unfold avgRank
  have hlt : (Finset.univ.filter (fun k => x k < x i)).card
      < (Finset.univ.filter (fun k => x k < x j)).card := by
    refine Finset.card_lt_card ⟨?_, ?_⟩
    · intro k hk
      simp only [Finset.mem_filter, Finset.mem_univ, true_and] at hk ⊢
      exact lt_trans hk h
    · intro hsub
      have hmem : i ∈ Finset.univ.filter (fun k => x k < x j) := by
        simp only [Finset.mem_filter, Finset.mem_univ, true_and]
        exact h
      have hcontra := hsub hmem
      simp only [Finset.mem_filter, Finset.mem_univ, true_and] at hcontra
      exact lt_irrefl _ hcontra
  have hle : (Finset.univ.filter (fun k => x k ≤ x i)).card
      ≤ (Finset.univ.filter (fun k => x k ≤ x j)).card := by
    apply Finset.card_le_card
    intro k hk
    simp only [Finset.mem_filter, Finset.mem_univ, true_and] at hk ⊢
    exact le_trans hk h.le
  have h1 : ((Finset.univ.filter (fun k => x k < x i)).card : ℝ)
      < ((Finset.univ.filter (fun k => x k < x j)).card : ℝ) := by
    exact_mod_cast hlt
  have h2 : ((Finset.univ.filter (fun k => x k ≤ x i)).card : ℝ)
      ≤ ((Finset.univ.filter (fun k => x k ≤ x j)).card : ℝ) := by
    exact_mod_cast hle
  have h3 : ((((Finset.univ.filter (fun k => x k < x i)).card
      + (Finset.univ.filter (fun k => x k ≤ x i)).card + 1 : ℕ) : ℝ))
      < ((((Finset.univ.filter (fun k => x k < x j)).card
      + (Finset.univ.filter (fun k => x k ≤ x j)).card + 1 : ℕ) : ℝ)) := by
    push_cast
    linarith
  linarith

/-- A filter's cardinality as a sum of indicators, over any finite type. -/
lemma card_filter_eq_sum_ite {α : Type*} [Fintype α] (P : α → Prop)
    [DecidablePred P] :
    ((Finset.univ.filter P).card : ℝ) = ∑ j, if P j then (1 : ℝ) else 0 :=
  (Finset.sum_boole P Finset.univ).symm

/-- The average ranks sum to `n * (n + 1) / 2`. The proof is a double count:
twice the rank sum is the number of pairs `(i, j)` with `x j < x i` plus
the number with `x j ≤ x i`, plus `n`; the two pair counts sum to `n²`,
because the `>` pairs are the `<` pairs with coordinates swapped. -/
theorem avgRank_sum (x : Fin n → ℝ) :
    ∑ i, avgRank x i = n * (n + 1) / 2 := by
  have hpair : (∑ i, ((Finset.univ.filter (fun j => x j < x i)).card : ℝ))
      + (∑ i, ((Finset.univ.filter (fun j => x j ≤ x i)).card : ℝ)) = n ^ 2 := by
    have hlt : (∑ i, ((Finset.univ.filter (fun j => x j < x i)).card : ℝ))
        = (((Finset.univ ×ˢ Finset.univ).filter
            (fun p : Fin n × Fin n => x p.2 < x p.1)).card : ℝ) := by
      rw [(Finset.sum_boole (fun p : Fin n × Fin n => x p.2 < x p.1)
        (Finset.univ ×ˢ Finset.univ)).symm, Finset.sum_product]
      apply Finset.sum_congr rfl
      intro i _
      exact card_filter_eq_sum_ite _
    have hle : (∑ i, ((Finset.univ.filter (fun j => x j ≤ x i)).card : ℝ))
        = (((Finset.univ ×ˢ Finset.univ).filter
            (fun p : Fin n × Fin n => x p.2 ≤ x p.1)).card : ℝ) := by
      rw [(Finset.sum_boole (fun p : Fin n × Fin n => x p.2 ≤ x p.1)
        (Finset.univ ×ˢ Finset.univ)).symm, Finset.sum_product]
      apply Finset.sum_congr rfl
      intro i _
      exact card_filter_eq_sum_ite _
    rw [hlt, hle]
    have hcomp : (((Finset.univ ×ˢ Finset.univ).filter
            (fun p : Fin n × Fin n => x p.2 ≤ x p.1)).card : ℝ)
        + (((Finset.univ ×ˢ Finset.univ).filter
            (fun p : Fin n × Fin n => x p.2 > x p.1)).card : ℝ) = n ^ 2 := by
      have hpart : ((Finset.univ ×ˢ Finset.univ).filter
              (fun p : Fin n × Fin n => x p.2 ≤ x p.1)).card
          + ((Finset.univ ×ˢ Finset.univ).filter
              (fun p : Fin n × Fin n => ¬ x p.2 ≤ x p.1)).card
          = (Finset.univ ×ˢ Finset.univ).card :=
        Finset.card_filter_add_card_filter_not
          (fun p : Fin n × Fin n => x p.2 ≤ x p.1)
      have hneg : (Finset.univ ×ˢ Finset.univ).filter
            (fun p : Fin n × Fin n => ¬ x p.2 ≤ x p.1)
          = (Finset.univ ×ˢ Finset.univ).filter
            (fun p : Fin n × Fin n => x p.2 > x p.1) := by
        apply Finset.filter_congr
        intro p _
        exact not_le
      rw [hneg, Finset.card_product, Finset.card_univ, Fintype.card_fin] at hpart
      have h2 : (((Finset.univ ×ˢ Finset.univ).filter
              (fun p : Fin n × Fin n => x p.2 ≤ x p.1)).card
          + ((Finset.univ ×ˢ Finset.univ).filter
              (fun p : Fin n × Fin n => x p.2 > x p.1)).card : ℕ) = n ^ 2 := by
        rw [hpart, pow_two]
      exact_mod_cast h2
    have hswap : (((Finset.univ ×ˢ Finset.univ).filter
            (fun p : Fin n × Fin n => x p.2 > x p.1)).card : ℝ)
        = (((Finset.univ ×ˢ Finset.univ).filter
            (fun p : Fin n × Fin n => x p.2 < x p.1)).card : ℝ) := by
      congr 1
      apply Finset.card_bij (fun p _ => (p.2, p.1))
      · intro p hp
        simp only [Finset.mem_filter, Finset.mem_product, Finset.mem_univ,
          true_and] at hp ⊢
        exact hp
      · intro p _ q _ hpq
        simp only [Prod.mk.injEq] at hpq
        exact Prod.ext hpq.2 hpq.1
      · intro q hq
        simp only [Finset.mem_filter, Finset.mem_product, Finset.mem_univ,
          true_and] at hq ⊢
        refine ⟨(q.2, q.1), ?_, rfl⟩
        exact hq
    linarith
  have hsum : 2 * (∑ i, avgRank x i)
      = (∑ i, ((Finset.univ.filter (fun j => x j < x i)).card : ℝ))
        + (∑ i, ((Finset.univ.filter (fun j => x j ≤ x i)).card : ℝ)) + n := by
    have hper : ∀ i, 2 * avgRank x i
        = ((Finset.univ.filter (fun j => x j < x i)).card : ℝ)
          + ((Finset.univ.filter (fun j => x j ≤ x i)).card : ℝ) + 1 := by
      intro i
      unfold avgRank
      push_cast
      ring
    have hn1 : (∑ _i : Fin n, (1 : ℝ)) = n := by
      simp [Finset.sum_const, Finset.card_univ, Fintype.card_fin, nsmul_eq_mul]
    rw [Finset.mul_sum, ← hn1, ← Finset.sum_add_distrib, ← Finset.sum_add_distrib]
    apply Finset.sum_congr rfl
    intro i _
    exact hper i
  have hn : (n : ℝ) ^ 2 + n = n * (n + 1) := by ring
  linarith

/-- The mean of the average ranks is `(n + 1) / 2` — the same as the mean of
the no-tie ranks `1, …, n`. -/
theorem mean_avgRank (x : Fin n → ℝ) (hn : (n : ℝ) ≠ 0) :
    mean (avgRank x) = (n + 1) / 2 := by
  unfold mean
  rw [avgRank_sum]
  field_simp

/-- Spearman rank correlation: Pearson correlation of the average ranks. -/
noncomputable def spearman (x y : Fin n → ℝ) : ℝ := pearson (avgRank x) (avgRank y)

/-- The rank variance is positive when the sample is not constant. -/
theorem var_avgRank_pos {x : Fin n → ℝ}
    (h : ∃ i j, x i ≠ x j) :
    0 < ∑ i, (avgRank x i - mean (avgRank x)) ^ 2 := by
  obtain ⟨i, j, hij⟩ := h
  have hne : avgRank x i ≠ avgRank x j := by
    rcases lt_or_gt_of_ne hij with hlt | hgt
    · exact ne_of_lt (avgRank_lt_of_lt hlt)
    · exact ne_of_gt (avgRank_lt_of_lt hgt)
  have hne2 : avgRank x i ≠ mean (avgRank x) ∨ avgRank x j ≠ mean (avgRank x) := by
    by_contra hcon
    push Not at hcon
    rw [hcon.1, hcon.2] at hne
    exact hne rfl
  apply Finset.sum_pos'
  · intro k _
    exact sq_nonneg _
  · rcases hne2 with hne2 | hne2
    · exact ⟨i, Finset.mem_univ i, sq_pos_of_ne_zero (sub_ne_zero.mpr hne2)⟩
    · exact ⟨j, Finset.mem_univ j, sq_pos_of_ne_zero (sub_ne_zero.mpr hne2)⟩

/-- Spearman lies in `[-1, 1]` whenever it is defined. -/
theorem spearman_mem_Icc {x y : Fin n → ℝ}
    (hx : ∃ i j, x i ≠ x j) (hy : ∃ i j, y i ≠ y j) :
    |spearman x y| ≤ 1 :=
  pearson_mem_Icc (var_avgRank_pos hx) (var_avgRank_pos hy)

/-- With no ties, the rank of `x i` is one plus the count of strictly
smaller values. -/
theorem avgRank_eq_succ_count_of_injective {x : Fin n → ℝ}
    (hx : Function.Injective x) (i : Fin n) :
    avgRank x i = ((Finset.univ.filter (fun j => x j < x i)).card : ℝ) + 1 := by
  have hle : (Finset.univ.filter (fun j => x j ≤ x i)).card
      = (Finset.univ.filter (fun j => x j < x i)).card + 1 := by
    have hsub : Finset.univ.filter (fun j => x j ≤ x i)
        = insert i (Finset.univ.filter (fun j => x j < x i)) := by
      ext k
      simp only [Finset.mem_filter, Finset.mem_univ, true_and, Finset.mem_insert]
      constructor
      · intro h
        rcases lt_or_eq_of_le h with hlt | heq
        · exact Or.inr hlt
        · exact Or.inl (hx heq)
      · rintro (rfl | hlt)
        · exact le_refl _
        · exact hlt.le
    rw [hsub, Finset.card_insert_of_notMem]
    simp
  unfold avgRank
  rw [hle]
  push_cast
  ring

/-- The "less-count" of `x i` is below `n` (the index itself is never
counted). -/
lemma count_lt_lt (x : Fin n → ℝ) (i : Fin n) :
    (Finset.univ.filter (fun j => x j < x i)).card < n := by
  have hsub : Finset.univ.filter (fun j => x j < x i) ⊆ Finset.univ.erase i := by
    intro k hk
    simp only [Finset.mem_filter, Finset.mem_univ, true_and] at hk
    rw [Finset.mem_erase]
    exact ⟨fun h => by rw [h] at hk; exact lt_irrefl _ hk, Finset.mem_univ k⟩
  have hle := Finset.card_le_card hsub
  rw [Finset.card_erase_of_mem (Finset.mem_univ i), Finset.card_univ,
    Fintype.card_fin] at hle
  have hn : 0 < n := lt_of_le_of_lt (Nat.zero_le _) i.2
  omega

/-- The less-count, as an element of `Fin n`: for injective `x` it is a
permutation of `0, …, n-1`. -/
noncomputable def countLt (x : Fin n → ℝ) (i : Fin n) : Fin n :=
  ⟨(Finset.univ.filter (fun j => x j < x i)).card, count_lt_lt x i⟩

/-- For injective `x`, the less-count is a bijection. -/
theorem countLt_bijective {x : Fin n → ℝ} (hx : Function.Injective x) :
    Function.Bijective (countLt x) := by
  apply (Fintype.bijective_iff_injective_and_card (countLt x)).mpr
  refine ⟨?_, rfl⟩
  intro i j hij
  by_contra hne
  have hcount : (Finset.univ.filter (fun k => x k < x i)).card
      = (Finset.univ.filter (fun k => x k < x j)).card := congrArg Fin.val hij
  have hxne : x i ≠ x j := fun h => hne (hx h)
  rcases lt_or_gt_of_ne hxne with hlt | hgt
  · have hltcard : (Finset.univ.filter (fun k => x k < x i)).card
        < (Finset.univ.filter (fun k => x k < x j)).card := by
      refine Finset.card_lt_card ⟨?_, ?_⟩
      · intro k hk
        simp only [Finset.mem_filter, Finset.mem_univ, true_and] at hk ⊢
        exact lt_trans hk hlt
      · intro hsub
        have hmem : i ∈ Finset.univ.filter (fun k => x k < x j) := by
          simp only [Finset.mem_filter, Finset.mem_univ, true_and]
          exact hlt
        have hcontra := hsub hmem
        simp only [Finset.mem_filter, Finset.mem_univ, true_and] at hcontra
        exact lt_irrefl _ hcontra
    omega
  · have hgtcard : (Finset.univ.filter (fun k => x k < x j)).card
        < (Finset.univ.filter (fun k => x k < x i)).card := by
      refine Finset.card_lt_card ⟨?_, ?_⟩
      · intro k hk
        simp only [Finset.mem_filter, Finset.mem_univ, true_and] at hk ⊢
        exact lt_trans hk hgt
      · intro hsub
        have hmem : j ∈ Finset.univ.filter (fun k => x k < x i) := by
          simp only [Finset.mem_filter, Finset.mem_univ, true_and]
          exact hgt
        have hcontra := hsub hmem
        simp only [Finset.mem_filter, Finset.mem_univ, true_and] at hcontra
        exact lt_irrefl _ hcontra
    omega

/-- With no ties, the sum of squared centred ranks is the same for both
samples — both rank vectors are permutations of `1, …, n`. -/
theorem sum_sq_centered_avgRank_eq_of_injective {x y : Fin n → ℝ}
    (hx : Function.Injective x) (hy : Function.Injective y) :
    ∑ i, (avgRank x i - mean (avgRank x)) ^ 2
      = ∑ i, (avgRank y i - mean (avgRank y)) ^ 2 := by
  rcases Nat.eq_zero_or_pos n with hn0 | hn0
  · subst hn0
    simp
  · have hnx : (n : ℝ) ≠ 0 := by exact_mod_cast hn0.ne'
    rw [mean_avgRank x hnx, mean_avgRank y hnx]
    have key : ∀ {z : Fin n → ℝ}, Function.Injective z →
        ∑ i, (avgRank z i - (n + 1) / 2) ^ 2
          = ∑ k : Fin n, (((k : ℝ) + 1) - (n + 1) / 2) ^ 2 := by
      intro z hz
      have hcount : ∀ i, avgRank z i
          = ((Finset.univ.filter (fun j => z j < z i)).card : ℝ) + 1 :=
        fun i => avgRank_eq_succ_count_of_injective hz i
      calc ∑ i, (avgRank z i - (n + 1) / 2) ^ 2
          = ∑ i, ((((Finset.univ.filter (fun j => z j < z i)).card : ℝ) + 1)
              - (n + 1) / 2) ^ 2 := by
            apply Finset.sum_congr rfl
            intro i _
            rw [hcount i]
        _ = ∑ k : Fin n, (((k : ℝ) + 1) - (n + 1) / 2) ^ 2 := by
            apply Fintype.sum_bijective (countLt z) (countLt_bijective hz)
            intro i
            show ((((Finset.univ.filter (fun j => z j < z i)).card : ℝ) + 1)
                - (n + 1) / 2) ^ 2
              = ((((countLt z i : Fin n) : ℝ) + 1) - (n + 1) / 2) ^ 2
            congr 2
    rw [key hx, key hy]

/-- Expanding a sum of squared differences. -/
lemma sum_sub_sq (a b : Fin n → ℝ) :
    ∑ i, (a i - b i) ^ 2
      = ∑ i, (a i) ^ 2 + ∑ i, (b i) ^ 2 - 2 * ∑ i, a i * b i := by
  have h : ∀ i, (a i - b i) ^ 2 = (a i) ^ 2 + (b i) ^ 2 - 2 * (a i * b i) := by
    intro i
    ring
  rw [Finset.sum_congr rfl (fun i _ => h i)]
  rw [Finset.sum_sub_distrib, Finset.sum_add_distrib, ← Finset.mul_sum]

/-- With no ties, Spearman is `1` iff the two rank vectors agree. -/
theorem spearman_eq_one_iff {x y : Fin n → ℝ} (hn : 2 ≤ n)
    (hx : Function.Injective x) (hy : Function.Injective y) :
    spearman x y = 1 ↔ avgRank x = avgRank y := by
  have hnx : (n : ℝ) ≠ 0 := by
    have : 0 < n := by omega
    exact_mod_cast this.ne'
  have hmx : mean (avgRank x) = (n + 1) / 2 := mean_avgRank x hnx
  have hmy : mean (avgRank y) = (n + 1) / 2 := mean_avgRank y hnx
  have hne : ∃ i j, x i ≠ x j := by
    exact ⟨⟨0, by omega⟩, ⟨1, by omega⟩, fun h => by
      have : (⟨0, by omega⟩ : Fin n) = ⟨1, by omega⟩ := hx h
      exact absurd (congrArg Fin.val this) (by norm_num)⟩
  have hne' : ∃ i j, y i ≠ y j := by
    exact ⟨⟨0, by omega⟩, ⟨1, by omega⟩, fun h => by
      have : (⟨0, by omega⟩ : Fin n) = ⟨1, by omega⟩ := hy h
      exact absurd (congrArg Fin.val this) (by norm_num)⟩
  have hSx : 0 < ∑ i, (avgRank x i - mean (avgRank x)) ^ 2 := var_avgRank_pos hne
  have hSy : 0 < ∑ i, (avgRank y i - mean (avgRank y)) ^ 2 := var_avgRank_pos hne'
  have hSS : ∑ i, (avgRank x i - mean (avgRank x)) ^ 2
      = ∑ i, (avgRank y i - mean (avgRank y)) ^ 2 :=
    sum_sq_centered_avgRank_eq_of_injective hx hy
  -- Pearson = covariance / S, since both variances equal S.
  have hpearson : pearson (avgRank x) (avgRank y)
      = (∑ i, (avgRank x i - mean (avgRank x)) * (avgRank y i - mean (avgRank y)))
        / (∑ i, (avgRank x i - mean (avgRank x)) ^ 2) := by
    unfold pearson
    rw [hSS, Real.sqrt_mul_self (le_of_lt hSy)]
  constructor
  · intro h1
    rw [spearman, hpearson] at h1
    have hcov : (∑ i, (avgRank x i - mean (avgRank x))
          * (avgRank y i - mean (avgRank y)))
        = ∑ i, (avgRank x i - mean (avgRank x)) ^ 2 := by
      have := div_eq_one_iff_eq (ne_of_gt hSx) |>.mp h1
      exact this
    have hzero : ∑ i, ((avgRank x i - mean (avgRank x))
          - (avgRank y i - mean (avgRank y))) ^ 2 = 0 := by
      rw [sum_sub_sq]
      rw [hSS] at hcov ⊢
      linarith
    have hterm : ∀ i, ((avgRank x i - mean (avgRank x))
          - (avgRank y i - mean (avgRank y))) ^ 2 = 0 := by
      intro i
      exact (Finset.sum_eq_zero_iff_of_nonneg (fun j _ => sq_nonneg _)).mp hzero i
        (Finset.mem_univ i)
    funext i
    have hi := hterm i
    have hsq0 : (avgRank x i - mean (avgRank x))
        - (avgRank y i - mean (avgRank y)) = 0 := by
      exact pow_eq_zero_iff (by norm_num : (2 : ℕ) ≠ 0) |>.mp hi
    rw [hmx, hmy] at hsq0
    linarith
  · intro hxy
    rw [spearman, hpearson, hxy]
    have hcov : (∑ i, (avgRank y i - mean (avgRank y))
          * (avgRank y i - mean (avgRank y)))
        = ∑ i, (avgRank y i - mean (avgRank y)) ^ 2 := by
      apply Finset.sum_congr rfl
      intro i _
      ring
    rw [hcov]
    exact div_self (ne_of_gt hSy)

/-- With no ties, Spearman is `-1` iff the two rank vectors sum to `n + 1`
pointwise (perfectly reversed). -/
theorem spearman_eq_neg_one_iff {x y : Fin n → ℝ} (hn : 2 ≤ n)
    (hx : Function.Injective x) (hy : Function.Injective y) :
    spearman x y = -1 ↔ ∀ i, avgRank x i + avgRank y i = n + 1 := by
  have hnx : (n : ℝ) ≠ 0 := by
    have : 0 < n := by omega
    exact_mod_cast this.ne'
  have hmx : mean (avgRank x) = (n + 1) / 2 := mean_avgRank x hnx
  have hmy : mean (avgRank y) = (n + 1) / 2 := mean_avgRank y hnx
  have hne : ∃ i j, x i ≠ x j := by
    exact ⟨⟨0, by omega⟩, ⟨1, by omega⟩, fun h => by
      have : (⟨0, by omega⟩ : Fin n) = ⟨1, by omega⟩ := hx h
      exact absurd (congrArg Fin.val this) (by norm_num)⟩
  have hne' : ∃ i j, y i ≠ y j := by
    exact ⟨⟨0, by omega⟩, ⟨1, by omega⟩, fun h => by
      have : (⟨0, by omega⟩ : Fin n) = ⟨1, by omega⟩ := hy h
      exact absurd (congrArg Fin.val this) (by norm_num)⟩
  have hSx : 0 < ∑ i, (avgRank x i - mean (avgRank x)) ^ 2 := var_avgRank_pos hne
  have hSy : 0 < ∑ i, (avgRank y i - mean (avgRank y)) ^ 2 := var_avgRank_pos hne'
  have hSS : ∑ i, (avgRank x i - mean (avgRank x)) ^ 2
      = ∑ i, (avgRank y i - mean (avgRank y)) ^ 2 :=
    sum_sq_centered_avgRank_eq_of_injective hx hy
  have hpearson : pearson (avgRank x) (avgRank y)
      = (∑ i, (avgRank x i - mean (avgRank x)) * (avgRank y i - mean (avgRank y)))
        / (∑ i, (avgRank x i - mean (avgRank x)) ^ 2) := by
    unfold pearson
    rw [hSS, Real.sqrt_mul_self (le_of_lt hSy)]
  constructor
  · intro h1
    rw [spearman, hpearson] at h1
    have hcov : (∑ i, (avgRank x i - mean (avgRank x))
          * (avgRank y i - mean (avgRank y)))
        = -(∑ i, (avgRank x i - mean (avgRank x)) ^ 2) := by
      have h := div_eq_iff (ne_of_gt hSx) |>.mp h1
      linarith
    have hzero : ∑ i, ((avgRank x i - mean (avgRank x))
          + (avgRank y i - mean (avgRank y))) ^ 2 = 0 := by
      have hexp : ∑ i, ((avgRank x i - mean (avgRank x))
            + (avgRank y i - mean (avgRank y))) ^ 2
          = ∑ i, (avgRank x i - mean (avgRank x)) ^ 2
            + ∑ i, (avgRank y i - mean (avgRank y)) ^ 2
            + 2 * (∑ i, (avgRank x i - mean (avgRank x))
              * (avgRank y i - mean (avgRank y))) := by
        have h : ∀ i, ((avgRank x i - mean (avgRank x))
              + (avgRank y i - mean (avgRank y))) ^ 2
            = (avgRank x i - mean (avgRank x)) ^ 2
              + (avgRank y i - mean (avgRank y)) ^ 2
              + 2 * ((avgRank x i - mean (avgRank x))
                * (avgRank y i - mean (avgRank y))) := by
          intro i
          ring
        rw [Finset.sum_congr rfl (fun i _ => h i)]
        rw [Finset.sum_add_distrib, Finset.sum_add_distrib, ← Finset.mul_sum]
      rw [hexp, hSS]
      rw [hSS] at hcov
      linarith
    intro i
    have hterm : ((avgRank x i - mean (avgRank x))
          + (avgRank y i - mean (avgRank y))) ^ 2 = 0 :=
      (Finset.sum_eq_zero_iff_of_nonneg (fun j _ => sq_nonneg _)).mp hzero i
        (Finset.mem_univ i)
    have hsq0 : (avgRank x i - mean (avgRank x))
        + (avgRank y i - mean (avgRank y)) = 0 :=
      pow_eq_zero_iff (by norm_num : (2 : ℕ) ≠ 0) |>.mp hterm
    rw [hmx, hmy] at hsq0
    linarith
  · intro hxy
    rw [spearman, hpearson]
    have hcov : (∑ i, (avgRank x i - mean (avgRank x))
          * (avgRank y i - mean (avgRank y)))
        = -(∑ i, (avgRank x i - mean (avgRank x)) ^ 2) := by
      have hterm : ∀ i, (avgRank x i - mean (avgRank x))
            * (avgRank y i - mean (avgRank y))
          = -((avgRank x i - mean (avgRank x)) ^ 2) := by
        intro i
        have hi := hxy i
        -- `avgRank y i = (n+1) - avgRank x i`, so `ry i - m = -(rx i - m)`.
        have h2 : avgRank y i - mean (avgRank y) = -(avgRank x i - mean (avgRank x)) := by
          rw [hmy, hmx]
          linarith
        rw [h2]
        ring
      rw [Finset.sum_congr rfl (fun i _ => hterm i)]
      rw [Finset.sum_neg_distrib]
    rw [hcov]
    exact neg_div_self (ne_of_gt hSx)

end SipkitProofs
