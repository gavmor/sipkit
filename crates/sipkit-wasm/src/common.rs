//! Helpers shared by the two kernel binaries (`kernel` and `convert`): argument
//! validation, error construction and flattening. Both binaries use all of
//! them, so none is dead code in either build.

use sipkit::hdr::{HdrSeeds, MAX_SEED};
use sipkit::metalog::MetalogBounds;
use sipkit::sip::CoherenceId;
use wasm_bindgen::prelude::*;

/// `value` as `u32` if it is an integer in `[0, max]`.
pub(crate) fn int_arg(name: &str, value: f64, max: u32) -> Result<u32, JsValue> {
    if value.fract() == 0.0 && (0.0..=f64::from(max)).contains(&value) {
        Ok(value as u32)
    } else {
        Err(js_err(format!(
            "{name} must be an integer in [0, {max}], got {value}"
        )))
    }
}

pub(crate) fn seeds(entity: f64, var_id: f64, seed3: f64, seed4: f64) -> Result<HdrSeeds, JsValue> {
    Ok(HdrSeeds {
        entity: int_arg("entity", entity, MAX_SEED)?,
        var_id: int_arg("varId", var_id, MAX_SEED)?,
        seed3: int_arg("seed3", seed3, MAX_SEED)?,
        seed4: int_arg("seed4", seed4, MAX_SEED)?,
    })
}

/// Every failure is thrown as an `Error` whose `message` is `e`'s `Display`
/// text: a kernel error's own message, or one written in this file.
pub(crate) fn js_err<E: std::fmt::Display>(e: E) -> JsValue {
    JsError::new(&e.to_string()).into()
}

pub(crate) fn metalog_bounds(lower_bound: Option<f64>, upper_bound: Option<f64>) -> MetalogBounds {
    match (lower_bound, upper_bound) {
        (Some(lower), Some(upper)) => MetalogBounds::Bounded { lower, upper },
        (Some(lower), None) => MetalogBounds::Lower(lower),
        (None, Some(upper)) => MetalogBounds::Upper(upper),
        (None, None) => MetalogBounds::Unbounded,
    }
}

/// The coherence id for trials handed in as bare arrays: a fixed
/// placeholder. Rank correlation and conversion read only the trials, so
/// nothing here claims the arrays were drawn together, and no system
/// randomness is needed.
pub(crate) fn placeholder_id() -> CoherenceId {
    CoherenceId::from_bytes([0u8; 32])
}

// Plain loops below, not iterator adapters: this binary is fetched on every
// page load, and `flatten` / `collect::<Result<_, _>>` each cost a kilobyte
// or two of code here.
pub(crate) fn flatten_row_major(matrix: &[Vec<f64>]) -> Vec<f64> {
    let mut flat = Vec::with_capacity(matrix.len() * matrix.len());
    for row in matrix {
        flat.extend_from_slice(row);
    }
    flat
}

/// The length of each of the `dim` equal columns of a column-major slice of
/// `len` elements.
pub(crate) fn column_length(dim: usize, len: usize) -> Result<usize, JsValue> {
    if len == 0 || !len.is_multiple_of(dim) {
        return Err(js_err(format!(
            "Expected a positive multiple of {dim} elements ({dim} columns of equal length), got {len}"
        )));
    }
    Ok(len / dim)
}
