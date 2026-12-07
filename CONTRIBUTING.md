# Contributing

## Lean-driven development (LDD)

This repo follows Lean-driven development for the kernel. The rules:

1. **Lean spec first.** New kernel work lands with a Lean spec first, or
   alongside the Rust — never as Rust-only. The spec lives in
   `lean/SipkitProofs/` (one module per kernel module, wired into
   `lean/SipkitProofs.lean`).
2. **CI runs `lake build` on every PR**, and `pnpm test` runs it too
   (`test:lean`). A PR that touches the kernel must keep `lake build`
   green with zero errors and zero warnings.
3. **Fixtures pin behaviour.** Where a Lean definition is computable, it
   generates a fixture the Rust tests check against. The pattern is the
   HDR one: `lean/SipkitProofs/Hdr.lean` defines the construction,
   `lean/HdrFixture.lean` (`lake exe hdr-fixture`) writes
   `fixtures/hdr-2.0-lean.json`, and `lean_fixture_matches` in
   `crates/sipkit/tests/hdr.rs` checks `hdr_uniform` against it. If you
   change a Lean definition that feeds a fixture, regenerate the fixture
   and commit it with the change.
4. **Label the coverage.** Every Lean module's header states, in three
   labelled sections, what is **proven**, what is a **stated
   specification** (the property the Rust tests check, with the reason a
   full proof is out of reach), and what stays **test-pinned**. Never
   present a stated spec as a proof, and never present a real-arithmetic
   bound as a floating-point one.
5. **The honest boundary.** Lean proves mathematical facts in isolation;
   it does **not** verify the Rust code — there is no Rust→Lean
   extraction here. The LDD link is the spec plus, where computable, a
   Lean-generated fixture the Rust tests read. Where a full proof is out
   of reach, state the property as the tested specification and prove
   the surrounding algebra.

## What a proof PR may change

- Lean files under `lean/`, and docs.
- Rust **test wiring only** — and only where that wiring reads a
  Lean-generated fixture (rule 3). Do not change Rust implementation
  code in a proof PR.
- All Rust tests must stay green, plus `cargo fmt` and `cargo clippy`
  clean.

## Running the checks

```sh
# Lean (elan; toolchain pinned in lean/lean-toolchain)
cd lean && lake exe cache get   # once, for the Mathlib build cache
lake build                      # builds the SipkitProofs lib
lake exe hdr-fixture ../fixtures/hdr-2.0-lean.json   # regenerate the HDR fixture

# Rust / TS
pnpm test                       # cargo test --workspace, pnpm -r test, lake build
pnpm run lint                   # rustfmt, clippy -D warnings, tsc --noEmit
```

`hdr-fixture` is a Lake target, not a default target: building it
natively links Mathlib, which would make every CI `lake build` compile
hundreds of C objects. CI checks the lib and the committed fixture;
the generator runs on demand, locally.

## Pull requests

Open a PR by default when a branch is done and green; merging is the
maintainer's call. One module per commit where the work splits that way.
