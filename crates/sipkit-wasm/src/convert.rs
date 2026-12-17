//! The stored-to-virtual conversion: everything in `@gavmor/sipkit-core/convert`,
//! built as a second binary so a page that never converts does not fetch it.

use crate::common::{
    column_length, flatten_row_major, int_arg, js_err, metalog_bounds, placeholder_id, seeds,
};
use sipkit::convert::ConversionOptions;
use sipkit::metalog::MAX_TERMS;
use sipkit::slurp::{Provenance, Slurp, StoredSip};
use wasm_bindgen::prelude::*;

// ---------------------------------------------------------------------------
// 8. Stored-array -> Virtual Conversion Export (kernel `convert` module)
// ---------------------------------------------------------------------------

/// Result of `convertToVirtual`: the fitted virtual group as numbers, and
/// the before/after comparison that judges the conversion. All fields are
/// read-only; each read copies the value out of WASM memory. Call `free()`
/// when done.
#[wasm_bindgen(getter_with_clone)]
pub struct WasmConversion {
    /// Names of the converted SIPs; the order of every row below.
    #[wasm_bindgen(readonly)]
    pub names: Vec<String>,
    /// Coefficients per fitted Metalog: the row length of `coefficients`.
    #[wasm_bindgen(readonly)]
    pub terms: u32,
    /// Row-major, one row of `terms` Metalog coefficients per name. Evaluate
    /// them with the bounds the conversion was given.
    #[wasm_bindgen(readonly)]
    pub coefficients: Vec<f64>,
    /// Row-major `n * n` Gaussian correlation matrix the group draws with,
    /// calibrated from the stored Spearman matrix; `[1]` for a single SIP.
    #[wasm_bindgen(readonly)]
    pub correlation: Vec<f64>,
    /// One row `[entity, varId, seed3, seed4]` per name: the HDR stream each
    /// marginal draws from, in the layout `gaussianCopulaBatch` takes.
    #[wasm_bindgen(readonly, js_name = "seedsFlat")]
    pub seeds_flat: Vec<u32>,
    /// The kernel's statement of how the conversion loses information.
    #[wasm_bindgen(readonly)]
    pub lossiness: String,
    /// Row-major, one row `[P10, P50, P90]` per name: the stored trials.
    #[wasm_bindgen(readonly, js_name = "storedPercentiles")]
    pub stored_percentiles: Vec<f64>,
    /// Row-major, one row `[P10, P50, P90]` per name: the fitted virtual
    /// SIPs drawn over the same trial window.
    #[wasm_bindgen(readonly, js_name = "virtualPercentiles")]
    pub virtual_percentiles: Vec<f64>,
    /// Row-major `n * n` Spearman matrix of the stored trials.
    #[wasm_bindgen(readonly, js_name = "spearmanBefore")]
    pub spearman_before: Vec<f64>,
    /// Row-major `n * n` Spearman matrix of the virtual draw.
    #[wasm_bindgen(readonly, js_name = "spearmanAfter")]
    pub spearman_after: Vec<f64>,
}

/// The conversion runs on a throwaway kernel bundle holding only the stored
/// arrays; these fill its required fields and are never returned.
const CONVERSION_PLACEHOLDER: &str = "convertToVirtual";

/// Converts aligned stored trial arrays to one virtual group: a Metalog of
/// `terms` terms fitted to each array, coupled by a Gaussian copula
/// calibrated from their Spearman matrix. Numbers in, numbers out: no JSON.
///
/// `columns_flat` is **column-major** with `names.length` columns of equal
/// length, as in `spearmanMatrix`. The seeds are the group's HDR seed set
/// (dimension `i` draws from `varId + i`); the bounds apply to every fitted
/// marginal, as in `metalogBatch`.
///
/// The virtual trials behind the comparison are counters `1..=count` of
/// `gaussianCopulaBatch(n, 1, count, seedsFlat, choleskyDecompose(n,
/// correlation))`, each layer through `metalogBatch` with its coefficient
/// row and the same bounds. A single SIP has no copula: it is the direct
/// draw `hdrMetalogBatch` over its one seed row.
///
/// **Lossy**: the result carries the comparison (percentiles and Spearman
/// before and after) and the kernel's lossiness statement; judging it is
/// the caller's decision.
///
/// Throws an `Error` when `names` is empty or the length is not a positive
/// multiple of `names.length`, and with the kernel's message for an empty
/// or duplicate name, a non-finite trial, a constant column, a trial at or
/// beyond a bound, a fit that fails, or a calibrated matrix that is not
/// positive semidefinite.
#[wasm_bindgen(js_name = "convertToVirtual")]
#[allow(clippy::too_many_arguments)]
pub fn convert_to_virtual(
    names: Vec<String>,
    columns_flat: &[f64],
    entity: f64,
    var_id: f64,
    seed3: f64,
    seed4: f64,
    terms: f64,
    lower_bound: Option<f64>,
    upper_bound: Option<f64>,
) -> Result<WasmConversion, JsValue> {
    let options = ConversionOptions {
        seeds: seeds(entity, var_id, seed3, seed4)?,
        terms: int_arg("terms", terms, MAX_TERMS as u32)? as usize,
        bounds: metalog_bounds(lower_bound, upper_bound),
        group_name: CONVERSION_PLACEHOLDER.to_string(),
    };
    let dim = names.len();
    if dim == 0 {
        return Err(js_err("names must not be empty"));
    }
    let count = column_length(dim, columns_flat.len())?;
    let mut stored = Vec::with_capacity(dim);
    for (name, column) in names.into_iter().zip(columns_flat.chunks_exact(count)) {
        stored.push(StoredSip::new(name, column.to_vec(), placeholder_id()).map_err(js_err)?);
    }
    let source = Slurp::new(
        CONVERSION_PLACEHOLDER.to_string(),
        "1".to_string(),
        Provenance {
            source: CONVERSION_PLACEHOLDER.to_string(),
            retrieved: String::new(),
            method: String::new(),
        },
        count,
        1,
        Vec::new(),
        stored,
    )
    .map_err(js_err)?;
    let conversion = source.to_virtual(options).map_err(js_err)?;

    // The source had no groups, so the one group is the converted one.
    let group = conversion
        .slurp
        .groups
        .into_iter()
        .next()
        .ok_or_else(|| js_err("conversion produced no virtual group"))?;
    let terms = group.marginals[0].metalog.coefficients().len();
    let mut coefficients = Vec::with_capacity(dim * terms);
    let mut seeds_flat = Vec::with_capacity(dim * 4);
    for (i, marginal) in group.marginals.iter().enumerate() {
        coefficients.extend_from_slice(marginal.metalog.coefficients());
        // The kernel's group rule: dimension `i` draws from `var_id + i`.
        seeds_flat.extend([
            group.seeds.entity,
            group.seeds.var_id + i as u32,
            group.seeds.seed3,
            group.seeds.seed4,
        ]);
    }

    let report = conversion.report;
    let mut names = Vec::with_capacity(dim);
    let mut stored_percentiles = Vec::with_capacity(dim * 3);
    let mut virtual_percentiles = Vec::with_capacity(dim * 3);
    for row in report.per_sip {
        names.push(row.name);
        stored_percentiles.extend([row.stored_p10, row.stored_p50, row.stored_p90]);
        virtual_percentiles.extend([row.virtual_p10, row.virtual_p50, row.virtual_p90]);
    }

    Ok(WasmConversion {
        names,
        terms: terms as u32,
        coefficients,
        // A single SIP is a direct draw: the kernel stores no matrix.
        correlation: match &group.correlation {
            Some(matrix) => flatten_row_major(matrix),
            None => vec![1.0],
        },
        seeds_flat,
        lossiness: report.lossiness.to_string(),
        stored_percentiles,
        virtual_percentiles,
        spearman_before: flatten_row_major(&report.spearman_before),
        spearman_after: flatten_row_major(&report.spearman_after),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Three aligned columns of 60 trials from a fixed generator, rounded to
    /// one decimal so every column has tied trials, correlated by
    /// construction (b follows a, c opposes it).
    fn columns() -> Vec<f64> {
        let (n, count) = (3usize, 60usize);
        let mut state: u64 = 0x2545F4914F6CDD1D;
        let mut next = || {
            state = state
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            ((state >> 33) % 1000) as f64 / 1000.0
        };
        let mut cols = vec![0.0; n * count];
        for t in 0..count {
            let a = next();
            let b = next();
            let c = next();
            cols[t] = (a * 100.0).round() / 10.0;
            cols[count + t] = ((0.7 * a + 0.3 * b) * 100.0).round() / 10.0;
            cols[2 * count + t] = ((0.5 - 0.4 * a + 0.2 * c) * 100.0).round() / 10.0;
        }
        cols
    }

    fn names(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    /// Pins every number `convertToVirtual` returned on `main` at 0.2.1,
    /// bit for bit (`assert_eq!` on `f64`s, no tolerance), before the
    /// rank matrix ranked each column once and the group drew its copula
    /// once. A change to any of them shows up here as a different number.
    /// The values come from the same libm as the kernel's own tests, so
    /// they are exact on the CI platform (x86-64 Linux).
    #[test]
    fn three_columns_with_ties_match_main() {
        let cols = columns();
        let r = convert_to_virtual(
            names(&["a", "b", "c"]),
            &cols,
            1.0,
            100.0,
            7.0,
            9.0,
            3.0,
            None,
            None,
        )
        .ok()
        .unwrap();
        assert_eq!(r.names, names(&["a", "b", "c"]));
        assert_eq!(r.terms, 3);
        assert_eq!(
            r.coefficients,
            [
                5.069626619928554,
                1.7655593117479114,
                0.24769425042628387,
                5.04799644234043,
                1.4161089592219056,
                0.2984431833801927,
                3.8845883745606513,
                0.8005235139368545,
                -0.06082355474300159
            ]
        );
        assert_eq!(
            r.correlation,
            [
                1.0,
                0.9270518518714024,
                -0.9024219491604597,
                0.9270518518714024,
                1.0,
                -0.8553343673796119,
                -0.9024219491604597,
                -0.8553343673796119,
                1.0
            ]
        );
        assert_eq!(r.seeds_flat, [1, 100, 7, 9, 1, 101, 7, 9, 1, 102, 7, 9]);
        assert_eq!(
            r.stored_percentiles,
            [1.2, 4.4, 9.3, 2.0, 5.0, 8.9, 2.0, 4.0, 5.5]
        );
        assert_eq!(
            r.virtual_percentiles,
            [
                1.9281610359462609,
                3.977258615121714,
                9.498179591769235,
                2.3934444956078686,
                4.438137920460272,
                8.923044280428542,
                2.0705795578955675,
                4.143455108532179,
                5.787922634762647
            ]
        );
        assert_eq!(
            r.spearman_before,
            [
                1.0,
                0.9204954718167229,
                -0.8940468467218279,
                0.9204954718167229,
                1.0,
                -0.8439868201773516,
                -0.8940468467218279,
                -0.8439868201773516,
                1.0
            ]
        );
        assert_eq!(
            r.spearman_after,
            [
                1.0,
                0.882745207001945,
                -0.8559044178938594,
                0.882745207001945,
                1.0,
                -0.8171158655181995,
                -0.8559044178938594,
                -0.8171158655181995,
                1.0
            ]
        );
        assert!(
            r.lossiness
                .starts_with("Lossy: the Gaussian copula reproduces")
        );
    }

    /// One column and both bounds: the no-copula path (a direct draw).
    #[test]
    fn single_bounded_column_matches_main() {
        let cols = columns();
        let r = convert_to_virtual(
            names(&["a"]),
            &cols[..60],
            1.0,
            100.0,
            7.0,
            9.0,
            3.0,
            Some(-1.0),
            Some(20.0),
        )
        .ok()
        .unwrap();
        assert_eq!(
            r.coefficients,
            [
                -0.9176863437632076,
                0.4620887935235143,
                -0.18073358526690875
            ]
        );
        assert_eq!(r.correlation, [1.0]);
        assert_eq!(r.stored_percentiles, [1.2, 4.4, 9.3]);
        assert_eq!(
            r.virtual_percentiles,
            [1.7109380975842776, 3.759588815819935, 9.500363338307276]
        );
        assert_eq!(r.spearman_before, [1.0]);
        assert_eq!(r.spearman_after, [1.0]);
    }
}
