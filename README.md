# sipkit

A kernel for the [SIPmath 3.1 Standard](https://www.probabilitymanagement.org/s/SIPmath-31-Standard-2025-01-31.pdf) in three languages:

| Path | Language | Role |
| :--- | :--- | :--- |
| `crates/sipkit` | Rust | Core kernel: HDR 2.0 PRNG, Metalog quantile |
| `crates/sipkit-wasm` | Rust → WASM | `wasm-bindgen` exports of the kernel |
| `packages/core` | TypeScript + WASM | `@gavmor/sipkit-core`, the one published package: the kernel built from `crates/sipkit-wasm` into `kernel/` (generated, not committed), and a thin orchestration shell over it — Zod validation of SIPmath JSON models, batch evaluation |
| `lean` | Lean 4 + Mathlib | Proofs: one module per kernel module in `lean/SipkitProofs/` — each header labels what is proven, what is a stated spec, and what stays test-pinned. Workflow: `CONTRIBUTING.md` (Lean-driven development). |
| `fixtures` | JSON | Shared test vectors every implementation must reproduce |

## Toolchain

- Rust 1.95.0 with `wasm32-unknown-unknown` (pinned in `rust-toolchain.toml`)
- `wasm-bindgen-cli` at the exact version pinned in `crates/sipkit-wasm/Cargo.toml`
- `wasm-opt` (binaryen) shrinks the two WebAssembly binaries; it is the `binaryen` devDependency of `packages/core`, so `pnpm install` provides it
- Node ≥ 22, pnpm 11
- elan; Lean toolchain pinned in `lean/lean-toolchain` (fetch Mathlib build cache with `cd lean && lake exe cache get`)

## Commands

```sh
pnpm install
pnpm test          # cargo test --workspace, pnpm -r test (builds wasm first), lake build
pnpm run lint      # rustfmt, clippy -D warnings, tsc --noEmit
pnpm run build     # @gavmor/sipkit-core: kernel/ (WASM and its loader) and dist/
```

## Fixtures

- `fixtures/hdr-2.0-seed-standard.json`: 10,000 HDR outputs (counter 1–10000, entity 1, varId 2, seed3 3, seed4 4) extracted from ProbabilityManagement.org's [HDR_2_0-Seed-Standard.xlsx](https://www.probabilitymanagement.org/s/HDR_2_0-Seed-Standard.xlsx). Every implementation must match them exactly.
- `fixtures/metalog-quantile.json`: Metalog quantiles for k ∈ {2…10, 12, 16} × all four bound types; tolerance 1e-12 relative.

## Design notes

- **HDR.** The formula is the HDR 2.0 standard from the seed-standard workbook (five seeds: counter, entity, varId, seed3, seed4). Seeds are restricted to 8 decimal digits (`MAX_SEED = 99_999_999`); within that domain every intermediate stays below 2^53, so the kernel uses plain `u64` arithmetic and the WASM bridge passes seeds as `u32`, never `BigInt`.
- **Metalog domain.** `quantile(y)` returns `NaN` outside the open interval (0, 1) instead of clamping. Bounded form is evaluated as `bL + (bU − bL) / (1 + e^−M)` to avoid `inf/inf` overflow.
- **Lean.** A 2-term Metalog is strictly increasing on (0, 1) if and only if `a₂ > 0`; both directions are proved.
- **Gaussian copula.** `GaussianCopula` couples Metalog marginals with a correlation matrix: Cholesky factor `L` of `R`, `z = Φ⁻¹(u)` from HDR uniforms (one `varId` per dimension), `w = Lz`, `v = Φ(w)`, then `xᵢ = Fᵢ⁻¹(vᵢ)`. Implemented once, in Rust (`crates/sipkit`, the canonical kernel), exposed via WASM batch endpoints (`crates/sipkit-wasm`: `hdrBatch`, `metalogBatch`, `hdrMetalogBatch`, `gaussianCopulaBatch`, `choleskyDecompose`, `lookupBatch`, `hdrMetalogStats`, `spearman`, `spearmanMatrix`, `convertToVirtual`), and orchestrated from TypeScript by `SipModelRunner` (`packages/core`). `normalQuantile` is Wichura's AS 241 (PPND16; measured error ≤ 4.7e-16 scaled against mpmath references), delegated to the [`distrs`](https://crates.io/crates/distrs) crate; `normalCdf` is `½·erfc(−x/√2)` via [`libm`](https://crates.io/crates/libm) (relative error ≤ 4.4e-15 for |x| ≤ 10, 8.8e-14 at x = −37). Cholesky factors agree bit-for-bit; correlated uniforms and samples are compared within 1e-15 because `ln`/`exp` can round one ulp apart across engines. A non-PSD matrix throws instead of being silently clipped.

## Not yet implemented

Components of the Standard without code here, each tracked as an issue: C FFI library ([#4](https://github.com/gavmor/sipkit/issues/4)), `rayon` multithreading ([#5](https://github.com/gavmor/sipkit/issues/5)). Cholesky / Gaussian copula ([#2](https://github.com/gavmor/sipkit/issues/2)) is done in Rust + WASM. The lookup evaluation path ([#1](https://github.com/gavmor/sipkit/issues/1)) and Zod model validation ([#3](https://github.com/gavmor/sipkit/issues/3)) exist in the kernel, the WASM bridge, and the TypeScript shell — but neither issue's acceptance is fully met yet: the canonical libraries still aren't vendored into `fixtures/canonical/`, so no Lib 06 trial reproduction or all-10-libs parse check runs, and #3's separate `@gavmor/sipkit-schema` package was superseded by validating inside core.

## Installing `@gavmor/sipkit-core`

The package is published to [GitHub Packages](https://github.com/gavmor/sipkit/pkgs/npm/sipkit-core), not npm. GitHub Packages requires a token to install, even for public packages.

1. Create a classic personal access token with the `read:packages` scope and export it as `NODE_AUTH_TOKEN`. In GitHub Actions, use `secrets.GITHUB_TOKEN` with `permissions: packages: read`; the consuming repo must be granted access in the package's settings under "Manage Actions access".
2. Add an `.npmrc` beside your `package.json`:
   ```ini
   @gavmor:registry=https://npm.pkg.github.com
   //npm.pkg.github.com/:_authToken=${NODE_AUTH_TOKEN}
   ```
3. `pnpm add @gavmor/sipkit-core`

### Loading the kernel

The package carries the compiled kernel; there is nothing else to install. `SipModelRunner` takes the kernel as its first argument, and each runtime loads WebAssembly its own way:

```ts
// Browser, bundled by Vite (no configuration)
import init, * as kernel from '@gavmor/sipkit-core/kernel';
await init();

// Cloudflare Workers, bundled by wrangler (no configuration)
import * as kernel from '@gavmor/sipkit-core/kernel';
import wasm from '@gavmor/sipkit-core/kernel.wasm';
kernel.initSync({ module: wasm });

// Node
import { readFileSync } from 'node:fs';
import * as kernel from '@gavmor/sipkit-core/kernel';
kernel.initSync({ module: readFileSync(new URL(import.meta.resolve('@gavmor/sipkit-core/kernel.wasm'))) });
```

Then, in any of them:

```ts
import { SipModelRunner } from '@gavmor/sipkit-core';
const trials = await new SipModelRunner(kernel, model).evaluateSip('x', { count: 10_000 });
```

The kernel's functions (`hdrBatch`, `metalogBatch`, `fitMetalogFromQuantiles`, `choleskyDecompose`, `gaussianCopulaBatch`, …) can also be called directly. Each throws an `Error`; for a failure in the kernel, its `message` is the kernel's own.

- `fitMetalogFromQuantiles(probabilities, values, terms, lowerBound?, upperBound?)` returns the coefficients of the least-squares Metalog through the points. The bounds select the fit as they do in `metalogBatch`: neither is unbounded, one is semi-bounded, both is bounded. A value at or beyond a bound throws.
- `spearman(a, b)` is the Spearman rank correlation of two aligned `Float64Array`s, with tied trials sharing the average of their ranks. It throws for unequal lengths, a constant input, an empty array or a non-finite trial.
- `spearmanMatrix(dim, columnsFlat)` is the Spearman matrix of `dim` aligned arrays. Input is column-major (column `d` at `[d * count, (d + 1) * count)`, as `gaussianCopulaBatch` returns); output is row-major `dim * dim` (as `choleskyDecompose` takes), symmetric with a unit diagonal. It throws on the same conditions as `spearman`, and when the length is not a positive multiple of `dim`.
- `convertToVirtual(names, columnsFlat, entity, varId, seed3, seed4, terms, lowerBound?, upperBound?)` lives in its own binary, `@gavmor/sipkit-core/convert`, so a page that never converts does not fetch it (see "Loading the conversion" below). It converts aligned stored trial arrays to one virtual group: a Metalog of `terms` terms fitted to each array, coupled by a Gaussian copula calibrated from their Spearman matrix. It takes numbers and returns numbers; reading and writing SIPmath JSON is the caller's job. `columnsFlat` is column-major with `names.length` columns of equal length, as in `spearmanMatrix`, and the bounds apply to every fit, as in `metalogBatch`.
  - The group: `terms`, `coefficients` (row-major, one row of `terms` per name), `correlation` (row-major n×n, the calibrated Gaussian correlation; `[1]` for one array) and `seedsFlat` (one row `[entity, varId + i, seed3, seed4]` per name, the layout `gaussianCopulaBatch` takes).
  - **The conversion is lossy**, so the comparison comes with it: `storedPercentiles` and `virtualPercentiles` (one row `[P10, P50, P90]` per name), `spearmanBefore` and `spearmanAfter` (row-major) and `lossiness`, the kernel's statement of what is lost. No threshold is built in; whether the difference is acceptable is the caller's decision.
  - The virtual trials behind the comparison are counters 1 to the column length of `gaussianCopulaBatch(n, 1, count, seedsFlat, choleskyDecompose(n, correlation))`, each layer through `metalogBatch` with its coefficient row and the same bounds. One array alone has no copula: its trials are `hdrMetalogBatch` over its seed row.
  - It throws when `names` is empty or has an empty or repeated name, when the length is not a positive multiple of `names.length`, when a trial is not finite or is at or beyond a bound, when a column is constant, and when the calibrated matrix is not positive semidefinite. The result is a WASM object: call `free()` on it when done.

### Loading the conversion

`convertToVirtual` is a second WebAssembly binary, 138 kB (60 kB gzip), separate from the 108 kB (45 kB gzip) page-load kernel. Import it from `@gavmor/sipkit-core/convert` when the user asks to convert, and initialise it like the kernel; the two initialise independently:

```ts
// Browser, bundled by Vite: the binary is a separate asset, fetched on first use
const { default: initConvert, convertToVirtual } = await import('@gavmor/sipkit-core/convert');
await initConvert();

// Node
import { initSync as initConvert, convertToVirtual } from '@gavmor/sipkit-core/convert';
initConvert({ module: readFileSync(new URL(import.meta.resolve('@gavmor/sipkit-core/convert.wasm'))) });
```

### Upgrading from 0.3.x

0.4.0 moves the `zod` dependency from ^3 to ^4. The sipkit-core API is unchanged, but consumers still on zod 3 will now carry two zod majors; upgrade zod to ^4 alongside. Everything else in 0.4.0 is the 2026-12-29 dependency bump (Rust 1.101, wasm-bindgen 0.2.131); kernel numerics and HDR streams are unchanged.

### Upgrading from 0.2.x

0.3.0 is a breaking release: `convertToVirtual` and `WasmConversion` moved from `@gavmor/sipkit-core/kernel` to `@gavmor/sipkit-core/convert`; the signature and the result are unchanged. Import them from the new entry and call its `init` (or `initSync`) once before the first call. Every other export is where it was. `kernel/sipkit_wasm_bg.wasm` shrank from 211,436 to 107,800 bytes.

### Upgrading from 0.1

0.1 was TypeScript only. 0.2 computes everything in the Rust kernel, and the 0.1 exports `Metalog`, `hdrFill`, `hdrUniform`, `HdrSeeds` and `MetalogBounds` are gone. Use `kernel.hdrBatch` for uniforms and `kernel.metalogBatch` or `kernel.hdrMetalogBatch` for quantiles.

HDR uniforms are bit-identical to 0.1. Metalog quantiles agree to about 2e-15 relative but are not bit-identical: roughly 0.2% to 1.2% of trials differ in the last bits, so a file that stores trials at full precision hashes differently.

### Upgrading from 0.2.0

Since 0.2.1 the kernel throws `Error` objects, where 0.2.0 threw bare strings. The text is unchanged and is now in `e.message`; code that tested `typeof e === 'string'` or used the thrown value as the message must read `e.message` instead.

### Releasing

Bump `version` in `packages/core/package.json`, commit, then push a matching tag: `git tag core-v0.2.0 && git push origin core-v0.2.0`. The `publish` workflow tests the package, checks the tag matches the version, and publishes it.

## References

- D. W. Hubbard, "A Multi-Dimensional, Counter-Based Pseudo Random Number Generator as a Standard for Monte Carlo Simulations," *2019 Winter Simulation Conference*, [doi:10.1109/WSC40007.2019.9004773](https://doi.org/10.1109/WSC40007.2019.9004773).
- T. W. Keelin, "The Metalog Distributions," *Decision Analysis* 13(4), 2016, [doi:10.1287/deca.2016.0338](https://doi.org/10.1287/deca.2016.0338).
- ProbabilityManagement.org, [SIPmath 3.1 Standard](https://www.probabilitymanagement.org/s/SIPmath-31-Standard-2025-01-31.pdf) and [HDR 2.0 seed standard workbook](https://www.probabilitymanagement.org/s/HDR_2_0-Seed-Standard.xlsx) (source of the HDR fixture).

## License

[MIT](LICENSE).

sipkit is an independent implementation. It is not affiliated with or endorsed by ProbabilityManagement.org. SIPmath™ is a trademark of ProbabilityManagement.org.
