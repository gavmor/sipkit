//! Least-squares fit of a Metalog to quantile points.
//!
//! The metalog quantile function is linear in its coefficients,
//! `M(y) = Σ a_j g_j(y)`, so fitting is linear least squares on the design
//! matrix built from the basis functions [`crate::metalog::basis_row`]. The
//! normal equations are solved with the Cholesky factorisation already in
//! [`crate::copula`] — no linear-algebra dependency is added.

use std::fmt;

use crate::copula::cholesky;
use crate::metalog::{MAX_TERMS, MIN_TERMS, Metalog, MetalogBounds, MetalogError, basis_row};

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum FitError {
    /// Term count outside `[MIN_TERMS, MAX_TERMS]`.
    TermCount(usize),
    /// Fewer quantile points than terms: the fit would be underdetermined.
    TooFewPoints { points: usize, terms: usize },
    /// Probability outside `(0, 1)`.
    ProbabilityOutOfRange { index: usize, value: f64 },
    /// Value is not finite.
    NonFiniteValue { index: usize, value: f64 },
    /// Value outside the bounds the fit inverts (e.g. `<= lower` for a
    /// `Lower` fit, where the target is `ln(x − lower)`).
    ValueOutsideBounds { index: usize, value: f64 },
    /// The same probability appears twice: the design matrix would have
    /// two identical rows.
    DuplicateProbability { index: usize, value: f64 },
    /// The normal equations are singular — the design has no unique
    /// least-squares solution.
    SingularDesign,
    /// The solved coefficients failed [`Metalog::new`] validation.
    Metalog(MetalogError),
}

impl fmt::Display for FitError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TermCount(k) => write!(
                f,
                "metalog fit needs {MIN_TERMS} to {MAX_TERMS} terms, got {k}"
            ),
            Self::TooFewPoints { points, terms } => write!(
                f,
                "metalog fit needs at least {terms} quantile points for {terms} terms, got {points}"
            ),
            Self::ProbabilityOutOfRange { index, value } => write!(
                f,
                "quantile point {index} has probability {value}, outside (0, 1)"
            ),
            Self::NonFiniteValue { index, value } => {
                write!(f, "quantile point {index} has non-finite value {value}")
            }
            Self::ValueOutsideBounds { index, value } => write!(
                f,
                "quantile point {index} has value {value}, outside the fitted bounds"
            ),
            Self::DuplicateProbability { index, value } => {
                write!(f, "quantile point {index} duplicates probability {value}")
            }
            Self::SingularDesign => write!(
                f,
                "metalog fit design is singular: no unique least-squares solution"
            ),
            Self::Metalog(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for FitError {}

/// Solve `L Lᵀ a = b` for `a`, where `L` is a lower-triangular Cholesky
/// factor. A zero diagonal means the normal equations are singular.
fn solve_cholesky(l: &[Vec<f64>], b: &[f64]) -> Result<Vec<f64>, FitError> {
    let z = forward_substitute(l, b)?;
    back_substitute(l, &z)
}

/// Forward substitution: solve `L z = b` for `z`.
fn forward_substitute(l: &[Vec<f64>], b: &[f64]) -> Result<Vec<f64>, FitError> {
    let n = b.len();
    let mut z = vec![0.0; n];
    for i in 0..n {
        if l[i][i] == 0.0 {
            return Err(FitError::SingularDesign);
        }
        let mut s = b[i];
        for j in 0..i {
            s -= l[i][j] * z[j];
        }
        z[i] = s / l[i][i];
    }
    Ok(z)
}

/// Back substitution: solve `Lᵀ a = z` for `a`. Only called after
/// forward substitution has verified every diagonal is non-zero.
fn back_substitute(l: &[Vec<f64>], z: &[f64]) -> Result<Vec<f64>, FitError> {
    let n = z.len();
    let mut a = vec![0.0; n];
    for i in (0..n).rev() {
        let mut s = z[i];
        for j in (i + 1)..n {
            s -= l[j][i] * a[j];
        }
        a[i] = s / l[i][i];
    }
    Ok(a)
}

/// Transform one value into the space the basis is fitted to (the
/// inverse of `Metalog::quantile` for the bounds); errors on
/// out-of-bounds or non-finite results.
fn transform_value(bounds: MetalogBounds, x: f64, index: usize) -> Result<f64, FitError> {
    let t = match bounds {
        MetalogBounds::Unbounded => x,
        MetalogBounds::Lower(lower) => {
            if x <= lower {
                return Err(FitError::ValueOutsideBounds { index, value: x });
            }
            (x - lower).ln()
        }
        MetalogBounds::Upper(upper) => {
            if x >= upper {
                return Err(FitError::ValueOutsideBounds { index, value: x });
            }
            -(upper - x).ln()
        }
        MetalogBounds::Bounded { lower, upper } => {
            if x <= lower || x >= upper {
                return Err(FitError::ValueOutsideBounds { index, value: x });
            }
            ((x - lower) / (upper - x)).ln()
        }
    };
    if !t.is_finite() {
        return Err(FitError::ValueOutsideBounds { index, value: x });
    }
    Ok(t)
}

/// Duplicated probabilities would put two identical rows in the design.
fn check_unique_probabilities(points: &[(f64, f64)]) -> Result<(), FitError> {
    let mut ys: Vec<f64> = points.iter().map(|p| p.0).collect();
    ys.sort_by(|a, b| a.partial_cmp(b).expect("probabilities are finite"));
    for w in ys.windows(2) {
        if w[0] == w[1] {
            let index = points.iter().position(|p| p.0 == w[0]).unwrap_or(0);
            return Err(FitError::DuplicateProbability { index, value: w[0] });
        }
    }
    Ok(())
}

/// Fit a Metalog to quantile points by linear least squares on the metalog
/// basis.
///
/// `points` are `(probability y, value x)` pairs with `0 < y < 1`; `terms`
/// is the metalog term count (`MIN_TERMS..=MAX_TERMS`). With exactly
/// `terms` points the fit interpolates them (when the design is
/// non-singular); with more points it is the least-squares fit.
///
/// Bounds choose the transform, inverting [`Metalog::quantile`]:
///
/// - `Unbounded`: fit `x` directly.
/// - `Lower(b)`: fit `ln(x − b)`; requires every `x > b`.
/// - `Upper(b)`: fit `−ln(b − x)`; requires every `x < b`.
/// - `Bounded { lower, upper }`: fit `ln((x − lower) / (upper − x))`;
///   requires `lower < x < upper`.
///
/// Deaths and people-in-need are non-negative, so the natural fit for them
/// is `Lower(0)`: the fitted distribution then has support `(0, ∞)` and can
/// never sample a negative count. A point at or below the bound is an error,
/// never silently clipped or dropped.
///
/// Errors, never silent degradation: fewer points than terms, a probability
/// outside `(0, 1)`, a non-finite or out-of-bounds value, a duplicated
/// probability, or a singular design.
pub fn fit_from_quantiles(
    points: &[(f64, f64)],
    terms: usize,
    bounds: MetalogBounds,
) -> Result<Metalog, FitError> {
    if !(MIN_TERMS..=MAX_TERMS).contains(&terms) {
        return Err(FitError::TermCount(terms));
    }
    if points.len() < terms {
        return Err(FitError::TooFewPoints {
            points: points.len(),
            terms,
        });
    }

    // Validate each point and transform its value into the space the basis
    // is fitted to.
    let mut targets = Vec::with_capacity(points.len());
    for (i, &(y, x)) in points.iter().enumerate() {
        if !(y > 0.0 && y < 1.0) {
            return Err(FitError::ProbabilityOutOfRange { index: i, value: y });
        }
        if !x.is_finite() {
            return Err(FitError::NonFiniteValue { index: i, value: x });
        }
        targets.push(transform_value(bounds, x, i)?);
    }

    check_unique_probabilities(points)?;

    // Normal equations: A = XᵀX, b = Xᵀt.
    let k = terms;
    let mut a_mat = vec![vec![0.0; k]; k];
    let mut b_vec = vec![0.0; k];
    let mut row = vec![0.0; k];
    for (i, &(y, _)) in points.iter().enumerate() {
        basis_row(y, &mut row);
        for r in 0..k {
            b_vec[r] += row[r] * targets[i];
            for c in 0..k {
                a_mat[r][c] += row[r] * row[c];
            }
        }
    }
    // XᵀX is square, finite and symmetric by construction, so the only
    // Cholesky failure mode is a non-positive-definite (singular) design.
    let l = cholesky(&a_mat).map_err(|_| FitError::SingularDesign)?;
    let coeffs = solve_cholesky(&l, &b_vec)?;
    Metalog::new(coeffs, bounds).map_err(FitError::Metalog)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64, rel: f64) -> bool {
        // Absolute floor of 1.0 so a target of exactly 0.0 still allows
        // floating-point noise in the fitted value.
        (a - b).abs() <= rel * b.abs().max(1.0)
    }

    /// UCDP low / best / high death tolls for Ukraine, from the treemap v2
    /// methodology notes.
    const UKRAINE: [(f64, f64); 3] = [(0.10, 87_321.0), (0.50, 94_741.0), (0.90, 140_889.0)];

    #[test]
    fn recovers_known_quantiles() {
        let m = fit_from_quantiles(&UKRAINE, 3, MetalogBounds::Lower(0.0)).unwrap();
        for &(y, x) in &UKRAINE {
            let q = m.quantile(y);
            assert!(close(q, x, 0.01), "y={y}: fitted quantile {q}, want {x}");
        }
    }

    #[test]
    fn lower_fit_stays_positive() {
        let m = fit_from_quantiles(&UKRAINE, 3, MetalogBounds::Lower(0.0)).unwrap();
        let mut y = 0.01;
        while y < 0.99 {
            let q = m.quantile(y);
            assert!(q.is_finite() && q > 0.0, "y={y}: quantile {q}");
            y += 0.01;
        }
    }

    #[test]
    fn unbounded_fit_recovers_points() {
        let points = [(0.10, -4.0), (0.50, 0.0), (0.90, 4.0)];
        let m = fit_from_quantiles(&points, 3, MetalogBounds::Unbounded).unwrap();
        for &(y, x) in &points {
            assert!(
                close(m.quantile(y), x, 0.01),
                "y={y}: fitted quantile {}, want {x}",
                m.quantile(y)
            );
        }
    }

    #[test]
    fn round_trip_recovers_coefficients() {
        // Fit quantiles sampled from a known Metalog: the square case
        // (3 points, 3 terms) must recover the coefficients.
        let a = vec![0.5, 2.0, 0.3];
        let m = Metalog::new(a.clone(), MetalogBounds::Unbounded).unwrap();
        let points: Vec<(f64, f64)> = [0.10, 0.50, 0.90]
            .iter()
            .map(|&y| (y, m.quantile(y)))
            .collect();
        let fitted = fit_from_quantiles(&points, 3, MetalogBounds::Unbounded).unwrap();
        for (got, want) in fitted.coefficients().iter().zip(a.iter()) {
            assert!(close(*got, *want, 1e-6), "coefficient {got}, want {want}");
        }
    }

    #[test]
    fn basis_row_agrees_with_quantile() {
        // Independent check that basis_row is the basis quantile() uses:
        // dot(coeffs, basis_row(y)) must equal the unbounded quantile.
        let a = vec![1.5, -0.7, 0.3, 0.2, -0.1, 0.05];
        let m = Metalog::new(a.clone(), MetalogBounds::Unbounded).unwrap();
        for y in [0.01, 0.1, 0.25, 0.5, 0.75, 0.9, 0.99] {
            let mut g = vec![0.0; a.len()];
            basis_row(y, &mut g);
            let dot: f64 = a.iter().zip(g.iter()).map(|(a, g)| a * g).sum();
            assert!(
                (dot - m.quantile(y)).abs() < 1e-12,
                "y={y}: dot {dot} != quantile {}",
                m.quantile(y)
            );
        }
    }

    #[test]
    fn too_few_points_errors() {
        let err = fit_from_quantiles(&UKRAINE[..2], 3, MetalogBounds::Lower(0.0)).unwrap_err();
        assert_eq!(
            err,
            FitError::TooFewPoints {
                points: 2,
                terms: 3
            }
        );
    }

    #[test]
    fn term_count_errors() {
        assert_eq!(
            fit_from_quantiles(&UKRAINE, 1, MetalogBounds::Lower(0.0)).unwrap_err(),
            FitError::TermCount(1)
        );
        assert_eq!(
            fit_from_quantiles(&UKRAINE, 17, MetalogBounds::Lower(0.0)).unwrap_err(),
            FitError::TermCount(17)
        );
    }

    #[test]
    fn non_positive_value_with_lower_bound_errors() {
        let points = [(0.10, 0.0), (0.50, 94_741.0), (0.90, 140_889.0)];
        assert_eq!(
            fit_from_quantiles(&points, 3, MetalogBounds::Lower(0.0)).unwrap_err(),
            FitError::ValueOutsideBounds {
                index: 0,
                value: 0.0
            }
        );
        let points = [(0.10, -5.0), (0.50, 94_741.0), (0.90, 140_889.0)];
        assert!(matches!(
            fit_from_quantiles(&points, 3, MetalogBounds::Lower(0.0)).unwrap_err(),
            FitError::ValueOutsideBounds { index: 0, .. }
        ));
    }

    #[test]
    fn probability_outside_unit_interval_errors() {
        for bad_y in [0.0, 1.0, -0.1, 1.5, f64::NAN] {
            let points = [(bad_y, 87_321.0), (0.50, 94_741.0), (0.90, 140_889.0)];
            assert!(
                matches!(
                    fit_from_quantiles(&points, 3, MetalogBounds::Lower(0.0)).unwrap_err(),
                    FitError::ProbabilityOutOfRange { .. }
                ),
                "y={bad_y} should error"
            );
        }
    }

    #[test]
    fn duplicate_probability_errors() {
        let points = [(0.50, 87_321.0), (0.50, 94_741.0), (0.90, 140_889.0)];
        assert!(matches!(
            fit_from_quantiles(&points, 3, MetalogBounds::Lower(0.0)).unwrap_err(),
            FitError::DuplicateProbability { value, .. } if value == 0.50
        ));
    }

    #[test]
    fn sudan_three_term_fit_stays_monotone() {
        // The 3-term fit to the 5-point Sudan deaths set must stay monotone
        // on the sampled range, or sampling would draw from a
        // non-quantile function. Higher term counts do not hold here — see
        // the next test — which is why the treemap binary defaults to 3.
        let points = [
            (0.05, 18_447.0),
            (0.10, 20_198.0),
            (0.50, 62_775.0),
            (0.90, 75_174.0),
            (0.95, 75_174.0),
        ];
        let m = fit_from_quantiles(&points, 3, MetalogBounds::Lower(0.0)).unwrap();
        assert!(
            is_monotone_range(&m, 0.001, 0.999, 0.001),
            "3-term Sudan fit is not monotone on the sampled range"
        );
    }

    fn is_monotone(m: &Metalog) -> bool {
        is_monotone_range(m, 0.01, 0.99, 0.01)
    }

    /// Is `m` strictly increasing (and finite) over `[start, end)` at the
    /// given step? The 3-term pin below needs the finer grid, so the range
    /// and step are parameters rather than baked into the helper.
    fn is_monotone_range(m: &Metalog, start: f64, end: f64, step: f64) -> bool {
        let mut prev = 0.0f64;
        let mut y = start;
        while y < end {
            let q = m.quantile(y);
            if !(q.is_finite() && q > prev) {
                return false;
            }
            prev = q;
            y += step;
        }
        true
    }

    #[test]
    fn sudan_higher_term_fits_are_non_monotone() {
        // Pins a real hazard: the 4-term fit dips around y≈0.84 and the
        // 5-term (interpolating) fit dips at y≈0.02, so neither is a valid
        // quantile function on the sampled range. Exact interpolation is
        // not automatically safe — term count is a modelling choice, and
        // the treemap binary defaults to 3 terms for this reason.
        let points = [
            (0.05, 18_447.0),
            (0.10, 20_198.0),
            (0.50, 62_775.0),
            (0.90, 75_174.0),
            (0.95, 75_174.0),
        ];
        for k in [4, 5] {
            let m = fit_from_quantiles(&points, k, MetalogBounds::Lower(0.0)).unwrap();
            assert!(
                !is_monotone(&m),
                "expected the {k}-term Sudan fit to be non-monotone"
            );
        }
    }

    #[test]
    fn least_squares_smooths_overdetermined_points() {
        // Five Sudan-style points, three terms: the fit cannot hit all five
        // exactly, but the median point should be reproduced closely.
        let points = [
            (0.05, 18_447.0),
            (0.10, 20_198.0),
            (0.50, 62_775.0),
            (0.90, 75_174.0),
            (0.95, 75_174.0),
        ];
        let m = fit_from_quantiles(&points, 3, MetalogBounds::Lower(0.0)).unwrap();
        // Least squares in log space smooths: the fitted median sits ~5%
        // below the input median (59,552 vs 62,775) because the low-tail
        // points pull the log-scale fit down. That is the documented cost
        // of smoothing with fewer terms than points, not a fit failure.
        assert!(
            close(m.quantile(0.50), 62_775.0, 0.10),
            "median {} vs 62775",
            m.quantile(0.50)
        );
        assert!(m.quantile(0.05) < m.quantile(0.50));
        assert!(m.quantile(0.50) < m.quantile(0.95));
        assert!(m.quantile(0.05) > 0.0 && m.quantile(0.95) > 0.0);
    }
}
