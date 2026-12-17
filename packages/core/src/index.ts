/**
 * @gavmor/sipkit-core — the package entry point.
 *
 * Re-exports only; keep it that way. The package is marked
 * `"sideEffects": false`, and a bundler drops a module nobody imports a name
 * from, but esbuild (and so wrangler) keeps every top-level statement of a
 * module it does include. A schema defined here would put Zod in the bundle
 * of a consumer that imports only `MAX_SEED`.
 */

export { MAX_SEED, WasmRounding } from "./contract.js";
export type {
  SipkitWasmKernel,
  TrialStats,
  WasmRoundingCode,
  WasmTrialStatsHandle,
} from "./contract.js";
export * from "./shell.js";
