# Anneal specs for `sipkit-core`

Machine-checked Lean specifications for integer-only functions, using
[Anneal](https://github.com/google/anneal) (`cargo-anneal 0.2.0-alpha.16`,
Stage 0 alpha, "experimental pointer-free MIR semantics"). Each directory is one
selected unit: `Spec.lean` (what must hold, reviewed by humans) and `Proof.lean`
(why it does).

| Unit | Spec | Proof | `cargo anneal verify` |
|---|---|---|---|
| `seeds::var_ranges_overlap` | `var_ranges_overlap/Spec.lean` | `var_ranges_overlap/Proof.lean` | `[SCOPED] VERIFIED`, exit 0 |
| `hdr::bits_scalar` | `bits_scalar/Spec.lean` | none yet | not run green: no proof. See below |

## Run

```sh
cargo install --locked cargo-anneal@0.2.0-alpha.16
cargo anneal setup
cargo anneal verify --manifest-path crates/sipkit-core/Cargo.toml \
  --proof-dir crates/sipkit-core/anneal/var_ranges_overlap \
  --select seeds::var_ranges_overlap --receipt-out receipt.json
```

A green run is `[SCOPED] VERIFIED (SELECTED UNIT ONLY ...)`: only the selected
function is verified; the rest of the crate is not. Not part of CI (the
installed toolchain is 3.6 GB on disk and the alpha changes between releases).

## Why scalar helpers

Anneal's default scalar profile admits only scalar signatures; structs and
references need the experimental Profile v2 (manual, memory-level proofs).
`Offsets::bits` and `seed_sets_overlap` therefore delegate to the scalar
functions `hdr::bits_scalar` and `seeds::var_ranges_overlap`, which carry the
arithmetic and are what the specs target. `Offsets::bits` is unchanged;
`seed_sets_overlap` now returns `false` when either dimension count is zero.

## `bits_scalar`: spec written, proof outstanding

`Spec.lean` states total correctness for every `u64` input (no panic, result
`< 2^32`) and equality with the reference construction when the first-stage
sums do not wrap. The reference definitions reproduce the four vectors of
`tests/core.rs::bits_match_seed_standard_fixture`.

No proof yet. Anneal alpha.16 has no automation for this body:

* `AiPcc.AutoProve` (safety, zero manual steps) returns `false`: its transfer
  function fails on any `Assert` terminator (`theory/Anneal/AiPcc/MirTransfer.lean`
  `stepTermAbs`, `.assert` arm), and Rust lowers every `%` and `/` to a
  `remByZero` / `divByZero` assert. A probe confirms it: `x + y`, `x & 7`,
  `x * 3` verify, `x % 7` does not.
* `MirSymExec` (exact symbolic values) rejects `%`: `SymScalar.wf` admits only
  `add sub mul bitAnd bitOr bitXor shl shr` (`theory/Anneal/MirSymExec/Expr.lean`).

What remains is a hand-written step-by-step proof over about 60 MIR
statements (the `Core/Canaries.lean` style, roughly 10 lines per statement),
using the existing unsigned-`%` soundness lemma in `Anneal.AiPcc` `MirBridge`.
Anneal commit examined: `dc381042ef080d70cc195b0c86a35ec5544324cf`.
