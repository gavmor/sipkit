module

public import Mathlib.Basic.Real.Basic
public import Mathlib.Data.List.Basic
public import Mathlib.Tactic.Linarith

/-!
# Discrete lookup tables

The discrete inverse-CDF table (`lookup.rs`, SIPmath Canonical Lib 06):
a list of `(cutoff, value)` pairs with cutoffs non-decreasing in `[0, 1]`.
The value of pair `i` covers `u ∈ (cutoff[i−1], cutoff[i]]` (with
`cutoff[−1] = 0`): the first pair whose cutoff is `≥ u` wins, and `u`
above every cutoff takes the last value. `u` outside `[0, 1]` yields NaN.
`None` models NaN here (out-of-range `u`, empty table).

## Proven in this module

- The evaluation is order-preserving — **under two hypotheses**: the
  cutoffs are non-decreasing *and* the values are non-decreasing along
  the table. The value hypothesis is stated explicitly because the Rust
  validation enforces only cutoff monotonicity; value monotonicity is a
  caller-side assumption of the inverse-CDF interpretation. Without it
  the claim is false (a table could step down in value).
- Every value the evaluation returns is the value of some pair in the
  table; a non-empty table always returns a value for `u ∈ [0, 1]`.
- The concrete Rust test table `[(0.25, 10), (0.5, 20), (1, 30)]`
  evaluates as the Rust tests pin it (left-open, right-closed intervals).

## Test-pinned

- The exact `f64` boundary behaviour (`u = cutoff` takes the pair;
  `u` just above a cutoff takes the next) against floating-point
  cutoffs, and the NaN cases (`u` outside `[0, 1]`, empty table).
  Lean models the reals exactly; the float rounding at the boundary
  is a Rust-test property.
-/


@[expose] public section

namespace SipkitProofs

/-- The core recursion of `eval_discrete_lookup`, without the `[0, 1]`
range check: the first pair whose cutoff is `≥ u` wins; `u` above every
cutoff takes the last value (a single pair always wins, on either side). -/
noncomputable def lookupCore (u : ℝ) : List (ℝ × ℝ) → Option ℝ
  | [] => none
  | [(_, w)] => some w
  | (c, w) :: (c', w') :: rest' =>
      if u ≤ c then some w else lookupCore u ((c', w') :: rest')

/-- `eval_discrete_lookup`, with `none` for NaN (out-of-range `u`,
empty table). -/
noncomputable def lookupEval (u : ℝ) (table : List (ℝ × ℝ)) : Option ℝ :=
  if u < 0 ∨ 1 < u then none else lookupCore u table

/-- A value returned by the core recursion is the value of some pair
in the table. -/
theorem lookupCore_mem {u : ℝ} {table : List (ℝ × ℝ)} {y : ℝ}
    (h : lookupCore u table = some y) : ∃ p ∈ table, p.2 = y := by
  induction table with
  | nil => simp [lookupCore] at h
  | cons p rest ih =>
    obtain ⟨c, w⟩ := p
    cases rest with
    | nil =>
      simp [lookupCore] at h
      exact ⟨(c, w), by simp, h⟩
    | cons p' rest' =>
      by_cases hu : u ≤ c
      · simp [lookupCore, hu] at h
        exact ⟨(c, w), by simp, h⟩
      · have h' : lookupCore u (p' :: rest') = some y := by
          simpa [lookupCore, hu] using h
        obtain ⟨q, hq, hqy⟩ := ih h'
        exact ⟨q, List.mem_cons_of_mem _ hq, hqy⟩

/-- A non-empty table always returns a value. -/
theorem lookupCore_some_of_ne {u : ℝ} {table : List (ℝ × ℝ)}
    (hne : table ≠ []) : ∃ y, lookupCore u table = some y := by
  induction table with
  | nil => exact absurd rfl hne
  | cons p rest ih =>
    obtain ⟨c, w⟩ := p
    cases rest with
    | nil => exact ⟨w, rfl⟩
    | cons p' rest' =>
      by_cases hu : u ≤ c
      · exact ⟨w, by simp [lookupCore, hu]⟩
      · have hne' : (p' :: rest') ≠ [] := by simp
        obtain ⟨y, hy⟩ := ih hne'
        exact ⟨y, by simpa [lookupCore, hu] using hy⟩

/-- The core recursion is order-preserving when the cutoffs and the
values are both non-decreasing along the table. -/
theorem lookupCore_mono {u v : ℝ} (huv : u ≤ v)
    {table : List (ℝ × ℝ)}
    (hcut : table.Pairwise (fun a b => a.1 ≤ b.1))
    (hval : table.Pairwise (fun a b => a.2 ≤ b.2))
    {x y : ℝ} (hx : lookupCore u table = some x) (hy : lookupCore v table = some y) :
    x ≤ y := by
  induction table with
  | nil => simp [lookupCore] at hx
  | cons p rest ih =>
    obtain ⟨c, w⟩ := p
    rw [List.pairwise_cons] at hcut hval
    cases rest with
    | nil =>
      simp [lookupCore] at hx hy
      rw [← hx, ← hy]
    | cons p' rest' =>
      by_cases hu : u ≤ c
      · have hxu : x = w := by
          have h' := hx
          simp [lookupCore, hu] at h'
          exact h'.symm
        by_cases hv : v ≤ c
        · have hyv : y = w := by
            have h' := hy
            simp [lookupCore, hv] at h'
            exact h'.symm
          rw [hxu, hyv]
        · have h' : lookupCore v (p' :: rest') = some y := by
            simpa [lookupCore, hv] using hy
          obtain ⟨q, hq, hqy⟩ := lookupCore_mem h'
          rw [hxu, ← hqy]
          exact hval.1 q hq
      · have hx' : lookupCore u (p' :: rest') = some x := by
          simpa [lookupCore, hu] using hx
        have hy' : lookupCore v (p' :: rest') = some y := by
          have hvc : ¬ v ≤ c := by
            intro hvc
            exact hu (le_trans huv hvc)
          simpa [lookupCore, hvc] using hy
        exact ih hcut.2 hval.2 hx' hy'

/-- The evaluation is order-preserving on `[0, 1]` when the cutoffs and
the values are both non-decreasing along the table. -/
theorem lookupEval_mono {u v : ℝ} (hu : u ∈ Set.Icc (0 : ℝ) 1) (hv : v ∈ Set.Icc (0 : ℝ) 1)
    (huv : u ≤ v) {table : List (ℝ × ℝ)}
    (hcut : table.Pairwise (fun a b => a.1 ≤ b.1))
    (hval : table.Pairwise (fun a b => a.2 ≤ b.2))
    {x y : ℝ} (hx : lookupEval u table = some x) (hy : lookupEval v table = some y) :
    x ≤ y := by
  have hu' : ¬ (u < 0 ∨ 1 < u) := by
    rintro (h | h)
    · linarith [hu.1]
    · linarith [hu.2]
  have hv' : ¬ (v < 0 ∨ 1 < v) := by
    rintro (h | h)
    · linarith [hv.1]
    · linarith [hv.2]
  rw [lookupEval, ite_eq_right hu'] at hx
  rw [lookupEval, ite_eq_right hv'] at hy
  exact lookupCore_mono huv hcut hval hx hy

/-- Out-of-range `u` yields `none` (NaN). -/
theorem lookupEval_out_of_range {u : ℝ} (h : u < 0 ∨ 1 < u) (table : List (ℝ × ℝ)) :
    lookupEval u table = none := by
  simp [lookupEval, h]

/-- The empty table yields `none` (NaN). -/
theorem lookupEval_empty (u : ℝ) : lookupEval u [] = none := by
  simp [lookupEval, lookupCore]

/-- A non-empty table returns a value for `u ∈ [0, 1]`. -/
theorem lookupEval_some_of_ne {u : ℝ} (hu : u ∈ Set.Icc (0 : ℝ) 1)
    {table : List (ℝ × ℝ)} (hne : table ≠ []) :
    ∃ y, lookupEval u table = some y := by
  have hu' : ¬ (u < 0 ∨ 1 < u) := by
    rintro (h | h)
    · linarith [hu.1]
    · linarith [hu.2]
  rw [lookupEval, ite_eq_right hu']
  exact lookupCore_some_of_ne hne

/-- The Rust test table: intervals are left-open, right-closed. -/
theorem lookupEval_test_table :
    lookupEval 0 [(0.25, 10), (0.5, 20), (1, 30)] = some 10 ∧
    lookupEval 0.25 [(0.25, 10), (0.5, 20), (1, 30)] = some 10 ∧
    lookupEval 0.2500001 [(0.25, 10), (0.5, 20), (1, 30)] = some 20 ∧
    lookupEval 0.5 [(0.25, 10), (0.5, 20), (1, 30)] = some 20 ∧
    lookupEval 0.75 [(0.25, 10), (0.5, 20), (1, 30)] = some 30 ∧
    lookupEval 1 [(0.25, 10), (0.5, 20), (1, 30)] = some 30 := by
  refine ⟨?_, ?_, ?_, ?_, ?_, ?_⟩ <;> norm_num [lookupEval, lookupCore]

/-- `u` above the last cutoff takes the last value. -/
theorem lookupEval_above_last_cutoff :
    lookupEval 0.9 [(0.5, 5)] = some 5 := by
  norm_num [lookupEval, lookupCore]

end SipkitProofs
