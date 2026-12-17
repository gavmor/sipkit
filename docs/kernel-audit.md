# sipkit kernel audit: integer / float / IO classification

Scope of the classification baseline: every `fn` in `crates/sipkit/src/*.rs` at `main` @ `13b5159` (merge of PR #28). No code was changed; this file is the only addition.
Task: t_fc940ab1 (parent t_a3930ea7, consumer t_f9973033). The numeric model is untouched: every `f64` stays `f64`.

This revision refreshes the conclusions against `main` @ `416ff32`. The baseline counts, findings and function table describe `13b5159`; "Outcome at current main" records what landed since. Where they disagree, the outcome wins.

## How to read this

| Class | Meaning |
| --- | --- |
| **A** | integer-only: no `f32`/`f64` in the signature or body, no serde, no system RNG |
| **B** | touches `f64` with float arithmetic, comparison, `is_finite`, or int<->float conversion |
| **B-t** | `f64` only *in transit*: appears in a type or is bit-reinterpreted (`to_bits`), no float arithmetic. Still cannot enter a core that must contain no `f64` token |
| **C** | serde / JSON / system RNG (`getrandom`) / string-keyed plumbing for them |
| `X+Y` | mixed. The **Seam** column says where to cut |

Extractability is judged against the stated target of t_f9973033: `sipkit-core` has **no normal dependencies** and `grep -rnE 'f32|f64' crates/sipkit-core` must print nothing (doc comments count). `std` (`Vec`, `String`, `core::fmt`) is allowed; nothing says it must be `no_std`.

The Anneal column is a **prediction** from `docs/alpha.md` (google/anneal `main`, fetched 2026-12-08), not a run; the follow-up result is in "Outcome at current main". Per that doc: Profile v1 = integer/bool/char scalars only (refuses references, slices, structs, arrays, enums with payloads, float casts); Profile v2 (experimental) adds borrowed slices, structs, payload enums, `Result`/`Option`, owned `Vec<T>` handles and `to_le_bytes`/`checked_*`/`wrapping_*` contracts. `Vec::push`/`extend_from_slice`, `format!` and `HashSet` are not in the listed contracts or are refused, so such functions are marked unverified/ineligible.

## Outcome at current main (`416ff32`)

- **Integer core extracted (#31).** `crates/sipkit-core` now contains `hdr`, `seeds` and `bytes`, with no `[dependencies]` and no `f32`/`f64` token. `sipkit::hdr` re-exports `HdrSeeds`, `MAX_SEED` and `HdrError` and keeps `hdr_uniform`/`hdr_fill` as thin float wrappers; `copula.rs`, `sip.rs` and `slurp.rs` import the core helpers.
- **Content hashing removed (#27).** `content_hash.rs`, `ContentHash`, `hash_trials`, `Sip::content_hash`, `Slurp::content_hash`, the `push_*` helpers, `canonical_trial_bytes` and `digest` are gone, and the two old `DOMAIN` constants were removed or replaced by the core `COHERENCE_DOMAIN`. No production caller remained; Jug fingerprints exact stored bytes with Web Crypto. The baseline rows in `content_hash.rs` and the content-hash methods are historical.
- **Coherence display fixed (#37).** `CoherenceId::to_hex` is now plain lowercase hex of `self.0` (`hex_encode(&self.0)`): no double SHA-256 and no `sha256_hex`. The type still lives in `sipkit`; `sha2` is no longer a reason it cannot move, though moving it would also move `Debug`/`Display` with it (orphan rule). It is not in `sipkit-core` at this commit.
- **Seeds and Anneal helpers (#32).** `sipkit_core::seeds` has `shared_seed_set`, `seed_sets_overlap` and `var_ranges_overlap`; `hdr` has `bits_scalar`. Empty half-open ranges return `false`. Anneal specs live under `crates/sipkit-core/anneal/`: `var_ranges_overlap` has a machine-checked proof (`[SCOPED] VERIFIED` in `cargo anneal verify`), while `bits_scalar` has a spec only.
- **New code after the baseline.** `crates/sipkit/src/convert.rs` (stored-array to virtual-SLURP conversion) and `lib.rs::sort_finite` were added after the audit. They are numeric/float work and stay in `sipkit`; they are not rows in the baseline table below.

## Findings (baseline `13b5159`)

1. **164 functions** in src (plus 68 test-module functions, listed in the appendix) at this baseline. Classes: C = 46, B = 38, B-t = 31, A = 26, C+B-t = 8, A+B-t = 7, A+B = 4, C+B = 2, A+C = 1, B+C = 1.
2. **The extractable core is small.** 15 functions are extractable as written; 11 more have an integer-only part reachable through a seam (below). Everything else is f64 maths (`copula`, `fit`, `metalog`, `normal`, `rank`, `lookup`, `Sip` arithmetic) or serde/JSON (`slurp.rs` import/export; `slurp.rs` alone is 2093 of 4867 lines, 43%).
3. **The HDR PRNG is the one big win, and it is a one-line seam.** `Offsets::uniform` is pure `u64` arithmetic up to `bits`, then a single float line `(bits as f64 + 0.5) / TWO_32`. `lean/SipkitProofs/Hdr.lean` already specifies the integer half as `hdrUniformNat` (:80) and the float half as `hdrUniformRat` (:87), so the cut matches the existing spec. `hdr.rs` mentions `f64` on exactly 5 lines (evidence below).
4. **There is no integer 'lookup/indexing' to extract.** `lookup.rs` is an `f64` step function over `(f64, f64)` pairs. The `PM_Index` / `Index` rng in `slurp.rs` is a JSON string, not an indexing routine. The brief's 'lookup/indexing' category is empty in this crate.
5. **'Hashing glue' extracted only as byte canonicalisation — and the content-hash API was later removed entirely.** SHA-256 itself is `sha2` (a normal dependency, and hand-rolling it is ruled out by #15), so every `digest(...)` call stayed in sipkit. The baseline proposed moving `push_u32/u64/str`, `canonical_stored_bytes`, a new `canonical_virtual_prefix`, `hex_encode` and `ContentHash`. Before extraction landed, #27 removed the content-hash API because no production caller remained; #31 therefore moved only the coherence-id byte helpers (`COHERENCE_DOMAIN`, `canonical_stored_bytes`, `canonical_virtual_prefix`, `hex_encode`, `hex_decode_32`). `sha2` stays in sipkit for `CoherenceId::for_virtual` and `fresh_stored`.
6. **`CoherenceId` was originally blocked by `to_hex` hashing the id twice; #37 removed that blocker.** At the baseline, `to_hex` was SHA-256 of the id then hex (a one-way display hash) and needed `sha2`, while `Debug`/`Display` call it; inherent and trait impls must live with the type (orphan rule). #37 changed `to_hex` to plain lowercase hex of `self.0`, so there is no double hash and no `sha256_hex`. The type still lives in sipkit at `416ff32`; moving it would also move `Debug`/`Display`, but no such move is in this audit.
7. **Re-export kept the API (#31).** `HdrError` moving to core left `From<HdrError> for CopulaError/SipError/SlurpError` valid in sipkit (the target types are local). `sipkit-wasm` imports `sipkit::hdr::{HdrSeeds, MAX_SEED, hdr_fill, hdr_uniform}`; the `pub use` in `sipkit::hdr` keeps that working.
8. **Seed-step triplication (observation, no action proposed).** `var_id + i` is derived in `copula.rs::sample_uniforms` (checked, returns `HdrError`), and unchecked in `slurp.rs::draw_group_marginals`, `derive_group_marginal_id`, and `build_rng_nodes`. The checked `dim_seeds` is the function extracted to core; the unchecked sites remain in sipkit as-is because changing them would change overflow semantics in unreachable-by-validation cases.

### `sipkit-core` contents as implemented (#31, #32)

| Module | Contents at `416ff32` |
| --- | --- |
| `hdr` | `MAX_SEED`, `K`, `HdrSeeds`, `HdrError` (+`Display`, `Error`), `check`, `check_seeds`, `Offsets` + `Offsets::new`/`Offsets::bits`, `bits_scalar`, `hdr_bits`, `check_window`, `dim_seeds` |
| `bytes` | `COHERENCE_DOMAIN`, `hex_encode`, `hex_decode_32`, `canonical_stored_bytes`, `canonical_virtual_prefix` |
| `seeds` | `shared_seed_set`, `SeedSetMismatch`, `seed_sets_overlap`, `var_ranges_overlap` |

Stays in sipkit: `TWO_32`, `hdr_uniform`/`hdr_fill` (thin float wrappers over the core), `CoherenceId` (+ `for_virtual`, `fresh_stored`, `to_hex`), every error enum except `HdrError`, `lib.rs::sort_finite`, `convert.rs`, and all of `metalog/normal/copula/fit/rank/lookup/sip/slurp` logic (including JSON/serde and `sha2`/`getrandom` calls).

The baseline proposal also listed the content-hash module (`push_u32/u64/str`, `push_metalog/correlation`, `canonical_trial_bytes`, `digest`, `hash_trials`, `ContentHash`) and two `DOMAIN` constants. #27 removed the content-hash API before #31 landed; those items do not exist at `416ff32`. The core byte module keeps only the coherence-id plumbing listed above.

### Anneal eligibility at baseline and follow-up

At `416ff32`, `crates/sipkit-core/anneal/` holds a machine-checked proof for `var_ranges_overlap` and a spec-only entry for `bits_scalar`. The bullets below remain the audit's baseline prediction that led to those pilots.

- **v1 (scalar-only) candidates, after the seam:** `Offsets::bits` re-shaped as `(counter, o1, o2: u64) -> u64`, and the two offset formulas as `(v, e, s3, s4: u64) -> u64`. All are `u64` `+ * %` with constant divisors (the `K % (x*4658 + 7450581)` divisor is provably nonzero), so Anneal would need the same domain facts Lean has: `hdr_intermediates_lt_two_pow_53` (Hdr.lean:124) for the overflow obligations. These were the natural pilot for t_a3930ea7 step 4.
- **v2 candidates:** anything taking `&HdrSeeds`, returning `Result<_, HdrError>` (payload enum with `&'static str`), or `&[HdrSeeds]` (`check`, `check_seeds`, `Offsets::new`, `shared_seed_set`).
- **Not eligible as written:** `hex_encode` and the `fmt` impls (`format_args!`), `HashSet`-based `check_unique_names`, all `Vec<u8>` builders (`Vec` growth ops are not in the alpha.md contract list; treat as unverified), and anything calling `sha2`.
- Unverified: whether `From<u32> for u64` (`u64::from(x)`) is a supported call. `as u64` (IntToInt) is. The Rust uses `u64::from` in `hdr.rs`.

## Function table

The table is the baseline inventory at `13b5159`, kept as the audit record. Rows in `content_hash.rs`, `Sip::content_hash`, `Slurp::content_hash`, `sha256_hex`, `CoherenceId::to_hex`, and the old `push_*`/`ContentHash` items no longer describe current main; see "Outcome at current main". Line numbers refer to `13b5159`.

Source order within each file. `Vis` is the declared visibility. Signatures are copied from the source by script, not retyped.

### `content_hash.rs`

| Function | Line | Vis | Signature | Class | Deps / external crates | Extractable to sipkit-core | Anneal alpha (predicted) | Seam / notes |
| --- | ---: | --- | --- | --- | --- | --- | --- | --- |
| `push_u32` | 68 | pub(crate) | `fn push_u32(b: &mut Vec<u8>, v: u32)` | A | std `Vec<u8>`; `u32::to_le_bytes` | Y: pure LE byte plumbing | v2? Vec growth ops not in alpha.md contract list |  |
| `push_u64` | 73 | pub(crate) | `fn push_u64(b: &mut Vec<u8>, v: u64)` | A | std `Vec<u8>`; `u64::to_le_bytes` | Y: pure LE byte plumbing | v2? Vec growth ops not in alpha.md contract list |  |
| `push_f64` | 80 | pub(crate) | `fn push_f64(b: &mut Vec<u8>, v: f64)` | B-t | std `Vec<u8>`; `f64::to_bits` | N: `f64` in signature (core must contain no `f64` token) | no: f64 | Only op is `to_bits` (bit reinterpret). Seam: sipkit keeps a one-line wrapper `push_u64(b, v.to_bits())`; byte output identical. |
| `push_str` | 85 | pub(crate) | `fn push_str(b: &mut Vec<u8>, s: &str)` | A | std `Vec<u8>`, `&str` | Y: u64 length prefix + bytes | v2? Vec growth ops not in alpha.md contract list | `s.len() as u64` is int->int. |
| `push_metalog` | 92 | pub(crate) | `fn push_metalog(b: &mut Vec<u8>, m: &Metalog)` | B-t | `Metalog`, `push_f64` | N: `Metalog` carries `f64` | no: f64 | Stays. Integer tags (`unbounded\0` etc.) are not worth a seam. |
| `push_correlation` | 117 | pub(crate) | `fn push_correlation(b: &mut Vec<u8>, correlation: Option<&[Vec<f64>]>)` | B-t | std `Vec<u8>`; `f64` matrix | N: `f64` matrix input | no: f64 | Stays; built from core `push_u64`. `sip.rs::canonical_virtual_bytes` re-implements the identical `none`/`gauss` encoding inline. |
| `canonical_trial_bytes` | 135 | private | `fn canonical_trial_bytes(trials: &[f64]) -> Vec<u8>` | B-t | `DOMAIN`, `push_*` | N: `&[f64]` input | no: f64 | Header (domain, `sip\0`, count) is integer; per-trial `push_f64` stays in sipkit. |
| `digest` | 147 | pub(crate) | `fn digest(bytes: &[u8]) -> ContentHash` | A | `sha2::Sha256` | N: needs `sha2` (core has no normal deps; hand-rolled SHA-256 is ruled out by #15) | no: external crate | Logic is one call. Stays in sipkit; would build the core `ContentHash` via `from_bytes` (today it uses the private tuple field). |
| `hash_trials` | 155 | pub | `fn hash_trials(trials: &[f64]) -> ContentHash` | B-t | `digest`, `canonical_trial_bytes` | N: `&[f64]` + `sha2` | no: f64 |  |
| `ContentHash::as_bytes` | 168 | pub | `fn as_bytes(&self) -> &[u8; 32]` | A | none | Y with `ContentHash` | v2 (structs/slices/enums) | Returns `&[u8; 32]`. |
| `ContentHash::from_bytes` | 175 | pub | `fn from_bytes(bytes: [u8; 32]) -> Self` | A | none | Y with `ContentHash` | v2 (structs/slices/enums) |  |
| `ContentHash::to_hex` | 180 | pub | `fn to_hex(&self) -> String` | A | `hex_encode` (sip.rs) | Y with `ContentHash` once `hex_encode` moves | no: `format_args!`/fmt machinery refused |  |
| `fmt::Debug for ContentHash::fmt` | 186 | trait impl | `fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result` | A | `core::fmt`, `to_hex` | Y: trait impl must live with the type (orphan rule) | no: `format_args!`/fmt machinery refused |  |
| `fmt::Display for ContentHash::fmt` | 192 | trait impl | `fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result` | A | `core::fmt`, `to_hex` | Y: trait impl must live with the type (orphan rule) | no: `format_args!`/fmt machinery refused |  |

### `copula.rs`

| Function | Line | Vis | Signature | Class | Deps / external crates | Extractable to sipkit-core | Anneal alpha (predicted) | Seam / notes |
| --- | ---: | --- | --- | --- | --- | --- | --- | --- |
| `fmt::Display for CopulaError::fmt` | 76 | trait impl | `fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result` | B-t | `core::fmt` | N: variants carry `f64` | no: f64 |  |
| `From<HdrError> for CopulaError::from` | 120 | trait impl | `fn from(e: HdrError) -> Self` | B-t | `HdrError` | N: target type carries `f64` | no: f64 | Stays valid when `HdrError` moves to core (orphan rule satisfied: `CopulaError` is local). |
| `check_square` | 127 | private | `fn check_square(matrix: &[Vec<f64>]) -> Result<usize, CopulaError>` | B | std `Vec` | N: `is_finite`, `abs`, `> 1e-10` | no: f64 |  |
| `cholesky` | 172 | pub | `fn cholesky(matrix: &[Vec<f64>]) -> Result<Vec<Vec<f64>>, CopulaError>` | B | `check_square`, std `Vec<Vec<f64>>` | N: float recurrence, `sqrt` | no: f64 |  |
| `cholesky_flat` | 208 | pub | `fn cholesky_flat(flat: &[f64], dim: usize) -> Result<Vec<f64>, CopulaError>` | B | `cholesky` | N: `&[f64]` | no: f64 | `dim * dim` length check is integer; trivial. |
| `lower_mat_vec` | 219 | private | `fn lower_mat_vec(l: &[Vec<f64>], x: &[f64]) -> Vec<f64>` | B | std iterators | N: float dot products | no: f64 |  |
| `correlated_uniforms` | 236 | pub | `fn correlated_uniforms(l: &[Vec<f64>], uniforms: &[f64]) -> Result<Vec<f64>, CopulaError>` | B | `normal_quantile`, `normal_cdf`, `distrs`, `libm` | N: float formulas | no: f64 |  |
| `GaussianCopula::new` | 276 | pub | `fn new(correlation: Vec<Vec<f64>>, marginals: Vec<Metalog>) -> Result<Self, CopulaError>` | B | `check_square`, `cholesky`, `Metalog` | N: float validation + factorisation | no: f64 |  |
| `GaussianCopula::correlation` | 306 | pub | `fn correlation(&self) -> &[Vec<f64>]` | B-t | none | N: returns `&[Vec<f64>]` | no: f64 |  |
| `GaussianCopula::marginals` | 310 | pub | `fn marginals(&self) -> &[Metalog]` | B-t | none | N: returns `&[Metalog]` | no: f64 |  |
| `GaussianCopula::factor` | 314 | pub | `fn factor(&self) -> &[Vec<f64>]` | B-t | none | N: returns `&[Vec<f64>]` | no: f64 |  |
| `GaussianCopula::sample_uniforms` | 319 | pub | `fn sample_uniforms(&self, counter: u32, seeds: &HdrSeeds) -> Result<Vec<f64>, CopulaError>` | **A+B** | `hdr_uniform`, `correlated_uniforms` | N as written; integer part Y via seam | no: f64 | SEAM: the per-dimension seed step (`var_id.checked_add(i as u32)` -> `HdrError::SeedOutOfRange`, then `..*seeds`) is integer-only. Extract `dim_seeds(&HdrSeeds, i: usize) -> Result<HdrSeeds, HdrError>` to core; the `hdr_uniform` + copula call stay. |
| `GaussianCopula::sample` | 338 | pub | `fn sample(&self, counter: u32, seeds: &HdrSeeds) -> Result<Vec<f64>, CopulaError>` | B | `sample_uniforms`, `Metalog::quantile` | N: float | no: f64 |  |
| `GaussianCopula::sample_many` | 349 | pub | `fn sample_many(&self, first_counter: u32, count: usize, seeds: &HdrSeeds) -> Result<Vec<Vec<f64>>, CopulaError>` | B | `sample` | N: returns `Vec<Vec<f64>>` | no: f64 | Counter arithmetic `first_counter + t as u32` is plain unchecked u32 addition; no seam worth taking. |

### `fit.rs`

| Function | Line | Vis | Signature | Class | Deps / external crates | Extractable to sipkit-core | Anneal alpha (predicted) | Seam / notes |
| --- | ---: | --- | --- | --- | --- | --- | --- | --- |
| `fmt::Display for FitError::fmt` | 38 | trait impl | `fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result` | B-t | `core::fmt` | N: variants carry `f64` | no: f64 |  |
| `solve_cholesky` | 75 | private | `fn solve_cholesky(l: &[Vec<f64>], b: &[f64]) -> Result<Vec<f64>, FitError>` | B | `forward_substitute`, `back_substitute` | N: float | no: f64 |  |
| `forward_substitute` | 81 | private | `fn forward_substitute(l: &[Vec<f64>], b: &[f64]) -> Result<Vec<f64>, FitError>` | B | std `Vec` | N: float | no: f64 |  |
| `back_substitute` | 99 | private | `fn back_substitute(l: &[Vec<f64>], z: &[f64]) -> Result<Vec<f64>, FitError>` | B | std `Vec` | N: float | no: f64 |  |
| `transform_value` | 115 | private | `fn transform_value(bounds: MetalogBounds, x: f64, index: usize) -> Result<f64, FitError>` | B | `MetalogBounds` | N: `ln`, compares | no: f64 |  |
| `check_unique_probabilities` | 144 | private | `fn check_unique_probabilities(points: &[(f64, f64)]) -> Result<(), FitError>` | B | std sort | N: `partial_cmp`/`==` on f64 | no: f64 |  |
| `fit_from_quantiles` | 180 | pub | `fn fit_from_quantiles(points: &[(f64, f64)], terms: usize, bounds: MetalogBounds) -> Result<Metalog, FitError>` | B | `cholesky`, `basis_row`, `Metalog::new` | N: float least squares | no: f64 | The `MIN_TERMS..=MAX_TERMS` check is integer but one line; no seam. |

### `hdr.rs`

| Function | Line | Vis | Signature | Class | Deps / external crates | Extractable to sipkit-core | Anneal alpha (predicted) | Seam / notes |
| --- | ---: | --- | --- | --- | --- | --- | --- | --- |
| `fmt::Display for HdrError::fmt` | 28 | trait impl | `fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result` | A | `core::fmt` | Y with `HdrError` | no: `format_args!`/fmt machinery refused | `impl std::error::Error for HdrError` (no fn) moves too; `core::error::Error` is available at rust-version 1.95. |
| `check` | 42 | private | `fn check(name: &'static str, value: u64) -> Result<(), HdrError>` | A | `HdrError`, `MAX_SEED` | Y: range predicate | v2 (structs/slices/enums) | Returns `Result<(), HdrError>` with `&'static str` payload: v1 refuses references/payload enums. |
| `check_seeds` | 50 | pub(crate) | `fn check_seeds(seeds: &HdrSeeds) -> Result<(), HdrError>` | A | `check`, `HdrSeeds` | Y: `pub(crate)` -> `pub` in core (slurp.rs imports it) | v2 (structs/slices/enums) |  |
| `Offsets::new` | 65 | private | `fn new(s: &HdrSeeds) -> Self` | A | `u64::from`, `HdrSeeds` | Y: u64 linear combinations of the seeds | v2 (structs/slices/enums) | Matches Lean `hdrOffset1`/`hdrOffset2` (lean/SipkitProofs/Hdr.lean:57-63). A scalar-signature variant `(v,e,s3,s4: u64) -> u64` would be v1; `u64::from` calls vs `as u64`: support for `From` calls not confirmed in alpha.md, `as` (IntToInt) is. |
| `Offsets::uniform` | 80 | private | `fn uniform(self, counter: u64) -> f64` | **A+B** | `K`, `TWO_32` | Integer core Y via seam; float step N | no: f64 | SEAM (the main one): hdr.rs lines 81-85 (`x1,t1,x2,t2,bits`) are pure u64 and equal Lean `hdrBits`/`hdrT*`/`hdrX*` (Hdr.lean:65-77, `hdrUniformNat` :80). Only line 86 `(bits as f64 + 0.5) / TWO_32` is float (Lean `hdrUniformRat` :87). Extract `Offsets::bits(self, counter: u64) -> u64` (keep `#[inline]`) to core; sipkit `uniform` = `(bits as f64 + 0.5) / TWO_32`. `TWO_32` stays in sipkit. Bit-for-bit identical. |
| `hdr_uniform` | 91 | pub | `fn hdr_uniform(counter: u32, seeds: &HdrSeeds) -> Result<f64, HdrError>` | **A+B** | `check`, `check_seeds`, `Offsets` | N as written (returns `f64`); validation Y via seam | no: f64 | SEAM: split into core `hdr_bits(counter: u32, &HdrSeeds) -> Result<u64, HdrError>` (validation + `bits`) and sipkit `hdr_uniform` = bits -> f64. |
| `hdr_fill` | 99 | pub | `fn hdr_fill(seeds: &HdrSeeds, first_counter: u32, out: &mut [f64]) -> Result<(), HdrError>` | **A+B** | `check`, `check_seeds`, `Offsets` | N as written (`&mut [f64]`); window validation Y via seam | no: f64 | SEAM: lines 100-107 (seeds, `first_counter`, last counter via `checked_sub`/`saturating_add`) are integer-only: extract `check_window(&HdrSeeds, first_counter: u32, len: usize) -> Result<(), HdrError>`. The `out.iter_mut()` loop writing `f64` stays in sipkit, calling core `bits`. |

### `lookup.rs`

| Function | Line | Vis | Signature | Class | Deps / external crates | Extractable to sipkit-core | Anneal alpha (predicted) | Seam / notes |
| --- | ---: | --- | --- | --- | --- | --- | --- | --- |
| `eval_discrete_lookup` | 14 | pub | `fn eval_discrete_lookup(u: f64, table: &[(f64, f64)]) -> f64` | B | none (std only) | N: `f64` cutoffs/values/compare; no integer part | no: f64 | Brief expected integer 'lookup/indexing'; there is none here. This is an f64 step-function over `(f64, f64)` pairs. Stays whole. |

### `metalog.rs`

| Function | Line | Vis | Signature | Class | Deps / external crates | Extractable to sipkit-core | Anneal alpha (predicted) | Seam / notes |
| --- | ---: | --- | --- | --- | --- | --- | --- | --- |
| `fmt::Display for MetalogError::fmt` | 35 | trait impl | `fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result` | B-t | `core::fmt` | N: variants carry `f64` | no: f64 |  |
| `finite_bound` | 65 | private | `fn finite_bound(b: f64) -> Result<f64, MetalogError>` | B | none | N: `is_finite` | no: f64 |  |
| `Metalog::new` | 74 | pub | `fn new(coefficients: Vec<f64>, bounds: MetalogBounds) -> Result<Self, MetalogError>` | B | `finite_bound`, std `Vec<f64>` | N: finiteness + `lower >= upper` | no: f64 | Term-count check is integer; one line, no seam. |
| `Metalog::coefficients` | 105 | pub | `fn coefficients(&self) -> &[f64]` | B-t | none | N: `&[f64]` | no: f64 |  |
| `Metalog::bounds` | 109 | pub | `fn bounds(&self) -> &MetalogBounds` | B-t | none | N: `MetalogBounds` carries `f64` | no: f64 |  |
| `Metalog::quantile` | 114 | pub | `fn quantile(&self, y: f64) -> f64` | B | `basis_sum`; `f64::exp` | N: float formula | no: f64 |  |
| `Metalog::basis_sum` | 129 | private | `fn basis_sum(&self, y: f64) -> f64` | B | `basis_row` | N: float | no: f64 |  |
| `basis_row` | 146 | pub | `fn basis_row(y: f64, out: &mut [f64])` | B | `ln`, `ln_1p` | N: float basis | no: f64 | The `while j < out.len()` index stepping is integer but inseparable from the float writes. |

### `normal.rs`

| Function | Line | Vis | Signature | Class | Deps / external crates | Extractable to sipkit-core | Anneal alpha (predicted) | Seam / notes |
| --- | ---: | --- | --- | --- | --- | --- | --- | --- |
| `normal_pdf` | 6 | pub | `fn normal_pdf(x: f64) -> f64` | B | std `exp`, `sqrt` | N: float | no: f64 |  |
| `normal_cdf` | 18 | pub | `fn normal_cdf(x: f64) -> f64` | B | `libm::erfc` | N: float; external crate `libm` | no: f64 |  |
| `normal_quantile` | 30 | pub | `fn normal_quantile(p: f64) -> f64` | B | `distrs::Normal::ppf` | N: float; external crate `distrs` | no: f64 |  |

### `rank.rs`

| Function | Line | Vis | Signature | Class | Deps / external crates | Extractable to sipkit-core | Anneal alpha (predicted) | Seam / notes |
| --- | ---: | --- | --- | --- | --- | --- | --- | --- |
| `fmt::Display for RankError::fmt` | 45 | trait impl | `fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result` | A | `core::fmt` | N: integer-only (usize fields) but only consumer is f64 rank code; no reason to move | n/a |  |
| `ranks` | 63 | private | `fn ranks(xs: &[f64]) -> Vec<f64>` | B | std sort, `partial_cmp` | N: float compare + average ranks | no: f64 |  |
| `pearson` | 84 | private | `fn pearson(a: &[f64], b: &[f64]) -> f64` | B | `sqrt`, `powi` | N: float | no: f64 |  |
| `is_constant` | 98 | private | `fn is_constant(xs: &[f64]) -> bool` | B | none | N: f64 `==` | no: f64 |  |
| `spearman` | 106 | pub | `fn spearman(a: &Sip, b: &Sip) -> Result<f64, RankError>` | B | `Sip`, `ranks`, `pearson` | N: float | no: f64 |  |
| `spearman_matrix` | 124 | pub | `fn spearman_matrix(sips: &[&Sip]) -> Result<Vec<Vec<f64>>, RankError>` | B | `spearman` | N: float | no: f64 |  |

### `sip.rs`

| Function | Line | Vis | Signature | Class | Deps / external crates | Extractable to sipkit-core | Anneal alpha (predicted) | Seam / notes |
| --- | ---: | --- | --- | --- | --- | --- | --- | --- |
| `canonical_stored_bytes` | 101 | private | `fn canonical_stored_bytes(random: &[u8; 16]) -> Vec<u8>` | A | std `Vec<u8>`, `DOMAIN` | Y: `[u8;16]` -> canonical bytes | v2? Vec growth ops not in alpha.md contract list | Preimage for `fresh_stored`; the RNG draw itself stays in sipkit. |
| `canonical_virtual_bytes` | 113 | private | `fn canonical_virtual_bytes(seeds: &HdrSeeds, first_counter: u32, correlation: Option<&[Vec<f64>]>) -> Vec<u8>` | **A+B-t** | `DOMAIN`, std `Vec<u8>`; `f64::to_bits` | Prefix Y via seam; matrix tail N | no: f64 | SEAM: lines 119-125 (domain, `virtual\0`, four seed u32 LE, first counter) are integer-only: extract `canonical_virtual_prefix(&HdrSeeds, u32) -> Vec<u8>`. Tail (`none\0` / `gauss\0` + dims + `to_bits` entries) is byte-identical to `content_hash::push_correlation`; keep it in sipkit and append. Digest unchanged. |
| `hex_encode` | 143 | pub(crate) | `fn hex_encode(bytes: &[u8]) -> String` | A | `format!("{byte:02x}")`, std `String` | Y: byte -> hex | no: `format_args!`/fmt machinery refused | `pub(crate)`; used by content_hash, slurp, `sha256_hex`. Anneal-ineligible as written (`format!`); rewriting it is a code change, out of scope. |
| `sha256_hex` | 147 | private | `fn sha256_hex(bytes: &[u8]) -> String` | A | `sha2::Sha256`, `hex_encode` | N: needs `sha2` | no: external crate | Only caller is `CoherenceId::to_hex`. |
| `CoherenceId::for_virtual` | 163 | pub | `fn for_virtual(seeds: &HdrSeeds, first_counter: u32, copula: Option<&GaussianCopula>) -> Self` | **A+B-t** | `sha2`, `canonical_virtual_bytes`, `GaussianCopula::correlation` | N: `sha2` + `GaussianCopula`; byte builder Y via seam | no: external crate | SEAM: bytes builder (see `canonical_virtual_bytes`) -> core; the `Sha256::digest(..).into()` call stays in sipkit. |
| `CoherenceId::fresh_stored` | 177 | pub | `fn fresh_stored() -> Result<Self, SipError>` | C | `getrandom::fill`, `sha2` | N: system RNG + `sha2` | no: external crate | IO. Core can supply `canonical_stored_bytes` only. |
| `CoherenceId::as_bytes` | 184 | pub | `fn as_bytes(&self) -> &[u8; 32]` | A | none | N: type stays in sipkit (see `to_hex`) | v2 (structs/slices/enums) | Y in isolation; blocked as a unit: inherent impls cannot be split across crates. |
| `CoherenceId::from_bytes` | 191 | pub | `fn from_bytes(bytes: [u8; 32]) -> Self` | A | none | N: type stays in sipkit (see `to_hex`) | v2 (structs/slices/enums) | As above. |
| `CoherenceId::to_hex` | 196 | pub | `fn to_hex(&self) -> String` | A | `sha256_hex` -> `sha2` | N: needs `sha2`; **blocks moving the type** | no: external crate | `to_hex` is SHA-256-of-the-id then hex (a one-way display hash, documented at slurp.rs:2071), not hex of the bytes. Because it needs `sha2`, and `Debug`/`Display` call it, `CoherenceId` cannot move to a dep-free core (orphan rule forbids leaving the trait impls behind). Changing `to_hex` would be a behaviour change; not proposed. |
| `fmt::Debug for CoherenceId::fmt` | 202 | trait impl | `fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result` | A | `core::fmt`, `to_hex` | N: follows `to_hex` | no: external crate |  |
| `fmt::Display for CoherenceId::fmt` | 208 | trait impl | `fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result` | A | `core::fmt`, `to_hex` | N: follows `to_hex` | no: external crate |  |
| `fmt::Display for SipError::fmt` | 254 | trait impl | `fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result` | B-t | `core::fmt`, `getrandom::Error` | N: variants carry `f64`, `getrandom::Error` | no: f64 |  |
| `From<getrandom::Error> for SipError::from` | 287 | trait impl | `fn from(e: getrandom::Error) -> Self` | C | `getrandom` | N: external crate | no: external crate |  |
| `From<HdrError> for SipError::from` | 293 | trait impl | `fn from(e: HdrError) -> Self` | B-t | `HdrError` | N: target type carries `f64` | no: f64 | Stays valid when `HdrError` moves to core. |
| `From<CopulaError> for SipError::from` | 299 | trait impl | `fn from(e: CopulaError) -> Self` | B-t | `CopulaError` | N: carries `f64` | no: f64 |  |
| `Sip::validate_trials` | 318 | pub(crate) | `fn validate_trials(trials: &[f64]) -> Result<(), SipError>` | B | none | N: `is_finite` | no: f64 |  |
| `Sip::new` | 330 | pub | `fn new(trials: Vec<f64>, coherence: CoherenceId) -> Result<Self, SipError>` | B | `validate_trials`, sort via `partial_cmp` | N: float | no: f64 |  |
| `Sip::draw` | 345 | pub | `fn draw(metalog: &Metalog, seeds: &HdrSeeds, first_counter: u32, count: usize) -> Result<Self, SipError>` | B | `hdr_fill`, `Metalog::quantile`, `CoherenceId::for_virtual` | N: float draw | no: f64 | Uses the `hdr_fill` seam transitively; no change here. |
| `Sip::draw_copula` | 363 | pub | `fn draw_copula(copula: &GaussianCopula, dim: usize, seeds: &HdrSeeds, first_counter: u32, count: usize) -> Result<Self, SipError>` | B | `GaussianCopula::sample_many`, `for_virtual` | N: float | no: f64 |  |
| `Sip::coherent_set` | 385 | pub | `fn coherent_set(members: Vec<Vec<f64>>) -> Result<Vec<Sip>, SipError>` | **B+C** | `CoherenceId::fresh_stored` (`getrandom`) | N: f64 members + system RNG | no: f64 |  |
| `Sip::trials` | 406 | pub | `fn trials(&self) -> &[f64]` | B-t | none | N: `&[f64]` | no: f64 |  |
| `Sip::trial_count` | 411 | pub | `fn trial_count(&self) -> usize` | B-t | none | N: `Sip` carries `f64`; body is `Vec::len` | no: f64 |  |
| `Sip::coherence` | 416 | pub | `fn coherence(&self) -> CoherenceId` | B-t | `CoherenceId` | N: `Sip` carries `f64` | no: f64 |  |
| `Sip::content_hash` | 426 | pub | `fn content_hash(&self) -> ContentHash` | B-t | `hash_trials` | N: `f64` trials | no: f64 |  |
| `Sip::percentile` | 433 | pub | `fn percentile(&self, p: f64) -> Result<f64, SipError>` | B | none | N: `ceil`, `as usize` float->int cast | no: f64 | Float->int cast is the numeric-model boundary; stays. |
| `Sip::check_coherent` | 444 | private | `fn check_coherent(&self, other: &Self) -> Result<(), SipError>` | B-t | `SipError`, `CoherenceId` | N: error type carries `f64`; type stays in sipkit | no: f64 | Integer predicate (`len ==`, id `==`); two lines, no seam. |
| `Sip::binary_op` | 465 | private | `fn binary_op<F>(&self, other: &Self, op: F) -> Result<Self, SipError> where F: Fn(f64, f64) -> f64,` | B | closure `Fn(f64, f64) -> f64` | N: float | no: f64 |  |
| `Sip::add` | 481 | pub | `fn add(&self, other: &Self) -> Result<Self, SipError>` | B | `binary_op` | N: float | no: f64 |  |
| `Sip::sub` | 486 | pub | `fn sub(&self, other: &Self) -> Result<Self, SipError>` | B | `binary_op` | N: float | no: f64 |  |
| `Sip::mul` | 491 | pub | `fn mul(&self, other: &Self) -> Result<Self, SipError>` | B | `binary_op` | N: float | no: f64 |  |
| `Sip::div` | 498 | pub | `fn div(&self, other: &Self) -> Result<Self, SipError>` | B | `check_coherent` | N: float, `== 0.0` | no: f64 |  |

### `slurp.rs`

| Function | Line | Vis | Signature | Class | Deps / external crates | Extractable to sipkit-core | Anneal alpha (predicted) | Seam / notes |
| --- | ---: | --- | --- | --- | --- | --- | --- | --- |
| `fmt::Display for SlurpError::fmt` | 146 | trait impl | `fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result` | C | `core::fmt`, `serde_json::Error` | N: carries `serde_json::Error` | no: external crate |  |
| `From<serde_json::Error> for SlurpError::from` | 174 | trait impl | `fn from(e: serde_json::Error) -> Self` | C | `serde_json` | N: external crate | no: external crate |  |
| `From<MetalogError> for SlurpError::from` | 180 | trait impl | `fn from(e: MetalogError) -> Self` | C | `MetalogError` | N: target carries `serde_json::Error` | no: external crate |  |
| `From<CopulaError> for SlurpError::from` | 186 | trait impl | `fn from(e: CopulaError) -> Self` | C | `CopulaError` | N: as above | no: external crate |  |
| `From<HdrError> for SlurpError::from` | 192 | trait impl | `fn from(e: HdrError) -> Self` | C | `HdrError` | N: as above | no: external crate | Stays valid when `HdrError` moves to core. |
| `From<SipError> for SlurpError::from` | 198 | trait impl | `fn from(e: SipError) -> Self` | C | `SipError` | N: as above | no: external crate |  |
| `malformed` | 203 | private | `fn malformed(msg: impl Into<String>) -> SlurpError` | C | std `String` | N: builds `SlurpError::Malformed` | no: external crate |  |
| `Provenance::new` | 218 | pub | `fn new(source: String, retrieved: String, method: String) -> Result<Self, SlurpError>` | C | std `String`; serde-derived type | N: serde struct, strings | no: external crate |  |
| `Provenance::as_string` | 232 | pub | `fn as_string(&self) -> String` | C | `format!` | N: JSON provenance string | no: external crate |  |
| `SlurpGroup::metalogs` | 260 | private | `fn metalogs(marginals: &[NamedMetalog]) -> Vec<Metalog>` | B-t | `Metalog` clone | N: `Metalog` | no: f64 |  |
| `SlurpGroup::new` | 267 | pub | `fn new(name: String, seeds: HdrSeeds, correlation: Option<Vec<Vec<f64>>>, marginals: Vec<NamedMetalog>) -> Result<Self, SlurpError>` | **A+B-t** | `check_seeds`, `GaussianCopula::new`, `MAX_SEED` | N as written; integer span check Y via seam | no: f64 | SEAM: `var_id + dims - 1 > MAX_SEED` (lines 282-288) is integer-only; extract `var_id_span_in_range(&HdrSeeds, dims: usize) -> bool` next to `dim_seeds`. Message formatting stays. |
| `SlurpGroup::var_id_range` | 301 | private | `fn var_id_range(&self) -> (u64, u64)` | A | none | N as a `&self` method (`SlurpGroup` carries `f64`); Y via seam as `(&HdrSeeds, dims: usize) -> (u64, u64)` | v2 (structs/slices/enums) | Tuple return is v2-only. |
| `SlurpGroup::copula` | 307 | private | `fn copula(&self) -> Result<Option<GaussianCopula>, SlurpError>` | B-t | `GaussianCopula::new` | N: `f64` matrix | no: f64 |  |
| `StoredSip::new` | 329 | pub | `fn new(name: String, trials: Vec<f64>, coherence: CoherenceId) -> Result<Self, SlurpError>` | B-t | `Sip::validate_trials` | N: `f64` trials | no: f64 |  |
| `Slurp::new` | 370 | pub | `fn new(name: String, version: String, provenance: Provenance, trials: usize, first_counter: u32, groups: Vec<SlurpGroup>, stored: Vec<StoredSip>) -> Result<Self, SlurpError>` | **A+B-t** | `check_unique_names`, `check_no_duplicate_seed_sets`, `MAX_SEED` | N as written; window check Y via seam | no: f64 | SEAM: `first_counter >= 1` and `first_counter + trials - 1 <= MAX_SEED` (lines 388-398) are integer-only: extract `trial_window_end(first_counter: u32, trials: usize) -> u64` (message text stays). Low value; optional. |
| `Slurp::content_hash` | 427 | pub | `fn content_hash(&self) -> ContentHash` | B-t | `push_*`, `push_metalog`, `push_correlation`, `digest`, `hash_trials` | N: hashes `f64` leaves | no: f64 | Structure is integer plumbing over `f64` leaves; leaves stay in sipkit, so the function stays whole. Uses core `push_str/u32/u64` after the split. |
| `Slurp::draw` | 462 | pub | `fn draw(&self) -> Result<Vec<DrawnSip>, SlurpError>` | B-t | `draw_n` | N: yields `Sip` | no: f64 |  |
| `Slurp::draw_n` | 467 | pub | `fn draw_n(&self, count: usize) -> Result<Vec<DrawnSip>, SlurpError>` | B-t | `draw_group_marginals`, `Sip::new` | N: yields `Sip` | no: f64 |  |
| `Slurp::draw_group` | 482 | pub | `fn draw_group(&self, name: &str, count: usize) -> Result<Vec<DrawnSip>, SlurpError>` | B-t | `draw_group_marginals` | N: yields `Sip` | no: f64 |  |
| `Slurp::group_marginal_id` | 493 | pub | `fn group_marginal_id(&self, group: &str, marginal: &str) -> Result<CoherenceId, SlurpError>` | B-t | `derive_group_marginal_id` | N: walks `SlurpGroup` | no: f64 |  |
| `check_unique_names` | 519 | private | `fn check_unique_names(groups: &[SlurpGroup], stored: &[StoredSip]) -> Result<(), SlurpError>` | **A+B-t** | std `HashSet<&str>` | N: takes `SlurpGroup`/`StoredSip`; `HashSet` | no: f64 | No f64 operation in the body; f64 enters only through the argument types. Optional seam: generic over `impl Iterator<Item=&str>`; not recommended (HashSet is refused by Anneal anyway). |
| `check_no_duplicate_seed_sets` | 542 | private | `fn check_no_duplicate_seed_sets(groups: &[SlurpGroup]) -> Result<(), SlurpError>` | **A+B-t** | `SlurpGroup::var_id_range` | N as written; predicate Y via seam | no: f64 | SEAM: extract `seed_sets_overlap(a: &HdrSeeds, a_dims: usize, b: &HdrSeeds, b_dims: usize) -> bool` (the entity/seed3/seed4 equality + interval overlap, lines 546-553). The error construction and group loop stay. |
| `check_seeds` | 566 | private | `fn check_seeds(seeds: &HdrSeeds) -> Result<(), SlurpError>` | C | `hdr::check_seeds` | N: maps to `SlurpError::Malformed(String)` | no: external crate |  |
| `draw_group_marginals` | 573 | private | `fn draw_group_marginals(group: &SlurpGroup, first_counter: u32, count: usize) -> Result<Vec<DrawnSip>, SlurpError>` | B-t | `GaussianCopula`, `Sip::draw*` | N: draws `f64` | no: f64 | Contains unchecked `var_id + i as u32` (same shape as `copula.rs::sample_uniforms`). A shared core `dim_seeds` would change checked->unchecked semantics for one of them; keep both as-is unless proven unreachable. |
| `derive_group_marginal_id` | 607 | private | `fn derive_group_marginal_id(group: &SlurpGroup, dim: usize, first_counter: u32) -> Result<CoherenceId, SlurpError>` | **A+B-t** | `CoherenceId::for_virtual`, `GaussianCopula` | N: needs `GaussianCopula`/`CoherenceId` | no: f64 | SEAM: only the `var_id + dim as u32` seed step is integer; it is the core `dim_seeds` (unchecked variant, see finding 8). The rest needs `GaussianCopula`/`CoherenceId` and stays. |
| `rng_name` | 634 | private | `fn rng_name(group: &str, dim: usize) -> String` | C | `format!` | N: JSON node name | no: external crate |  |
| `matrix_name` | 637 | private | `fn matrix_name(group: &str) -> String` | C | `format!` | N: JSON node name | no: external crate |  |
| `layer_name` | 640 | private | `fn layer_name(group: &str, dim: usize) -> String` | C | `format!` | N: JSON node name | no: external crate |  |
| `obj` | 755 | private | `fn obj<'a>(v: &'a Value, what: &str) -> Result<&'a serde_json::Map<String, Value>, SlurpError>` | C | `serde_json::Value` | N: serde | no: external crate |  |
| `req` | 760 | private | `fn req<'a>(o: &'a serde_json::Map<String, Value>, field: &str, what: &str) -> Result<&'a Value, SlurpError>` | C | `serde_json::Value` | N: serde | no: external crate |  |
| `as_str` | 769 | private | `fn as_str<'a>(v: &'a Value, what: &str) -> Result<&'a str, SlurpError>` | C | `serde_json::Value` | N: serde | no: external crate |  |
| `as_f64` | 774 | private | `fn as_f64(v: &Value, what: &str) -> Result<f64, SlurpError>` | **C+B** | `serde_json::Value::as_f64` | N: serde + `f64` | no: f64 |  |
| `as_array` | 784 | private | `fn as_array<'a>(v: &'a Value, what: &str) -> Result<&'a Vec<Value>, SlurpError>` | C | `serde_json::Value` | N: serde | no: external crate |  |
| `bounds_to_json` | 789 | private | `fn bounds_to_json(bounds: &MetalogBounds) -> (Option<f64>, Option<f64>)` | **C+B-t** | `MetalogBounds` | N: `f64` bounds | no: f64 |  |
| `bounds_from_json` | 798 | private | `fn bounds_from_json(lower: Option<f64>, upper: Option<f64>) -> MetalogBounds` | **C+B-t** | `MetalogBounds` | N: `f64` bounds | no: f64 |  |
| `matrix_to_sparse` | 809 | private | `fn matrix_to_sparse(matrix: &[Vec<f64>], names: &[String]) -> Value` | **C+B-t** | `serde_json::json!` | N: serde + `f64` matrix | no: f64 |  |
| `sparse_to_dense` | 831 | private | `fn sparse_to_dense(value: &Value, what: &str) -> Result<Vec<Vec<f64>>, SlurpError>` | **C+B-t** | `serde_json::Value` | N: serde + `f64` matrix | no: f64 |  |
| `Slurp::to_json` | 902 | pub | `fn to_json(&self) -> Result<String, SlurpError>` | C | `serde_json::to_string_pretty` | N: serde | no: external crate |  |
| `Slurp::to_sipmath_json` | 912 | pub | `fn to_sipmath_json(&self) -> Result<String, SlurpError>` | C | `serde_json` | N: serde | no: external crate |  |
| `Slurp::sipkit_block` | 919 | private | `fn sipkit_block(&self) -> SipkitJson` | C | serde-derived `SipkitJson` | N: serde | no: external crate |  |
| `Slurp::to_bundle_json` | 936 | private | `fn to_bundle_json(&self) -> Result<BundleJson, SlurpError>` | C | `BundleParts`, serde | N: serde | no: external crate |  |
| `Slurp::build_sip_nodes` | 964 | private | `fn build_sip_nodes(&self, group: &SlurpGroup, rng_names: &[String], layers: Option<&[String]>) -> Result<Vec<SipJson>, SlurpError>` | C | serde, `metalog_sip_json` | N: serde | no: external crate |  |
| `Slurp::metalog_sip_json` | 989 | private | `fn metalog_sip_json(&self, group: &SlurpGroup, dim: usize, m: &NamedMetalog, ref_: SipRefJson) -> Result<SipJson, SlurpError>` | C | serde `json!`, `coherence_hex` | N: serde | no: external crate |  |
| `BundleParts::add_group` | 1028 | private | `fn add_group(&mut self, slurp: &Slurp, group: &SlurpGroup) -> Result<(), SlurpError>` | C | serde | N: serde | no: external crate |  |
| `BundleParts::add_stored` | 1044 | private | `fn add_stored(&mut self, stored: &[StoredSip])` | C | serde | N: serde | no: external crate |  |
| `build_rng_nodes` | 1052 | private | `fn build_rng_nodes(group: &SlurpGroup) -> Vec<RngJson>` | C | `json!` | N: serde | no: external crate | Also computes `var_id + i as u32` per dimension (third copy of the seed-step). |
| `build_copula_nodes` | 1071 | private | `fn build_copula_nodes(group: &SlurpGroup, rng_names: &[String]) -> (Option<GlobalVarJson>, Option<CopulaJson>, Option<Vec<String>>)` | **C+B-t** | `json!`, `matrix_to_sparse` | N: serde + `f64` matrix | no: f64 |  |
| `build_stored_nodes` | 1110 | private | `fn build_stored_nodes(stored: &[StoredSip]) -> (RngJson, Vec<SipJson>)` | **C+B-t** | `json!` | N: serde + `f64` trials | no: f64 |  |
| `Slurp::from_json` | 1148 | pub | `fn from_json(text: &str) -> Result<Self, SlurpError>` | C | `serde_json::from_str` | N: serde | no: external crate |  |
| `Slurp::from_sipmath_json` | 1167 | pub | `fn from_sipmath_json(text: &str, params: &HashMap<String, u32>) -> Result<(Self, Vec<String>), SlurpError>` | C | `serde_json::from_str`, `HashMap` | N: serde | no: external crate |  |
| `ImportMode::is_strict` | 1203 | private | `fn is_strict(self) -> bool` | A | none | N: JSON-import-local enum | n/a | Integer/enum compare; only meaningful inside the importer. |
| `reconstruct_strict` | 1245 | private | `fn reconstruct_strict(bundle: &BundleJson, params: &HashMap<String, u32>) -> Result<(Slurp, Vec<String>), SlurpError>` | C | `Rebuilder` | N: serde | no: external crate |  |
| `reconstruct_lenient` | 1252 | private | `fn reconstruct_lenient(bundle: &BundleJson, params: &HashMap<String, u32>) -> Result<(Slurp, Vec<String>), SlurpError>` | C | `Rebuilder` | N: serde | no: external crate |  |
| `impl Rebuilder::new` | 1260 | private | `fn new(bundle: &'a BundleJson, params: &'a HashMap<String, u32>, mode: ImportMode) -> Self` | C | `BundleJson`, `HashMap` | N: serde | no: external crate |  |
| `impl Rebuilder::rebuild` | 1268 | private | `fn rebuild(self) -> Result<(Slurp, Vec<String>), SlurpError>` | C | all `parse_*` | N: serde | no: external crate |  |
| `impl Rebuilder::parse_header` | 1291 | private | `fn parse_header(&self) -> Result<Header, SlurpError>` | C | `BundleJson` | N: serde + `f64` (`PM_Trials`/dates) | no: external crate |  |
| `impl Rebuilder::parse_global_vars` | 1367 | private | `fn parse_global_vars(&self) -> Result<HashMap<String, &Value>, SlurpError>` | C | `HashMap`, `Value` | N: serde | no: external crate |  |
| `impl Rebuilder::parse_rngs` | 1380 | private | `fn parse_rngs(&self, notes: &mut Vec<String>) -> Result<HashMap<String, RngDef>, SlurpError>` | C | `parse_hdr_args` | N: serde | no: external crate |  |
| `impl Rebuilder::parse_copulas` | 1407 | private | `fn parse_copulas(&self, notes: &mut Vec<String>) -> Result<HashMap<String, CopulaDef>, SlurpError>` | C | `parse_gaussian_args` | N: serde | no: external crate |  |
| `impl Rebuilder::plan_groups` | 1455 | private | `fn plan_groups(&self) -> Result<GroupPlan, SlurpError>` | C | `HashMap` | N: serde plan | no: external crate |  |
| `impl Rebuilder::parse_sips` | 1480 | private | `fn parse_sips(&self, notes: &mut Vec<String>) -> Result<Vec<ParsedSip>, SlurpError>` | **C+B** | `Metalog::new`, `as_f64` | N: serde + `f64` | no: f64 |  |
| `impl Rebuilder::build_groups` | 1601 | private | `fn build_groups(&self, plan: &GroupPlan, parsed: &[ParsedSip], copulas: &HashMap<String, CopulaDef>, rngs: &HashMap<String, RngDef>, global_vars: &HashMap<String, &Value>) -> Result<Vec<SlurpGroup>, SlurpError>` | **C+B-t** | `build_group`, `sparse_to_dense` | N: serde + `f64` matrix | no: f64 |  |
| `impl Rebuilder::build_stored_sips` | 1711 | private | `fn build_stored_sips(&self, parsed: &[ParsedSip], notes: &mut Vec<String>) -> Result<Vec<StoredSip>, SlurpError>` | C | `CoherenceId::fresh_stored` (`getrandom`), `parse_coherence_hex` | N: serde + system RNG | no: external crate | Lenient import mints fresh ids: the only IO-RNG path outside `Sip::coherent_set`. |
| `impl Rebuilder::verify_virtual_ids` | 1744 | private | `fn verify_virtual_ids(&self, slurp: &Slurp) -> Result<(), SlurpError>` | C | `derive_group_marginal_id`, `coherence_hex` | N: serde + `CoherenceId` | no: external crate |  |
| `build_group` | 1783 | private | `fn build_group(name: &str, marginal_names: &[String], parsed: &[ParsedSip], copulas: &HashMap<String, CopulaDef>, rngs: &HashMap<String, RngDef>, global_vars: &HashMap<String, &Value>) -> Result<SlurpGroup, SlurpError>` | **C+B-t** | `shared_seeds`, `SlurpGroup::new` | N: serde + `f64` matrix | no: f64 |  |
| `parse_hdr_args` | 1896 | private | `fn parse_hdr_args(args: &Value, params: &HashMap<String, u32>, name: &str) -> Result<HdrSeeds, SlurpError>` | C | `serde_json::Value`, `HashMap<String,u32>`, `check_seeds` | N: serde (integer result `HdrSeeds`) | no: external crate |  |
| `parse_gaussian_args` | 1951 | private | `fn parse_gaussian_args(args: &Value, name: &str) -> Result<(String, Vec<String>), SlurpError>` | C | `serde_json::Value` | N: serde | no: external crate |  |
| `rng_seeds` | 1990 | private | `fn rng_seeds(name: &str, rngs: &HashMap<String, RngDef>) -> Result<HdrSeeds, SlurpError>` | C | `HashMap<String, RngDef>` | N: `HashMap`/String | no: external crate | Integer payload (`HdrSeeds`), but lookup is by name in a JSON-derived map. |
| `shared_seed_set` | 2012 | private | `fn shared_seed_set(seeds: &[HdrSeeds]) -> Result<HdrSeeds, SeedSetMismatch>` | A | `HdrSeeds`, `SeedSetMismatch` | Y: pure seed-set predicate | v2 (structs/slices/enums) | Cleanest slurp-side integer function: `&[HdrSeeds] -> Result<HdrSeeds, SeedSetMismatch>`, no f64, no serde, no alloc. Precondition (seeds already <= MAX_SEED, so `first.var_id + i as u32` cannot overflow) is enforced by callers (`parse_hdr_args` -> `check_seeds`); moves as-is. |
| `shared_seeds` | 2033 | private | `fn shared_seeds(rng_names: &[String], rngs: &HashMap<String, RngDef>) -> Result<HdrSeeds, SlurpError>` | C | `rng_seeds`, `HashMap` | N: `HashMap`/String errors | no: external crate | Thin adapter over `shared_seed_set`. |
| `shared_direct_seeds` | 2056 | private | `fn shared_direct_seeds(dim_seeds: &[HdrSeeds], group: &str) -> Result<HdrSeeds, SlurpError>` | C | `shared_seed_set` | N: maps to `Malformed(String)` | no: external crate | Thin adapter over `shared_seed_set`. |
| `coherence_hex` | 2074 | private | `fn coherence_hex(id: CoherenceId) -> String` | A | `hex_encode`, `CoherenceId::as_bytes` | N: takes `CoherenceId` (stays); wrapper only | no: external crate | `hex_encode` itself moves. |
| `parse_coherence_hex` | 2078 | private | `fn parse_coherence_hex(hex: &str, sip: &str) -> Result<CoherenceId, SlurpError>` | **A+C** | `CoherenceId::from_bytes`, `to_digit` | Hex decode Y via seam; wrapper N | no: external crate | SEAM: lines 2080-2090 (64-char/hex-digit check, nibble decode into `[u8;32]`) are integer-only: extract `hex_decode_32(&str) -> Option<[u8; 32]>`. The `malformed(..)` error and `CoherenceId::from_bytes` stay in sipkit. |

At the baseline, `lib.rs` contains only the ten `pub mod` declarations (0 functions). At `416ff32`, `lib.rs` also has `sort_finite` and exports `convert`.

## Mixed int/float functions and their seams (baseline)

Every function whose class starts with `A+` (an integer part plus an `f64`/serde part). The same text is in the Seam column above; repeated here so the list is checkable on its own. Mixed rows with no integer seam worth taking (`C+B`, `B+C`, `C+B-t`) are not listed.

| Function | Class | Suggested seam |
| --- | --- | --- |
| `GaussianCopula::sample_uniforms` (copula.rs:319) | A+B | SEAM: the per-dimension seed step (`var_id.checked_add(i as u32)` -> `HdrError::SeedOutOfRange`, then `..*seeds`) is integer-only. Extract `dim_seeds(&HdrSeeds, i: usize) -> Result<HdrSeeds, HdrError>` to core; the `hdr_uniform` + copula call stay. |
| `Offsets::uniform` (hdr.rs:80) | A+B | SEAM (the main one): hdr.rs lines 81-85 (`x1,t1,x2,t2,bits`) are pure u64 and equal Lean `hdrBits`/`hdrT*`/`hdrX*` (Hdr.lean:65-77, `hdrUniformNat` :80). Only line 86 `(bits as f64 + 0.5) / TWO_32` is float (Lean `hdrUniformRat` :87). Extract `Offsets::bits(self, counter: u64) -> u64` (keep `#[inline]`) to core; sipkit `uniform` = `(bits as f64 + 0.5) / TWO_32`. `TWO_32` stays in sipkit. Bit-for-bit identical. |
| `hdr_uniform` (hdr.rs:91) | A+B | SEAM: split into core `hdr_bits(counter: u32, &HdrSeeds) -> Result<u64, HdrError>` (validation + `bits`) and sipkit `hdr_uniform` = bits -> f64. |
| `hdr_fill` (hdr.rs:99) | A+B | SEAM: lines 100-107 (seeds, `first_counter`, last counter via `checked_sub`/`saturating_add`) are integer-only: extract `check_window(&HdrSeeds, first_counter: u32, len: usize) -> Result<(), HdrError>`. The `out.iter_mut()` loop writing `f64` stays in sipkit, calling core `bits`. |
| `canonical_virtual_bytes` (sip.rs:113) | A+B-t | SEAM: lines 119-125 (domain, `virtual\0`, four seed u32 LE, first counter) are integer-only: extract `canonical_virtual_prefix(&HdrSeeds, u32) -> Vec<u8>`. Tail (`none\0` / `gauss\0` + dims + `to_bits` entries) is byte-identical to `content_hash::push_correlation`; keep it in sipkit and append. Digest unchanged. |
| `CoherenceId::for_virtual` (sip.rs:163) | A+B-t | SEAM: bytes builder (see `canonical_virtual_bytes`) -> core; the `Sha256::digest(..).into()` call stays in sipkit. |
| `SlurpGroup::new` (slurp.rs:267) | A+B-t | SEAM: `var_id + dims - 1 > MAX_SEED` (lines 282-288) is integer-only; extract `var_id_span_in_range(&HdrSeeds, dims: usize) -> bool` next to `dim_seeds`. Message formatting stays. |
| `Slurp::new` (slurp.rs:370) | A+B-t | SEAM: `first_counter >= 1` and `first_counter + trials - 1 <= MAX_SEED` (lines 388-398) are integer-only: extract `trial_window_end(first_counter: u32, trials: usize) -> u64` (message text stays). Low value; optional. |
| `check_unique_names` (slurp.rs:519) | A+B-t | No f64 operation in the body; f64 enters only through the argument types. Optional seam: generic over `impl Iterator<Item=&str>`; not recommended (HashSet is refused by Anneal anyway). |
| `check_no_duplicate_seed_sets` (slurp.rs:542) | A+B-t | SEAM: extract `seed_sets_overlap(a: &HdrSeeds, a_dims: usize, b: &HdrSeeds, b_dims: usize) -> bool` (the entity/seed3/seed4 equality + interval overlap, lines 546-553). The error construction and group loop stay. |
| `derive_group_marginal_id` (slurp.rs:607) | A+B-t | SEAM: only the `var_id + dim as u32` seed step is integer; it is the core `dim_seeds` (unchecked variant, see finding 8). The rest needs `GaussianCopula`/`CoherenceId` and stays. |
| `parse_coherence_hex` (slurp.rs:2078) | A+C | SEAM: lines 2080-2090 (64-char/hex-digit check, nibble decode into `[u8;32]`) are integer-only: extract `hex_decode_32(&str) -> Option<[u8; 32]>`. The `malformed(..)` error and `CoherenceId::from_bytes` stay in sipkit. |

## Types and constants (implicit impls included)

Derived impls (`Debug`, `Clone`, `PartialEq`, `Serialize`, ...) have no source `fn`; they follow the type. serde-derived impls are class C.

| File | Item | Kind | Derives / traits | Class | Extractable | Notes |
| --- | --- | --- | --- | --- | --- | --- |
| hdr.rs | `MAX_SEED` | const u32 | - | A | Y |  |
| hdr.rs | `K` | const u64 | - | A | Y | private; moves with `Offsets` |
| hdr.rs | `TWO_32` | const f64 | - | B | N | stays; used only by the float conversion |
| hdr.rs | `HdrSeeds` | struct (4 x u32) | Debug Clone Copy PartialEq Eq Default | A | Y | public API; re-export from sipkit::hdr |
| hdr.rs | `HdrError` | enum | Debug Clone Copy PartialEq Eq (+ Display, std Error) | A | Y | payload `{&'static str, u64}` |
| hdr.rs | `Offsets` | struct (2 x u64) | Clone Copy | A | Y | private |
| metalog.rs | `MIN_TERMS / MAX_TERMS` | const usize | - | A | N: only consumed by f64 code (`Metalog::new`, `fit`) | leave in place |
| metalog.rs | `MetalogBounds` | enum | Debug Clone Copy PartialEq | B-t | N | variants hold `f64` |
| metalog.rs | `MetalogError` | enum | Debug Clone Copy PartialEq | B-t | N | `f64` payloads |
| metalog.rs | `Metalog` | struct | Debug Clone PartialEq | B-t | N | `Vec<f64>` |
| copula.rs | `PIVOT_TOL` | const f64 | - | B | N |  |
| copula.rs | `CopulaError` | enum | Debug Clone PartialEq | B-t | N | `f64` payloads, wraps `HdrError` |
| copula.rs | `GaussianCopula` | struct | Debug Clone | B-t | N |  |
| fit.rs | `FitError` | enum | Debug Clone Copy PartialEq | B-t | N |  |
| rank.rs | `RankError` | enum | Debug Clone Copy PartialEq | A | N: no integer-side consumer | usize fields only |
| content_hash.rs | `DOMAIN` | pub(crate) const &[u8] | - | A | Y | `sipkit-content/v1\0` |
| content_hash.rs | `ContentHash` | struct([u8;32]) | Clone Copy PartialEq Eq Hash PartialOrd Ord (+ Debug, Display) | A | Y | all methods are integer-only |
| sip.rs | `DOMAIN` | const &[u8] | - | A | Y | `sipkit-coherence/v1\0`; needed by the core byte builders |
| sip.rs | `CoherenceId` | struct([u8;32]) | Clone Copy PartialEq Eq Hash PartialOrd Ord (+ Debug, Display) | A | N: `to_hex` needs `sha2` | see `to_hex` row |
| sip.rs | `SipError` | enum | Debug Clone PartialEq (+ Display, Error, 3 From) | B-t | N | `f64` + `getrandom::Error` |
| sip.rs | `Sip` | struct | Debug Clone PartialEq | B-t | N |  |
| slurp.rs | `SLURP_FORMAT, LIBRARY_TYPE` | const &str | - | C | N |  |
| slurp.rs | `DEFAULT_TRIALS` | const usize | - | C | N | importer default |
| slurp.rs | `SlurpError` | enum | Debug (+ Display, Error, 5 From) | C | N | wraps `serde_json::Error` |
| slurp.rs | `Provenance` | struct | Debug Clone PartialEq **Serialize Deserialize** | C | N | serde-derived impls |
| slurp.rs | `NamedMetalog, SlurpGroup, StoredSip, DrawnSip, Slurp` | struct | Debug Clone PartialEq | B-t | N | carry `Metalog`/`f64` |
| slurp.rs | `BundleJson, U01Json, RngJson, CopulaJson, GlobalVarJson, SipJson, SipRefJson, SipkitJson, SipkitGroupJson` | 9 structs | **Serialize Deserialize** (+ Default/Clone on some) | C | N | serde-derived impls; JSON shape |
| slurp.rs | `BundleParts, CopulaDef, Header, GroupPlan, ParsedSip, Rebuilder, ImportMode, RngDef` | structs/enums | Default / Clone Copy PartialEq Eq on some | C | N | importer/exporter state; `RngDef::Hdr(HdrSeeds)` only integer link |
| slurp.rs | `SeedSetMismatch` | enum | - | A | Y | moves with `shared_seed_set` |

## Appendix: functions inside `#[cfg(test)] mod tests`

At the baseline, 68 functions in five files. All are test code or test helpers that exercise the f64 API (`Sip`, `Metalog`, `GaussianCopula`, `fit`); none are extractable and none need to move: the integer-only units are exercised indirectly through the public API by `tests/hdr.rs` (incl. the Lean-generated fixture), `tests/slurp.rs`, and these in-src hash tests, all of which go through the sipkit re-exports after the split. Class `T` = test-only. `f64?` = the body mentions f64/float literals/float ops. The `content_hash.rs` rows are baseline-only: that file was removed by #27.

| File | Function | Line | `#[test]` | f64? | Exercises |
| --- | --- | ---: | --- | --- | --- |
| content_hash.rs | `fixture_slurp` | 208 | helper | yes | `Sip`/`Slurp` content hash (SHA-256 pinned fixtures) |
| content_hash.rs | `sip_hash_is_fixture_pinned` | 255 | yes | yes | `Sip`/`Slurp` content hash (SHA-256 pinned fixtures) |
| content_hash.rs | `slurp_hash_is_fixture_pinned` | 268 | yes | no | `Sip`/`Slurp` content hash (SHA-256 pinned fixtures) |
| content_hash.rs | `same_trials_same_hash_regardless_of_id` | 276 | yes | yes | `Sip`/`Slurp` content hash (SHA-256 pinned fixtures) |
| content_hash.rs | `one_trial_or_reorder_changes_hash` | 287 | yes | yes | `Sip`/`Slurp` content hash (SHA-256 pinned fixtures) |
| content_hash.rs | `zero_and_negative_zero_hash_differently` | 299 | yes | yes | `Sip`/`Slurp` content hash (SHA-256 pinned fixtures) |
| content_hash.rs | `slurp_hash_tracks_parameters_not_provenance` | 310 | yes | yes | `Sip`/`Slurp` content hash (SHA-256 pinned fixtures) |
| content_hash.rs | `slurp_hash_stable_under_save_load` | 339 | yes | no | `Sip`/`Slurp` content hash (SHA-256 pinned fixtures) |
| content_hash.rs | `content_hash_hex_round_trips` | 348 | yes | yes | `Sip`/`Slurp` content hash (SHA-256 pinned fixtures) |
| fit.rs | `close` | 235 | helper | yes | `fit_from_quantiles`, `basis_row` |
| fit.rs | `recovers_known_quantiles` | 246 | yes | yes | `fit_from_quantiles`, `basis_row` |
| fit.rs | `lower_fit_stays_positive` | 255 | yes | yes | `fit_from_quantiles`, `basis_row` |
| fit.rs | `unbounded_fit_recovers_points` | 266 | yes | yes | `fit_from_quantiles`, `basis_row` |
| fit.rs | `round_trip_recovers_coefficients` | 279 | yes | yes | `fit_from_quantiles`, `basis_row` |
| fit.rs | `basis_row_agrees_with_quantile` | 295 | yes | yes | `fit_from_quantiles`, `basis_row` |
| fit.rs | `too_few_points_errors` | 313 | yes | yes | `fit_from_quantiles`, `basis_row` |
| fit.rs | `term_count_errors` | 325 | yes | yes | `fit_from_quantiles`, `basis_row` |
| fit.rs | `non_positive_value_with_lower_bound_errors` | 337 | yes | yes | `fit_from_quantiles`, `basis_row` |
| fit.rs | `probability_outside_unit_interval_errors` | 354 | yes | yes | `fit_from_quantiles`, `basis_row` |
| fit.rs | `duplicate_probability_errors` | 368 | yes | yes | `fit_from_quantiles`, `basis_row` |
| fit.rs | `sudan_three_term_fit_stays_monotone` | 377 | yes | yes | `fit_from_quantiles`, `basis_row` |
| fit.rs | `is_monotone` | 396 | helper | yes | `fit_from_quantiles`, `basis_row` |
| fit.rs | `is_monotone_range` | 403 | helper | yes | `fit_from_quantiles`, `basis_row` |
| fit.rs | `sudan_higher_term_fits_are_non_monotone` | 418 | yes | yes | `fit_from_quantiles`, `basis_row` |
| fit.rs | `least_squares_smooths_overdetermined_points` | 441 | yes | yes | `fit_from_quantiles`, `basis_row` |
| lookup.rs | `lookup_intervals_are_left_open_right_closed` | 33 | yes | yes | `eval_discrete_lookup` |
| lookup.rs | `lookup_above_last_cutoff_takes_last_value` | 43 | yes | yes | `eval_discrete_lookup` |
| lookup.rs | `lookup_out_of_range_is_nan` | 48 | yes | yes | `eval_discrete_lookup` |
| rank.rs | `logistic` | 148 | helper | yes | `spearman`, `spearman_matrix`, `GaussianCopula` |
| rank.rs | `seeds` | 152 | helper | no | `spearman`, `spearman_matrix`, `GaussianCopula` |
| rank.rs | `fresh_id` | 161 | helper | no | `spearman`, `spearman_matrix`, `GaussianCopula` |
| rank.rs | `gaussian_copula_pair_matches_implied_spearman` | 176 | yes | yes | `spearman`, `spearman_matrix`, `GaussianCopula` |
| rank.rs | `unequal_lengths_are_an_error_not_nan` | 194 | yes | yes | `spearman`, `spearman_matrix`, `GaussianCopula` |
| rank.rs | `constant_input_is_an_error_not_nan` | 207 | yes | yes | `spearman`, `spearman_matrix`, `GaussianCopula` |
| rank.rs | `ties_take_average_ranks` | 228 | yes | yes | `spearman`, `spearman_matrix`, `GaussianCopula` |
| rank.rs | `perfect_positive_and_negative_correlation` | 240 | yes | yes | `spearman`, `spearman_matrix`, `GaussianCopula` |
| rank.rs | `matrix_is_symmetric_with_unit_diagonal` | 249 | yes | yes | `spearman`, `spearman_matrix`, `GaussianCopula` |
| rank.rs | `matrix_errors_on_constant_member` | 284 | yes | yes | `spearman`, `spearman_matrix`, `GaussianCopula` |
| rank.rs | `matrix_of_empty_set_is_empty` | 298 | yes | yes | `spearman`, `spearman_matrix`, `GaussianCopula` |
| sip.rs | `logistic` | 517 | helper | yes | `Sip` carrier, `CoherenceId`, arithmetic, percentile |
| sip.rs | `seeds` | 521 | helper | no | `Sip` carrier, `CoherenceId`, arithmetic, percentile |
| sip.rs | `fresh_id` | 531 | helper | no | `Sip` carrier, `CoherenceId`, arithmetic, percentile |
| sip.rs | `assert_p10_p90_within` | 539 | helper | yes | `Sip` carrier, `CoherenceId`, arithmetic, percentile |
| sip.rs | `new_accepts_finite_trials` | 552 | yes | yes | `Sip` carrier, `CoherenceId`, arithmetic, percentile |
| sip.rs | `new_rejects_nan` | 561 | yes | yes | `Sip` carrier, `CoherenceId`, arithmetic, percentile |
| sip.rs | `new_rejects_infinite` | 571 | yes | yes | `Sip` carrier, `CoherenceId`, arithmetic, percentile |
| sip.rs | `new_rejects_empty` | 579 | yes | no | `Sip` carrier, `CoherenceId`, arithmetic, percentile |
| sip.rs | `metalog_draw_p10_p90_match_quantiles` | 593 | yes | no | `Sip` carrier, `CoherenceId`, arithmetic, percentile |
| sip.rs | `copula_draw_p10_p90_match_marginals` | 601 | yes | yes | `Sip` carrier, `CoherenceId`, arithmetic, percentile |
| sip.rs | `same_seed_set_and_copula_share_id` | 615 | yes | yes | `Sip` carrier, `CoherenceId`, arithmetic, percentile |
| sip.rs | `different_seed_sets_have_different_ids` | 631 | yes | no | `Sip` carrier, `CoherenceId`, arithmetic, percentile |
| sip.rs | `different_copula_or_window_gives_different_id` | 638 | yes | yes | `Sip` carrier, `CoherenceId`, arithmetic, percentile |
| sip.rs | `equal_length_alone_is_not_coherence` | 665 | yes | no | `Sip` carrier, `CoherenceId`, arithmetic, percentile |
| sip.rs | `coherent_set_assigns_one_id` | 673 | yes | yes | `Sip` carrier, `CoherenceId`, arithmetic, percentile |
| sip.rs | `coherent_set_rejects_unequal_lengths` | 684 | yes | yes | `Sip` carrier, `CoherenceId`, arithmetic, percentile |
| sip.rs | `coherent_set_rejects_empty_and_nonfinite` | 696 | yes | yes | `Sip` carrier, `CoherenceId`, arithmetic, percentile |
| sip.rs | `resorted_column_keeps_id` | 714 | yes | yes | `Sip` carrier, `CoherenceId`, arithmetic, percentile |
| sip.rs | `fresh_stored_ids_are_unique` | 722 | yes | no | `Sip` carrier, `CoherenceId`, arithmetic, percentile |
| sip.rs | `draw_copula_rejects_bad_dimension` | 727 | yes | yes | `Sip` carrier, `CoherenceId`, arithmetic, percentile |
| sip.rs | `percentile_nearest_rank` | 734 | yes | yes | `Sip` carrier, `CoherenceId`, arithmetic, percentile |
| sip.rs | `coherence_id_hex_round_trips` | 755 | yes | no | `Sip` carrier, `CoherenceId`, arithmetic, percentile |
| sip.rs | `arithmetic_is_element_wise_and_keeps_id` | 764 | yes | yes | `Sip` carrier, `CoherenceId`, arithmetic, percentile |
| sip.rs | `arithmetic_refuses_mismatched_lengths` | 780 | yes | yes | `Sip` carrier, `CoherenceId`, arithmetic, percentile |
| sip.rs | `arithmetic_refuses_incoherent_ids` | 806 | yes | no | `Sip` carrier, `CoherenceId`, arithmetic, percentile |
| sip.rs | `arithmetic_refuses_different_windows` | 825 | yes | yes | `Sip` carrier, `CoherenceId`, arithmetic, percentile |
| sip.rs | `div_refuses_zero_divisor` | 844 | yes | yes | `Sip` carrier, `CoherenceId`, arithmetic, percentile |
| sip.rs | `arithmetic_overflow_is_refused` | 861 | yes | yes | `Sip` carrier, `CoherenceId`, arithmetic, percentile |
| sip.rs | `per_capita_need_acceptance` | 878 | yes | yes | `Sip` carrier, `CoherenceId`, arithmetic, percentile |

## Evidence

### Baseline checks

Commands run in a fresh clone of `gavmor/sipkit` at the baseline commit, with their literal stdout. The per-function inventory was built by a throwaway script (regex over `fn` items, with impl context and `#[cfg(test)]` tracking); its count (232) equals the independent `grep` count below (232 = 164 non-test + 68 test), and the table-generation step aborts if any non-test fn has no classification row or any row matches other than exactly one fn. Classification itself is by hand from reading every function body.

```text
$ git rev-parse HEAD && git log -1 --format="%h %s"
13b515984692e6f614605f968701e009889fd03b
13b5159 Merge pull request #28 from gavmor/lean-coverage

$ ls -1 crates/sipkit/src && echo && wc -l crates/sipkit/src/*.rs
content_hash.rs
copula.rs
fit.rs
hdr.rs
lib.rs
lookup.rs
metalog.rs
normal.rs
rank.rs
sip.rs
slurp.rs

   353 crates/sipkit/src/content_hash.rs
   361 crates/sipkit/src/copula.rs
   465 crates/sipkit/src/fit.rs
   113 crates/sipkit/src/hdr.rs
    12 crates/sipkit/src/lib.rs
    54 crates/sipkit/src/lookup.rs
   172 crates/sipkit/src/metalog.rs
    35 crates/sipkit/src/normal.rs
   301 crates/sipkit/src/rank.rs
   908 crates/sipkit/src/sip.rs
  2093 crates/sipkit/src/slurp.rs
  4867 total

$ cat crates/sipkit/Cargo.toml | sed -n "/^\[dependencies\]/,\$p" | grep -E "^[a-z0-9_-]+ ="
distrs = "0.2.3"
libm = "0.2.16"
serde = { version = "1", features = ["derive"] }
serde_json = { version = "1", features = ["float_roundtrip"] }
sha2 = "0.11"
getrandom = { version = "0.3", features = ["wasm_js"] }

$ grep -cE "^\s*(pub(\([a-z]+\))? )?(const )?(unsafe )?fn " crates/sipkit/src/*.rs
crates/sipkit/src/content_hash.rs:23
crates/sipkit/src/copula.rs:14
crates/sipkit/src/fit.rs:23
crates/sipkit/src/hdr.rs:7
crates/sipkit/src/lib.rs:0
crates/sipkit/src/lookup.rs:4
crates/sipkit/src/metalog.rs:8
crates/sipkit/src/normal.rs:3
crates/sipkit/src/rank.rs:17
crates/sipkit/src/sip.rs:60
crates/sipkit/src/slurp.rs:73

$ grep -nE "^\s*(pub(\([a-z]+\))? )?(const )?(unsafe )?fn " crates/sipkit/src/*.rs | wc -l
232

$ grep -n "cfg(test)" crates/sipkit/src/*.rs
crates/sipkit/src/content_hash.rs:197:#[cfg(test)]
crates/sipkit/src/fit.rs:231:#[cfg(test)]
crates/sipkit/src/lookup.rs:26:#[cfg(test)]
crates/sipkit/src/rank.rs:139:#[cfg(test)]
crates/sipkit/src/sip.rs:511:#[cfg(test)]

$ grep -nE "^\s*impl" crates/sipkit/src/*.rs | wc -l
42

$ grep -nE "derive\(.*(Serialize|Deserialize)" crates/sipkit/src/*.rs
crates/sipkit/src/slurp.rs:210:#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
crates/sipkit/src/slurp.rs:644:#[derive(Serialize, Deserialize)]
crates/sipkit/src/slurp.rs:679:#[derive(Serialize, Deserialize, Default)]
crates/sipkit/src/slurp.rs:687:#[derive(Serialize, Deserialize, Clone)]
crates/sipkit/src/slurp.rs:694:#[derive(Serialize, Deserialize)]
crates/sipkit/src/slurp.rs:703:#[derive(Serialize, Deserialize)]
crates/sipkit/src/slurp.rs:709:#[derive(Serialize, Deserialize)]
crates/sipkit/src/slurp.rs:724:#[derive(Serialize, Deserialize, Clone)]
crates/sipkit/src/slurp.rs:736:#[derive(Serialize, Deserialize)]
crates/sipkit/src/slurp.rs:745:#[derive(Serialize, Deserialize)]

$ grep -nE "f64|f32" crates/sipkit/src/hdr.rs
40:const TWO_32: f64 = 4_294_967_296.0;
80:    fn uniform(self, counter: u64) -> f64 {
86:        (bits as f64 + 0.5) / TWO_32
91:pub fn hdr_uniform(counter: u32, seeds: &HdrSeeds) -> Result<f64, HdrError> {
99:pub fn hdr_fill(seeds: &HdrSeeds, first_counter: u32, out: &mut [f64]) -> Result<(), HdrError> {

$ grep -nE "getrandom::|sha2|Sha256|serde_json::|libm::|distrs::" crates/sipkit/src/*.rs | grep -v "^\S*:[0-9]*:\s*//" | cut -c1-140
crates/sipkit/src/content_hash.rs:58:use sha2::{Digest, Sha256};
crates/sipkit/src/content_hash.rs:148:    ContentHash(Sha256::digest(bytes).into())
crates/sipkit/src/normal.rs:19:    0.5 * libm::erfc(-x * std::f64::consts::FRAC_1_SQRT_2)
crates/sipkit/src/normal.rs:34:    distrs::Normal::ppf(p, 0.0, 1.0)
crates/sipkit/src/sip.rs:87:use sha2::{Digest, Sha256};
crates/sipkit/src/sip.rs:147:fn sha256_hex(bytes: &[u8]) -> String {
crates/sipkit/src/sip.rs:148:    hex_encode(&Sha256::digest(bytes))
crates/sipkit/src/sip.rs:169:        Self(Sha256::digest(bytes).into())
crates/sipkit/src/sip.rs:179:        getrandom::fill(&mut random)?;
crates/sipkit/src/sip.rs:180:        Ok(Self(Sha256::digest(canonical_stored_bytes(&random)).into()))
crates/sipkit/src/sip.rs:197:        sha256_hex(&self.0)
crates/sipkit/src/sip.rs:248:    Random(getrandom::Error),
crates/sipkit/src/sip.rs:286:impl From<getrandom::Error> for SipError {
crates/sipkit/src/sip.rs:287:    fn from(e: getrandom::Error) -> Self {
crates/sipkit/src/slurp.rs:91:use serde_json::Value;
crates/sipkit/src/slurp.rs:114:    Json(serde_json::Error),
crates/sipkit/src/slurp.rs:173:impl From<serde_json::Error> for SlurpError {
crates/sipkit/src/slurp.rs:174:    fn from(e: serde_json::Error) -> Self {
crates/sipkit/src/slurp.rs:755:fn obj<'a>(v: &'a Value, what: &str) -> Result<&'a serde_json::Map<String, Value>, SlurpError> {
crates/sipkit/src/slurp.rs:761:    o: &'a serde_json::Map<String, Value>,
crates/sipkit/src/slurp.rs:813:            entries.push(serde_json::json!({
crates/sipkit/src/slurp.rs:820:    serde_json::json!({
crates/sipkit/src/slurp.rs:905:        Ok(serde_json::to_string_pretty(&bundle)?)
crates/sipkit/src/slurp.rs:914:        Ok(serde_json::to_string_pretty(&bundle)?)
crates/sipkit/src/slurp.rs:997:        let mut args = serde_json::json!({ "aCoefficients": m.metalog.coefficients() });
crates/sipkit/src/slurp.rs:999:            args["lowerBound"] = serde_json::json!(l);
crates/sipkit/src/slurp.rs:1002:            args["upperBound"] = serde_json::json!(u);
crates/sipkit/src/slurp.rs:1011:            metadata: Some(serde_json::json!({
crates/sipkit/src/slurp.rs:1057:            arguments: serde_json::json!({
crates/sipkit/src/slurp.rs:1093:                    arguments: serde_json::json!({
crates/sipkit/src/slurp.rs:1114:        arguments: serde_json::json!({ "counter": "PM_Index" }),
crates/sipkit/src/slurp.rs:1128:            arguments: serde_json::json!({
crates/sipkit/src/slurp.rs:1132:            metadata: Some(serde_json::json!({
crates/sipkit/src/slurp.rs:1149:        let bundle: BundleJson = serde_json::from_str(text)?;
crates/sipkit/src/slurp.rs:1171:        let bundle: BundleJson = serde_json::from_str(text)?;

$ grep -rn "sipkit::" crates/sipkit-wasm/src/lib.rs | grep "^.*use sipkit"
21:use sipkit::copula::{cholesky_flat, correlated_uniforms};
22:use sipkit::fit::fit_from_quantiles;
23:use sipkit::hdr::{HdrSeeds, MAX_SEED, hdr_fill, hdr_uniform};
24:use sipkit::lookup::eval_discrete_lookup;
25:use sipkit::metalog::{MAX_TERMS, Metalog, MetalogBounds};

$ sed -n 57,63p lean/SipkitProofs/Hdr.lean; sed -n 65,87p lean/SipkitProofs/Hdr.lean | grep -E "^def"
def hdrOffset1 (varId entity seed3 seed4 : ℕ) : ℕ :=
  varId * 1800451 + entity * 2000371 + seed3 * 1796777 + seed4 * 2299603

/-- Second offset: `v·2399993 + e·2100869 + s3·1918303 + s4·1624729`. -/
def hdrOffset2 (varId entity seed3 seed4 : ℕ) : ℕ :=
  varId * 2399993 + entity * 2100869 + seed3 * 1918303 + seed4 * 1624729

def hdrX1 (counter o1 : ℕ) : ℕ := (counter * 2499997 + o1) % 7450589
def hdrT1 (x1 : ℕ) : ℕ := ((hdrK % (x1 * 4658 + 7450581)) * 383) % 99991
def hdrX2 (counter o2 : ℕ) : ℕ := (counter * 2246527 + o2) % 7450987
def hdrT2 (x2 : ℕ) : ℕ := ((hdrK % (x2 * 7580 + 7560584)) * 17669) % 7440893
def hdrBits (t1 t2 : ℕ) : ℕ := ((t1 * 7440893 + t2) * 1343) % 4294967296
def hdrUniformNat (counter varId entity seed3 seed4 : ℕ) : ℕ :=
def hdrUniformRat (counter varId entity seed3 seed4 : ℕ) : ℚ :=
```

### Follow-up checks at `416ff32`

```text
$ git log -1 --oneline 416ff32
416ff32 Merge pull request #32 from gavmor/proof/sipkit-core-anneal-pilot

$ find crates/sipkit-core/src -maxdepth 1 -name '*.rs' -printf '%f\n' | sort
bytes.rs
hdr.rs
lib.rs
seeds.rs

$ grep -rnE 'f32|f64' crates/sipkit-core/src || echo 'no f32/f64 tokens'
no f32/f64 tokens

$ grep -rnE 'content_hash|ContentHash|hash_trials|sha256_hex' crates/sipkit/src crates/sipkit-core/src || echo 'content-hash API removed'
content-hash API removed

$ grep -n 'fn to_hex' -A2 crates/sipkit/src/sip.rs
167:    pub fn to_hex(&self) -> String {
168-        hex_encode(&self.0)
169-    }

$ ls crates/sipkit-core/anneal
README.md
bits_scalar
var_ranges_overlap

$ grep -n '^\[dependencies\]' crates/sipkit-core/Cargo.toml || echo 'no [dependencies] in sipkit-core'
no [dependencies] in sipkit-core
```

Upstream constraints read for the Anneal column: `docs/alpha.md` (`Stage 0 / MIR Profile v1: supported vs. refused`, `Experimental MIR Profile v2`), google/anneal `main`, fetched 2026-12-08.
