/**
 * The WASM kernel contract: the constants and types the TypeScript shell
 * shares with the kernel (`@gavmor/sipkit-core/kernel`, the wasm-bindgen
 * output of `crates/sipkit-wasm`).
 *
 * This module imports nothing, so a consumer that wants only a constant
 * (`import { MAX_SEED } from "@gavmor/sipkit-core"`) does not bundle Zod or
 * the schemas. That takes three things together: this module, the package's
 * `"sideEffects": false`, and an `index.ts` that only re-exports.
 */

export const MAX_SEED = 99_999_999;

export const WasmRounding = {
  None: 0,
  Nearest: 1,
  Up: 2,
  Down: 3,
} as const;

export type WasmRoundingCode = (typeof WasmRounding)[keyof typeof WasmRounding];

export interface TrialStats {
  readonly count: number;
  readonly nanCount: number;
  readonly mean: number;
  readonly variance: number;
  readonly stdDev: number;
  readonly min: number;
  readonly max: number;
}

export interface WasmTrialStatsHandle extends TrialStats {
  merge(other: WasmTrialStatsHandle): WasmTrialStatsHandle;
  free(): void;
}

/**
 * The kernel functions `SipModelRunner` calls. The kernel exports more than
 * this (`spearman`, `spearmanMatrix`); those are typed by
 * `@gavmor/sipkit-core/kernel` itself, and `convertToVirtual` by
 * `@gavmor/sipkit-core/convert`.
 */
export interface SipkitWasmKernel {
  hdrBatch(
    startCounter: number,
    count: number,
    entity: number,
    varId: number,
    seed3: number,
    seed4: number
  ): Float64Array;

  metalogBatch(
    uniforms: Float64Array,
    aCoeffs: Float64Array,
    lowerBound: number | undefined,
    upperBound: number | undefined,
    rounding: WasmRoundingCode
  ): Float64Array;

  fitMetalogFromQuantiles(
    probabilities: Float64Array,
    values: Float64Array,
    terms: number,
    lowerBound: number | undefined,
    upperBound?: number
  ): Float64Array;

  hdrMetalogBatch(
    startCounter: number,
    count: number,
    entity: number,
    varId: number,
    seed3: number,
    seed4: number,
    aCoeffs: Float64Array,
    lowerBound: number | undefined,
    upperBound: number | undefined,
    rounding: WasmRoundingCode
  ): Float64Array;

  hdrMetalogStats(
    startCounter: number,
    count: number,
    entity: number,
    varId: number,
    seed3: number,
    seed4: number,
    aCoeffs: Float64Array,
    lowerBound: number | undefined,
    upperBound: number | undefined,
    rounding: WasmRoundingCode
  ): WasmTrialStatsHandle;

  lookupBatch(
    uniforms: Float64Array,
    cutoffs: Float64Array,
    values: Float64Array
  ): Float64Array;

  hdrLookupBatch(
    startCounter: number,
    count: number,
    entity: number,
    varId: number,
    seed3: number,
    seed4: number,
    cutoffs: Float64Array,
    values: Float64Array
  ): Float64Array;

  choleskyDecompose(dim: number, corrFlat: Float64Array): Float64Array;

  gaussianCopulaBatch(
    dim: number,
    startCounter: number,
    count: number,
    seedsFlat: Uint32Array,
    choleskyL: Float64Array
  ): Float64Array;

  summarizeTrials(trials: Float64Array): WasmTrialStatsHandle;

  normalQuantile(p: number): number;

  normalCdf(x: number): number;
}
