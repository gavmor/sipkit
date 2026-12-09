module
prelude
public import Trusted.MirSemantics

@[expose] public section

/-!
# Specification of `sipkit_core::hdr::bits_scalar`

```rust
pub fn bits_scalar(o1: u64, o2: u64, counter: u64) -> u64
```

The per-trial step of the HDR 2.0 counter-based PRNG (`Offsets::bits` is a
one-line wrapper that passes `self.o1, self.o2`). `o1`, `o2` are the
stream-constant offsets built from the seeds and `counter` is the trial index.

## Claim (Profile v1, `Specs.property`)

For every `o1, o2, counter < 2^64` the function

* is well-formed: no panic, no undefined behaviour, no unsupported construct
  on any reachable step. In particular every `%` has a non-zero divisor, for
  all inputs, including wrapped ones;
* does not diverge and returns a `u64` `r` (`Behavior`), the only terminal
  outcome (`SatisfiesPost`);
* returns `r < 2^32`, the "raw 32-bit HDR output" of its doc comment;
* when the two first-stage sums do not wrap
  (`counter * 2499997 + o1 < 2^64`, `counter * 2246527 + o2 < 2^64`),
  returns exactly `hdrBitsRef o1 o2 counter`.

`hdrBitsRef` is the reference construction over the natural numbers, written
as the chain of named stages of `lean/SipkitProofs/Hdr.lean`
(`hdrX1`, `hdrT1`, `hdrX2`, `hdrT2`, `hdrBits`; same constants and same order).
That module imports Mathlib, which an Anneal specification module may not
(only `Trusted.*`, `Init.*`, `Std.*`), so the definitions are restated here.
Keep the two in step: `lean/HdrFixture.lean` pins `Hdr.lean` against the
spreadsheet golden, and `tests/core.rs::bits_match_seed_standard_fixture`
pins the Rust against the same vectors.

## Not claimed

* The value on inputs whose first-stage sums wrap `u64` (the proof is for
  release semantics, `overflow-checks = false`, which is what Anneal
  captures). Seeds and counters validated by `check_seeds` /
  `check_window` (every value `<= MAX_SEED`) never wrap: this is the
  "every intermediate below 2^53" fact proved in `Hdr.lean`
  (`hdr_intermediates_lt_two_pow_53`).
* Statistical quality of the stream. That is the spreadsheet's claim.
-/

namespace Spec

open Trusted.MirAst Trusted.MirSemantics

/-- The HDR 2.0 constant `K`. -/
def hdrK : Nat := 999999999999989

/-- `x1 = (counter * 2499997 + o1) % 7450589`. -/
def hdrX1 (counter o1 : Nat) : Nat := Nat.mod (counter * 2499997 + o1) 7450589

/-- `t1 = ((K % (x1 * 4658 + 7450581)) * 383) % 99991`. -/
def hdrT1 (x1 : Nat) : Nat := Nat.mod (Nat.mod hdrK (x1 * 4658 + 7450581) * 383) 99991

/-- `x2 = (counter * 2246527 + o2) % 7450987`. -/
def hdrX2 (counter o2 : Nat) : Nat := Nat.mod (counter * 2246527 + o2) 7450987

/-- `t2 = ((K % (x2 * 7580 + 7560584)) * 17669) % 7440893`. -/
def hdrT2 (x2 : Nat) : Nat := Nat.mod (Nat.mod hdrK (x2 * 7580 + 7560584) * 17669) 7440893

/-- `bits = ((t1 * 7440893 + t2) * 1343) % 2^32`. -/
def hdrBits (t1 t2 : Nat) : Nat := Nat.mod ((t1 * 7440893 + t2) * 1343) 4294967296

/-- The 32 output bits for one trial over the natural numbers. -/
def hdrBitsRef (o1 o2 counter : Nat) : Nat :=
  hdrBits (hdrT1 (hdrX1 counter o1)) (hdrT2 (hdrX2 counter o2))

/-- A `u64` argument or result. -/
def u64Val (n : Nat) : Val := .scalar ⟨.i64, false, BitVec.ofNat 128 n⟩

/-- Entry query for `bits_scalar(o1, o2, counter)`. -/
def bitsQuery (o1 o2 counter : Nat) : Query :=
  { args := [u64Val o1, u64Val o2, u64Val counter] }

noncomputable def bitsProperty (program : Program) : Prop :=
  let entry := entryProgForBody program 0
  ∀ o1 o2 counter : Nat,
    o1 < Nat.pow 2 64 → o2 < Nat.pow 2 64 → counter < Nat.pow 2 64 →
    ∃ r : Nat,
      SatisfiesPost entry (bitsQuery o1 o2 counter)
        (fun out => out = .returned ⟨u64Val r, ⟨[]⟩⟩) ∧
      Behavior entry (bitsQuery o1 o2 counter) (.returned ⟨u64Val r, ⟨[]⟩⟩) ∧
      (¬ Diverges entry (bitsQuery o1 o2 counter)) ∧
      r < Nat.pow 2 32 ∧
      (counter * 2499997 + o1 < Nat.pow 2 64 →
        counter * 2246527 + o2 < Nat.pow 2 64 →
        r = hdrBitsRef o1 o2 counter)

noncomputable def specs : Specs := ⟨fun _ _ => True, bitsProperty⟩

end Spec

end
