//! Batch WebAssembly bridge (`@gavmor/sipkit-core/kernel`) over the `sipkit` Rust kernel.
//!
//! Design goals:
//! - Zero per-trial JS <-> WASM FFI overhead: every endpoint operates on bulk
//!   slices (`&[f64]` / `&[u32]`) and returns `Vec<f64>` (marshaled by
//!   `wasm-bindgen` into a JS `Float64Array`).
//! - The copula math is not reimplemented here: `gaussianCopulaBatch` drives
//!   the kernel's [`correlated_uniforms`](sipkit::copula::correlated_uniforms)
//!   per trial, so batch output matches `GaussianCopula::sample_uniforms`
//!   exactly (including its `[1e-15, 1 - 1e-15]` clamp).
//! - Uses `u32` for HDR 2.0 seeds inside packed arrays because
//!   `MAX_SEED = 99_999_999 < u32::MAX`, keeping JS inputs as plain `number`s
//!   instead of `BigInt`. Scalar integer arguments are taken as `f64` and
//!   validated here: wasm-bindgen's integer coercion would silently truncate
//!   `1.5` and wrap `-1`.
//! - Column-major copula outputs so each copula layer is a contiguous
//!   `Float64Array.subarray(...)` slice ready for downstream `metalog_batch`.
//! - Exact SIPmath / Excel rounding semantics (Canonical Lib 08):
//!   `Up` rounds away from zero; `Down` rounds toward zero (`trunc`).
//! - Whole-SIP endpoints follow the same rule as the batches: `spearman` /
//!   `spearmanMatrix` drive the kernel's [`rank`](sipkit::rank) module, and
//!   `convertToVirtual` drives [`Slurp::to_virtual`] on a throwaway bundle
//!   built from the slices. Nothing is recomputed here.
//! - No endpoint reads or writes JSON. A consumer fetches this binary on
//!   every page load, and the kernel's `serde_json` paths alone more than
//!   doubled it (211 kB to 495 kB). Documents are the TypeScript shell's
//!   job; this bridge moves numbers.
//! - Every endpoint throws an `Error`; for a kernel error its `message` is
//!   the kernel error's `Display` text. (0.2.0 threw the text as a bare
//!   string.)

//!
//! ## Two binaries from one crate
//!
//! The crate builds two `cdylib`s, selected by Cargo feature, so a page pays
//! for the conversion only when it converts:
//!
//! - `kernel`: every endpoint except `convertToVirtual`, fetched at page
//!   load (`@gavmor/sipkit-core/kernel`);
//! - `convert`: `convertToVirtual` alone, fetched on first use
//!   (`@gavmor/sipkit-core/convert`).
//!
//! Both are on by default, so `cargo test` and `clippy` see all the code; the
//! package build passes `--no-default-features` and one feature at a time.

mod common;
#[cfg(feature = "convert")]
mod convert;
#[cfg(feature = "kernel")]
mod kernel;

#[cfg(feature = "convert")]
pub use convert::*;
#[cfg(feature = "kernel")]
pub use kernel::*;
