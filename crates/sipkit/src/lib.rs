//! SIPmath compute kernel: the HDR 2.0 counter-based PRNG and Keelin metalog quantile functions.

pub mod content_hash;
pub mod convert;
pub mod copula;
pub mod fit;
pub mod hdr;
pub mod lookup;
pub mod metalog;
pub mod normal;
pub mod rank;
pub mod sip;
pub mod slurp;

/// Sorts finite `f64`s ascending, stable (`-0.0` and `0.0` compare equal and
/// keep their order). Every sort of trials or probabilities goes through
/// this one function: each `sort_by` call with its own closure is its own
/// copy of the sort in the WebAssembly kernel, about 7 kB each.
#[inline(never)]
pub(crate) fn sort_finite(values: &mut [f64]) {
    values.sort_by(|a, b| a.partial_cmp(b).expect("values are finite"));
}
