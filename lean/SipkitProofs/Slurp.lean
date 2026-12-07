module

public import SipkitProofs.Sip
public import SipkitProofs.Hdr

/-!
# Slurp bundles — versioning and coherence-id algebra

`slurp.rs` bundles Metalog marginals, a Gaussian copula, HDR seeds and
a trial window as a virtual SLURP, saved as SIPmath 3.1 JSON. Most of
it is serialization and validation logic, which stays test-pinned.
This module formalizes the pieces that are algebra, not I/O.

## Proven in this module

- Seed-set overlap: two groups share a seed set iff they agree on
  `(entity, seed3, seed4)` and their `var_id` ranges overlap. Overlap
  is symmetric, and is exactly the negation of the ranges being
  disjoint (one ending where the other starts).
- Pairwise compatibility: a group whose seed set overlaps none of the
  existing groups can be added without breaking pairwise
  compatibility — the insertion step behind
  `check_no_duplicate_seed_sets`.
- Trial windows: the window `[first_counter, first_counter + trials - 1]`
  has exactly `trials` counters; two windows of the same length whose
  first counters differ by at least `trials` are disjoint; every
  counter in a valid window is in `[1, MAX_SEED]`.
- Format decision: the `sipkit` format block is either absent (plain
  SIPmath 3.1), equal to `"sipkit-slurp/1"` (a slurp bundle), or
  present with another value (an `UnknownFormat` error). The three
  cases are exhaustive and disjoint.
- Coherence ids: a virtual SIP's id is re-derived on load from the
  persisted generator inputs, and the load succeeds iff the stored id
  equals the re-derived one (`IdMismatch` otherwise). A stored SIP's
  id is returned as persisted, never re-minted, and does not depend
  on the generator inputs. Distinct dimensions feed distinct seed
  sets (`var_id + i ≠ var_id + j` for `i ≠ j`).
- Name uniqueness: adding a fresh name to a duplicate-free name list
  keeps it duplicate-free.

## Stated specification (not proven here)

- `virtualCoherenceId` is opaque: it stands in for the SHA-256
  derivation of `CoherenceId::for_virtual`. Whether distinct inputs
  give distinct ids is a property of the hash, not of this model,
  and is not claimed. The model proves only what follows from the
  derivation being a function: same inputs, same id; the load check
  compares equality.
- The Gaussian-copula draw itself (`draw_group_marginals`) and the
  Metalog marginals are not modelled here; see `Copula.lean` and
  `Metalog.lean` for the pieces they rest on.

## Test-pinned

- JSON round-trip (`to_json` / `from_json`), schema validation of
  emitted bundles, duplicate-seed rejection end to end, `IdMismatch`
  on a tampered file, the canonical-library-9 calibration
  reproduction, and the SIPmath 3.1 compatibility verdict
  (`slurp.rs` tests).
- Content hashing is not covered here: it is not a responsibility
  of this library and is being removed from sipkit.
-/


@[expose] public section

namespace SipkitProofs

/-- One HDR seed set: the identity of an independent HDR stream. -/
structure SeedSet where
  entity : ℕ
  varId : ℕ
  seed3 : ℕ
  seed4 : ℕ

/-- One coupled set of marginals: a name, one HDR seed set, and the
number of dimensions (marginals). -/
structure SlurpGroupData where
  name : String
  seeds : SeedSet
  dims : ℕ

/-- Half-open intervals `[a0, a1)` and `[b0, b1)` overlap. -/
def intervalOverlap (a0 a1 b0 b1 : ℕ) : Prop := a0 < b1 ∧ b0 < a1

theorem intervalOverlap_symm {a0 a1 b0 b1 : ℕ} (h : intervalOverlap a0 a1 b0 b1) :
    intervalOverlap b0 b1 a0 a1 :=
  ⟨h.2, h.1⟩

/-- Interval overlap is exactly the negation of the intervals being
disjoint (one ending at or before the other starts). -/
theorem intervalOverlap_iff_not_disjoint {a0 a1 b0 b1 : ℕ} :
    intervalOverlap a0 a1 b0 b1 ↔ ¬ (a1 ≤ b0 ∨ b1 ≤ a0) := by
  unfold intervalOverlap
  omega

/-- Two groups share a seed set: same `(entity, seed3, seed4)` and
overlapping `var_id` ranges — the `check_no_duplicate_seed_sets`
rule. -/
def seedSetOverlap (a b : SlurpGroupData) : Prop :=
  a.seeds.entity = b.seeds.entity ∧ a.seeds.seed3 = b.seeds.seed3 ∧
    a.seeds.seed4 = b.seeds.seed4 ∧
    intervalOverlap a.seeds.varId (a.seeds.varId + a.dims)
      b.seeds.varId (b.seeds.varId + b.dims)

theorem seedSetOverlap_symm {a b : SlurpGroupData} (h : seedSetOverlap a b) :
    seedSetOverlap b a := by
  obtain ⟨he, h3, h4, hov⟩ := h
  exact ⟨he.symm, h3.symm, h4.symm, intervalOverlap_symm hov⟩

/-- A list of groups is compatible when no two share a seed set. -/
def groupsCompatible (groups : List SlurpGroupData) : Prop :=
  groups.Pairwise fun a b => ¬ seedSetOverlap a b

/-- Adding a group compatible with every existing group preserves
pairwise compatibility. -/
theorem groupsCompatible_cons {g : SlurpGroupData} {groups : List SlurpGroupData}
    (hcompat : ∀ h ∈ groups, ¬ seedSetOverlap g h)
    (hgroups : groupsCompatible groups) :
    groupsCompatible (g :: groups) :=
  List.Pairwise.cons hcompat hgroups

/-- The trial window starting at `firstCounter` with `trials` trials. -/
def trialWindow (firstCounter trials : ℕ) : List ℕ :=
  List.range' firstCounter trials

theorem trialWindow_length (firstCounter trials : ℕ) :
    (trialWindow firstCounter trials).length = trials :=
  List.length_range'

theorem trialWindow_mem (firstCounter trials c : ℕ) :
    c ∈ trialWindow firstCounter trials ↔
      firstCounter ≤ c ∧ c < firstCounter + trials := by
  unfold trialWindow
  rw [List.mem_range']
  constructor
  · rintro ⟨i, hi, rfl⟩
    omega
  · intro h
    exact ⟨c - firstCounter, by omega, by omega⟩

/-- Two windows of the same length whose first counters differ by at
least the length are disjoint. -/
theorem trialWindow_disjoint_of_le {fc₁ fc₂ trials : ℕ} (h : fc₁ + trials ≤ fc₂) :
    List.Disjoint (trialWindow fc₁ trials) (trialWindow fc₂ trials) := by
  rw [List.disjoint_left]
  intro c hc₁ hc₂
  rw [trialWindow_mem] at hc₁ hc₂
  omega

/-- Every counter in a valid window is in `[1, MAX_SEED]`. -/
theorem trialWindow_mem_bounds {fc trials c : ℕ} (hfc : 1 ≤ fc)
    (hmax : fc + trials - 1 ≤ hdrMaxSeed) (hc : c ∈ trialWindow fc trials) :
    1 ≤ c ∧ c ≤ hdrMaxSeed := by
  rw [trialWindow_mem] at hc
  omega

/-- The bundle format identifier. -/
def slurpFormat : String := "sipkit-slurp/1"

/-- What the `sipkit` format block says about a file. -/
inductive SlurpFormatDecision
  | acceptSlurp
  | plain31
  | unknownFormat (s : String)

/-- Decide from the `sipkit.format` value (`none` = no block). -/
def formatDecision (fmt : Option String) : SlurpFormatDecision :=
  match fmt with
  | none => .plain31
  | some s => if s = slurpFormat then .acceptSlurp else .unknownFormat s

theorem formatDecision_none : formatDecision none = .plain31 :=
  rfl

theorem formatDecision_of_eq {s : String} (h : s = slurpFormat) :
    formatDecision (some s) = .acceptSlurp := by
  simp [formatDecision, h]

theorem formatDecision_of_ne {s : String} (h : s ≠ slurpFormat) :
    formatDecision (some s) = .unknownFormat s := by
  simp [formatDecision, h]

/-- The virtual coherence-id derivation, as an opaque function: it
stands in for the SHA-256 derivation of `CoherenceId::for_virtual`.
Only what follows from it being a function is proven. -/
opaque virtualCoherenceId : SeedSet → ℕ → Option ℕ → CoherenceId

/-- The seed set for dimension `dim` of a group: `var_id + dim`. -/
def dimSeeds (seeds : SeedSet) (dim : ℕ) : SeedSet :=
  { seeds with varId := seeds.varId + dim }

theorem dimSeeds_varId (seeds : SeedSet) (dim : ℕ) :
    (dimSeeds seeds dim).varId = seeds.varId + dim :=
  rfl

/-- Distinct dimensions feed distinct seed sets. (Whether the derived
ids differ is a property of the hash, not proven here.) -/
theorem dimSeeds_ne_of_ne {seeds : SeedSet} {i j : ℕ} (h : i ≠ j) :
    dimSeeds seeds i ≠ dimSeeds seeds j := by
  intro heq
  have hvar : (dimSeeds seeds i).varId = (dimSeeds seeds j).varId := congrArg _ heq
  have hvar' : seeds.varId + i = seeds.varId + j := hvar
  omega

/-- Loading a virtual SIP: succeed with the stored id iff it equals
the id re-derived from the persisted generator inputs. -/
def loadVirtualId (stored : CoherenceId) (seeds : SeedSet) (firstCounter : ℕ)
    (copula : Option ℕ) : Option CoherenceId :=
  if stored = virtualCoherenceId seeds firstCounter copula then some stored else none

theorem loadVirtualId_some_iff (stored : CoherenceId) (seeds : SeedSet)
    (firstCounter : ℕ) (copula : Option ℕ) :
    loadVirtualId stored seeds firstCounter copula = some stored ↔
      stored = virtualCoherenceId seeds firstCounter copula := by
  by_cases h : stored = virtualCoherenceId seeds firstCounter copula
  · simp [loadVirtualId, h]
  · simp [loadVirtualId, h]

/-- Loading a stored SIP: the persisted id is returned as-is, never
re-minted, and does not depend on the generator inputs. -/
def loadStoredId (stored : CoherenceId) (_seeds : SeedSet) (_firstCounter : ℕ) :
    CoherenceId :=
  stored

theorem loadStoredId_eq (stored : CoherenceId) (seeds : SeedSet) (firstCounter : ℕ) :
    loadStoredId stored seeds firstCounter = stored :=
  rfl

/-- Adding a fresh name to a duplicate-free name list keeps it
duplicate-free — the insertion step behind `check_unique_names`. -/
theorem nodup_cons_of_notMem {a : String} {l : List String} (ha : a ∉ l) (h : l.Nodup) :
    (a :: l).Nodup :=
  List.nodup_cons.mpr ⟨ha, h⟩

end SipkitProofs
