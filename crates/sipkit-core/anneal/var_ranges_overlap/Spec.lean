module
prelude
public import Trusted.MirSemantics

@[expose] public section

/-!
# Specification of `sipkit_core::seeds::var_ranges_overlap`

```rust
pub fn var_ranges_overlap(a_start: u32, a_len: u64, b_start: u32, b_len: u64) -> bool
```

`seed_sets_overlap` decides whether two HDR seed groups draw identical
uniforms: same `(entity, seed3, seed4)` and overlapping `var_id` ranges
`[var_id, var_id + dims)`. `var_ranges_overlap` is the arithmetic half of that
decision, over plain scalars.

## Claim (Profile v1, `Specs.property`)

For every `a_start, b_start < 2^32` and `a_len, b_len < 2^64`, the function

* is well-formed: no panic, no undefined behaviour, no unsupported construct
  on any reachable step (`WellFormed`, inside `SatisfiesPost`);
* does not diverge, and returns a `bool` `r` (`Behavior`);
* has exactly that one terminal outcome (`SatisfiesPost` with the single
  outcome `returned r`);
* when both ranges are non-empty and neither range end wraps
  (`start + len < 2^64`), answers `r = true` iff some integer lies in both
  half-open ranges (`RangesShareValue`).

`RangesShareValue` is stated independently of the Rust: it is the
mathematical definition of "the ranges intersect", not a copy of the
`a0 < b1 && b0 < a1` test.

## Not claimed (open intent decisions)

* **Empty ranges.** With `a_len = 0` the function answers `true` whenever
  `b_start < a_start < b_start + b_len` (for example `(10, 0)` against
  `(5, 100)`), although an empty range shares no value with anything.
  The doc of `seed_sets_overlap` ("overlapping `var_id` ranges") says
  nothing about `dims = 0`; the callers seen (`slurp.rs`) reject groups
  with no marginals on the paths checked (not audited exhaustively), so
  this looks unreachable today. The spec therefore requires `0 < a_len`
  and `0 < b_len` rather than pinning the quirk; whether `dims = 0`
  should return `false` is left to the maintainer.
* **Wrapping.** When `start + len >= 2^64` the range end wraps in `u64`
  (the proof is for release semantics, `overflow-checks = false`, which is
  what Anneal captured) and the answer is unspecified. Callers pass
  `len` = a dimension count, far below `2^64 - 2^32`.
-/

namespace Spec

open Trusted.MirAst Trusted.MirSemantics

/-- A `u32` argument. -/
def u32Val (n : Nat) : Val := .scalar ⟨.i32, false, BitVec.ofNat 128 n⟩

/-- A `u64` argument. -/
def u64Val (n : Nat) : Val := .scalar ⟨.i64, false, BitVec.ofNat 128 n⟩

/-- Entry query for `var_ranges_overlap(a_start, a_len, b_start, b_len)`. -/
def overlapQuery (aStart aLen bStart bLen : Nat) : Query :=
  { args := [u32Val aStart, u64Val aLen, u32Val bStart, u64Val bLen] }

/-- `[aStart, aStart + aLen)` and `[bStart, bStart + bLen)` share an integer. -/
def RangesShareValue (aStart aLen bStart bLen : Nat) : Prop :=
  ∃ v : Nat, aStart ≤ v ∧ v < aStart + aLen ∧ bStart ≤ v ∧ v < bStart + bLen

noncomputable def overlapProperty (program : Program) : Prop :=
  let entry := entryProgForBody program 0
  ∀ aStart aLen bStart bLen : Nat,
    aStart < Nat.pow 2 32 → aLen < Nat.pow 2 64 →
    bStart < Nat.pow 2 32 → bLen < Nat.pow 2 64 →
    ∃ r : Bool,
      SatisfiesPost entry (overlapQuery aStart aLen bStart bLen)
        (fun out => out = .returned ⟨.bool r, ⟨[]⟩⟩) ∧
      Behavior entry (overlapQuery aStart aLen bStart bLen)
        (.returned ⟨.bool r, ⟨[]⟩⟩) ∧
      (¬ Diverges entry (overlapQuery aStart aLen bStart bLen)) ∧
      (0 < aLen → 0 < bLen →
        aStart + aLen < Nat.pow 2 64 → bStart + bLen < Nat.pow 2 64 →
        (r = true ↔ RangesShareValue aStart aLen bStart bLen))

noncomputable def specs : Specs := ⟨fun _ _ => True, overlapProperty⟩

end Spec

end
