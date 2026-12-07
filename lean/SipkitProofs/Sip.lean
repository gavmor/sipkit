module

public import Mathlib.Data.Multiset.Sort
public import Mathlib.Basic.Real.Basic
public import Mathlib.Algebra.Order.Archimedean.Real.Basic
public import Mathlib.Algebra.Order.Floor.Semiring
public import Mathlib.Data.Finset.Max
public import Mathlib.Data.Fintype.Basic

/-!
# SIP arithmetic and percentiles

The validated SIP carrier (`sip.rs`, #12/#13): a non-empty array of finite
trials plus a coherence identity. Element-wise arithmetic stays inside one
trial set — it requires equal trial count and equal coherence id, and the
result keeps the id — and the percentile is nearest-rank on the sorted
trials.

## Proven in this module

- The coherence id is opaque in this spec: it is modelled as a label
  (`CoherenceId := ℕ`). The Rust id is a SHA-256 digest over canonical
  generator bytes (virtual SIPs) or system randomness (stored arrays) via
  the `sha2` crate; Lean proves only the equality algebra of the label.
  Nothing about the digest derivation — in particular no collision or
  injectivity claim — is proven here, and the id's limits (a re-sorted
  column keeps its id; it cannot prove row alignment) are stated, not
  proven.
- Element-wise operations preserve the trial count (by construction: the
  index type `Fin n` is fixed) and the left operand's coherence id.
- The trial-wise algebraic identities: `(a + b) − b = a`, `(a − b) + b = a`,
  `(a · b) / b = a` (for `b` nowhere zero), `a / a = 1` (for `a` nowhere
  zero), `a − a = 0`, commutativity/associativity of `+` under equal
  coherence ids, and the zero/one laws.
- The nearest-rank percentile: it is one of the trials, it is monotone
  nondecreasing in `p`, and it lies between the minimum and maximum trial.

## Test-pinned

- The error cases: unequal lengths and unequal ids are refused with typed
  errors (`UnequalLengths`, `Incoherent`), a zero divisor is refused
  (`DivisionByZero`), and a non-finite result is refused (`NonFinite`).
  Those are the Rust checks (`check_coherent`, `binary_op`); Lean models
  the success case, where the checks have passed.
- The non-emptiness and finiteness validation of the constructor
  (`Sip::new`), and the percentile's exact rank `⌈p·n⌉` against the Rust
  floating-point `ceil` — the Lean rank uses `Nat.ceil` on exact reals.
-/


@[expose] public section

namespace SipkitProofs

/-- Opaque coherence-id label. See the module header: the SHA-256
derivation is not modelled. -/
abbrev CoherenceId := ℕ

/-- A SIP: `n` trials in trial order, plus its coherence id. -/
structure Sip (n : ℕ) where
  trials : Fin n → ℝ
  coherence : CoherenceId

/-- Element-wise addition; keeps the left operand's coherence id. -/
def Sip.add (a b : Sip n) : Sip n := ⟨fun i => a.trials i + b.trials i, a.coherence⟩

/-- Element-wise subtraction; keeps the left operand's coherence id. -/
def Sip.sub (a b : Sip n) : Sip n := ⟨fun i => a.trials i - b.trials i, a.coherence⟩

/-- Element-wise multiplication; keeps the left operand's coherence id. -/
def Sip.mul (a b : Sip n) : Sip n := ⟨fun i => a.trials i * b.trials i, a.coherence⟩

/-- Element-wise division; keeps the left operand's coherence id. -/
noncomputable def Sip.div (a b : Sip n) : Sip n := ⟨fun i => a.trials i / b.trials i, a.coherence⟩

/-- The zero SIP with a given coherence id. -/
def Sip.zero (c : CoherenceId) : Sip n := ⟨fun _ => 0, c⟩

/-- The one SIP with a given coherence id. -/
def Sip.one (c : CoherenceId) : Sip n := ⟨fun _ => 1, c⟩

theorem Sip.add_trials (a b : Sip n) (i : Fin n) :
    (a.add b).trials i = a.trials i + b.trials i := rfl

theorem Sip.sub_trials (a b : Sip n) (i : Fin n) :
    (a.sub b).trials i = a.trials i - b.trials i := rfl

theorem Sip.mul_trials (a b : Sip n) (i : Fin n) :
    (a.mul b).trials i = a.trials i * b.trials i := rfl

theorem Sip.div_trials (a b : Sip n) (i : Fin n) :
    (a.div b).trials i = a.trials i / b.trials i := rfl

theorem Sip.add_coherence (a b : Sip n) : (a.add b).coherence = a.coherence := rfl

theorem Sip.sub_coherence (a b : Sip n) : (a.sub b).coherence = a.coherence := rfl

theorem Sip.mul_coherence (a b : Sip n) : (a.mul b).coherence = a.coherence := rfl

theorem Sip.div_coherence (a b : Sip n) : (a.div b).coherence = a.coherence := rfl

/-- Two SIPs are equal when their trials and coherence ids agree. -/
theorem Sip.ext' {a b : Sip n} (ht : a.trials = b.trials)
    (hc : a.coherence = b.coherence) : a = b := by
  cases a
  cases b
  simp only [Sip.mk.injEq] at ht hc ⊢
  exact ⟨ht, hc⟩

theorem Sip.add_comm {a b : Sip n} (h : a.coherence = b.coherence) :
    a.add b = b.add a := by
  apply Sip.ext'
  · funext i
    rw [Sip.add_trials, Sip.add_trials]
    exact _root_.add_comm _ _
  · exact h

theorem Sip.add_assoc {a b c : Sip n} :
    (a.add b).add c = a.add (b.add c) := by
  apply Sip.ext'
  · funext i
    rw [Sip.add_trials, Sip.add_trials, Sip.add_trials, Sip.add_trials]
    exact _root_.add_assoc _ _ _
  · rfl

/-- `(a + b) − b = a`: the identity the per-capita-need acceptance test
relies on trial-wise. -/
theorem Sip.add_sub_cancel (a b : Sip n) : (a.add b).sub b = a := by
  apply Sip.ext'
  · funext i
    rw [Sip.sub_trials, Sip.add_trials]
    exact add_sub_cancel_right _ _
  · rfl

theorem Sip.sub_add_cancel (a b : Sip n) : (a.sub b).add b = a := by
  apply Sip.ext'
  · funext i
    rw [Sip.add_trials, Sip.sub_trials]
    exact _root_.sub_add_cancel _ _
  · rfl

/-- `(a · b) / b = a` when `b` is nowhere zero — the division side of the
per-capita-need acceptance test. -/
theorem Sip.mul_div_cancel {a b : Sip n} (hb : ∀ i, b.trials i ≠ 0) :
    (a.mul b).div b = a := by
  apply Sip.ext'
  · funext i
    rw [Sip.div_trials, Sip.mul_trials]
    exact _root_.mul_div_cancel_right₀ _ (hb i)
  · rfl

/-- `a / a = 1` when `a` is nowhere zero. -/
theorem Sip.div_self {a : Sip n} (ha : ∀ i, a.trials i ≠ 0) :
    a.div a = Sip.one a.coherence := by
  apply Sip.ext'
  · funext i
    show a.trials i / a.trials i = (1 : ℝ)
    exact _root_.div_self (ha i)
  · rfl

/-- `a − a = 0`. -/
theorem Sip.sub_self (a : Sip n) : a.sub a = Sip.zero a.coherence := by
  apply Sip.ext'
  · funext i
    show a.trials i - a.trials i = (0 : ℝ)
    exact _root_.sub_self _
  · rfl

theorem Sip.add_zero (a : Sip n) (c : CoherenceId) : a.add (Sip.zero c) = a := by
  apply Sip.ext'
  · funext i
    show a.trials i + (0 : ℝ) = a.trials i
    exact _root_.add_zero _
  · rfl

theorem Sip.zero_add {a : Sip n} {c : CoherenceId} (h : c = a.coherence) :
    (Sip.zero c).add a = a := by
  apply Sip.ext'
  · funext i
    show (0 : ℝ) + a.trials i = a.trials i
    exact _root_.zero_add _
  · exact h

theorem Sip.mul_one (a : Sip n) (c : CoherenceId) : a.mul (Sip.one c) = a := by
  apply Sip.ext'
  · funext i
    show a.trials i * (1 : ℝ) = a.trials i
    exact _root_.mul_one _
  · rfl

theorem Sip.one_mul {a : Sip n} {c : CoherenceId} (h : c = a.coherence) :
    (Sip.one c).mul a = a := by
  apply Sip.ext'
  · funext i
    show (1 : ℝ) * a.trials i = a.trials i
    exact _root_.one_mul _
  · exact h

theorem Sip.div_one (a : Sip n) (c : CoherenceId) : a.div (Sip.one c) = a := by
  apply Sip.ext'
  · funext i
    show a.trials i / (1 : ℝ) = a.trials i
    exact _root_.div_one _
  · rfl

/-- The trials sorted ascending, as a list. -/
noncomputable def sipSorted {n : ℕ} (t : Fin n → ℝ) : List ℝ :=
  Multiset.sort ((List.ofFn t : Multiset ℝ))

theorem sipSorted_length {n : ℕ} (t : Fin n → ℝ) : (sipSorted t).length = n := by
  simp only [sipSorted, Multiset.length_sort, Multiset.coe_card, List.length_ofFn]

/-- The sorted trials are ascending: `get` is monotone in the index. -/
theorem sipSorted_monotone_get {n : ℕ} (t : Fin n → ℝ) :
    Monotone (sipSorted t).get :=
  (Multiset.pairwise_sort _ (· ≤ ·)).sortedLE.monotone_get

/-- Nearest-rank percentile: the `⌈p·n⌉`-th smallest trial, 1-indexed —
the Rust `percentile` rank, with `Nat.ceil` on exact reals in place of
the floating-point `ceil`. -/
noncomputable def sipPercentile {n : ℕ} (t : Fin n → ℝ) (p : ℝ)
    (hp : p ∈ Set.Ioo (0 : ℝ) 1) (hn : 0 < n) : ℝ :=
  (sipSorted t).get ⟨⌈p * n⌉₊ - 1, by
    have hlen := sipSorted_length t
    have h1 : 0 < ⌈p * (n : ℝ)⌉₊ :=
      Nat.ceil_pos.mpr (mul_pos hp.1 (Nat.cast_pos.mpr hn))
    have h2 : ⌈p * (n : ℝ)⌉₊ ≤ n :=
      Nat.ceil_le.mpr (by
        calc p * (n : ℝ) ≤ 1 * (n : ℝ) :=
              mul_le_mul_of_nonneg_right hp.2.le (Nat.cast_nonneg n)
          _ = (n : ℝ) := one_mul _)
    omega⟩

/-- A percentile is one of the trials. -/
theorem sipPercentile_mem {n : ℕ} (t : Fin n → ℝ) (p : ℝ)
    (hp : p ∈ Set.Ioo (0 : ℝ) 1) (hn : 0 < n) :
    sipPercentile t p hp hn ∈ Set.range t := by
  have h1 : sipPercentile t p hp hn ∈ sipSorted t := List.get_mem _ _
  rw [sipSorted, Multiset.mem_sort, Multiset.mem_coe, List.mem_ofFn] at h1
  exact h1

/-- The percentile is monotone nondecreasing in `p`. -/
theorem sipPercentile_mono {n : ℕ} (t : Fin n → ℝ) {p q : ℝ}
    (hp : p ∈ Set.Ioo (0 : ℝ) 1) (hq : q ∈ Set.Ioo (0 : ℝ) 1) (hn : 0 < n)
    (hpq : p ≤ q) : sipPercentile t p hp hn ≤ sipPercentile t q hq hn := by
  have hrank : ⌈p * (n : ℝ)⌉₊ ≤ ⌈q * (n : ℝ)⌉₊ :=
    Nat.ceil_le_ceil (mul_le_mul_of_nonneg_right hpq (Nat.cast_nonneg n))
  exact sipSorted_monotone_get t (Fin.mk_le_mk.mpr (by omega))

/-- The percentile is at least the minimum trial. -/
theorem sipMin_le_sipPercentile {n : ℕ} (t : Fin n → ℝ) (p : ℝ)
    (hp : p ∈ Set.Ioo (0 : ℝ) 1) (hn : 0 < n) :
    (Finset.univ.image t).min'
        ⟨t ⟨0, hn⟩, Finset.mem_image.mpr ⟨⟨0, hn⟩, Finset.mem_univ _, rfl⟩⟩
      ≤ sipPercentile t p hp hn := by
  apply Finset.min'_le
  rw [Finset.mem_image]
  obtain ⟨i, hi⟩ := sipPercentile_mem t p hp hn
  exact ⟨i, Finset.mem_univ i, hi⟩

/-- The percentile is at most the maximum trial. -/
theorem sipPercentile_le_sipMax {n : ℕ} (t : Fin n → ℝ) (p : ℝ)
    (hp : p ∈ Set.Ioo (0 : ℝ) 1) (hn : 0 < n) :
    sipPercentile t p hp hn ≤
      (Finset.univ.image t).max'
        ⟨t ⟨0, hn⟩, Finset.mem_image.mpr ⟨⟨0, hn⟩, Finset.mem_univ _, rfl⟩⟩ := by
  apply Finset.le_max'
  rw [Finset.mem_image]
  obtain ⟨i, hi⟩ := sipPercentile_mem t p hp hn
  exact ⟨i, Finset.mem_univ i, hi⟩

end SipkitProofs
