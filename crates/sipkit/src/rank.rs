//! Rank correlation (Spearman) between aligned SIPs: a diagnostic, not
//! a coherence proof (#16).
//!
//! Spearman is the natural diagnostic for a Gaussian-copula SLURP: the
//! copula fixes the *rank* correlation, while Pearson is attenuated by
//! skewed marginals. A consumer compares a SLURP's recomputed Spearman
//! against the value implied by the published copula — for a Gaussian
//! copula, Spearman = (6/π)·asin(ρ/2) — as one item of the jug#96
//! integrity check, or to confirm dependents still co-move after a
//! coupled input is re-fit (jug#100).
//!
//! ## Explicit limit — read this before using a correlation as evidence
//!
//! A rank correlation is a diagnostic, not proof. It cannot show row
//! alignment or that two SIPs came from the same run: two independent
//! draws from the same copula have the same expected correlation as one
//! coherent pair. The coherence identity (#12) is what says "same set".
//! Whether a saved file is unmodified is checked on the saved bytes
//! outside this crate. Spearman says only "the dependence looks like
//! the copula says it should".
//!
//! ## Ties
//!
//! Tied trials share the average of the ranks they span, as in the
//! standard definition. Continuous draws almost never tie; stored
//! arrays and rounded data can, and the average-rank rule keeps the
//! result well-defined.

use std::fmt;

use crate::sip::Sip;

/// Errors from rank correlation. Correlation is undefined — not zero,
/// not NaN — for the inputs below, so they are typed errors.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum RankError {
    /// The two SIPs have different trial counts (`expected` vs `got`).
    /// Aligned SIPs are the precondition; see #12.
    UnequalLengths { expected: usize, got: usize },
    /// One input is constant (all trials equal), so its ranks have
    /// zero variance and no correlation is defined.
    Constant,
}

impl fmt::Display for RankError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnequalLengths { expected, got } => write!(
                f,
                "rank correlation needs equal-length SIPs: expected {expected}, got {got}"
            ),
            Self::Constant => write!(
                f,
                "rank correlation is undefined for a constant input (all trials equal)"
            ),
        }
    }
}

impl std::error::Error for RankError {}

/// Average ranks (ties averaged); 1-based. `xs` must be non-empty and
/// finite — true of any SIP's trials by construction.
fn ranks(xs: &[f64]) -> Vec<f64> {
    let mut idx: Vec<usize> = (0..xs.len()).collect();
    idx.sort_by(|&a, &b| xs[a].partial_cmp(&xs[b]).expect("trials are finite"));
    let mut r = vec![0.0; xs.len()];
    let mut i = 0;
    while i < idx.len() {
        let mut j = i;
        while j + 1 < idx.len() && xs[idx[j + 1]] == xs[idx[i]] {
            j += 1;
        }
        let avg = (i + j) as f64 / 2.0 + 1.0;
        for k in i..=j {
            r[idx[k]] = avg;
        }
        i = j + 1;
    }
    r
}

/// A column's ranks centred on their mean, with the sum of squares of
/// that centring: everything about one column that Pearson needs and
/// that does not depend on the other column of the pair.
struct Centered {
    deviations: Vec<f64>,
    variance_sum: f64,
}

impl Centered {
    /// Centre the ranks of `xs`. `xs` must be non-empty, finite and
    /// non-constant, as everywhere in this module.
    fn of_ranks(xs: &[f64]) -> Self {
        let r = ranks(xs);
        let mean = r.iter().sum::<f64>() / r.len() as f64;
        let deviations: Vec<f64> = r.iter().map(|x| x - mean).collect();
        let variance_sum = deviations.iter().map(|d| d.powi(2)).sum::<f64>();
        Self {
            deviations,
            variance_sum,
        }
    }
}

/// Pearson correlation of two equal-length centred columns. Callers
/// guarantee both have non-zero variance. Every statistic is computed
/// by the same operations in the same order for a pair and for a
/// matrix, so a matrix entry is the same bits as `spearman` of that pair.
fn pearson(a: &Centered, b: &Centered) -> f64 {
    let cov = a
        .deviations
        .iter()
        .zip(b.deviations.iter())
        .map(|(x, y)| x * y)
        .sum::<f64>();
    cov / (a.variance_sum * b.variance_sum).sqrt()
}

fn is_constant(xs: &[f64]) -> bool {
    xs.iter().all(|&x| x == xs[0])
}

/// Spearman rank correlation between two aligned SIPs: Pearson
/// correlation of their average ranks. Returns a typed error for
/// unequal-length or constant inputs, never NaN. See the module docs
/// for what the result does and does not prove.
pub fn spearman(a: &Sip, b: &Sip) -> Result<f64, RankError> {
    if a.trial_count() != b.trial_count() {
        return Err(RankError::UnequalLengths {
            expected: a.trial_count(),
            got: b.trial_count(),
        });
    }
    if is_constant(a.trials()) || is_constant(b.trials()) {
        return Err(RankError::Constant);
    }
    Ok(pearson(
        &Centered::of_ranks(a.trials()),
        &Centered::of_ranks(b.trials()),
    ))
}

/// Spearman correlation matrix for a whole coherent set: `matrix[i][j]`
/// is the Spearman correlation of `sips[i]` and `sips[j]`; the diagonal
/// is 1.0 and the matrix is symmetric. An empty set gives an empty
/// matrix. Any unequal-length or constant member is a typed error, as
/// for [`spearman`].
///
/// Each member is ranked and centred once, not once per pair; entry
/// `(i, j)` for `i <= j` is the same value as `spearman(sips[i],
/// sips[j])`, bit for bit.
pub fn spearman_matrix(sips: &[&Sip]) -> Result<Vec<Vec<f64>>, RankError> {
    let n = sips.len();
    // Validate in the order the pairs would be visited, so the first
    // error is the one pairwise `spearman` calls would have returned.
    // The diagonal is included: a constant SIP errors instead of
    // silently reporting 1.0.
    let constant: Vec<bool> = sips.iter().map(|s| is_constant(s.trials())).collect();
    for i in 0..n {
        for j in i..n {
            if sips[i].trial_count() != sips[j].trial_count() {
                return Err(RankError::UnequalLengths {
                    expected: sips[i].trial_count(),
                    got: sips[j].trial_count(),
                });
            }
            if constant[i] || constant[j] {
                return Err(RankError::Constant);
            }
        }
    }
    let columns: Vec<Centered> = sips
        .iter()
        .map(|s| Centered::of_ranks(s.trials()))
        .collect();
    let mut out = vec![vec![0.0; n]; n];
    for i in 0..n {
        for j in i..n {
            let r = pearson(&columns[i], &columns[j]);
            out[i][j] = r;
            out[j][i] = r;
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::copula::GaussianCopula;
    use crate::hdr::HdrSeeds;
    use crate::metalog::{Metalog, MetalogBounds};
    use crate::sip::CoherenceId;

    /// Standard logistic Metalog: `M(y) = logit(y)`, exact quantiles.
    fn logistic() -> Metalog {
        Metalog::new(vec![0.0, 1.0], MetalogBounds::Unbounded).unwrap()
    }

    fn seeds(entity: u32) -> HdrSeeds {
        HdrSeeds {
            entity,
            var_id: 1,
            seed3: 0,
            seed4: 0,
        }
    }

    fn fresh_id() -> CoherenceId {
        CoherenceId::fresh_stored().unwrap()
    }

    /// Acceptance criterion (#16): for a Gaussian-copula pair drawn at
    /// rho 0.5 with one seed over 10k trials, the recomputed Spearman is
    /// within a stated tolerance of the value implied by the copula.
    ///
    /// The identity is Spearman = (6/π)·asin(ρ/2) for a Gaussian copula,
    /// so ρ = 0.5 implies ≈ 0.4826. Tolerance ±0.05: Spearman's standard
    /// error is ≈ 1/√(n−1) ≈ 0.01 at n = 10,000, so ±0.05 is ~5 SE —
    /// wide enough that a correct copula essentially never fails it,
    /// narrow enough to catch a missing or wrong coupling. The draw is
    /// seeded, so the test is deterministic.
    #[test]
    fn gaussian_copula_pair_matches_implied_spearman() {
        let m = logistic();
        let copula = GaussianCopula::new(
            vec![vec![1.0, 0.5], vec![0.5, 1.0]],
            vec![m.clone(), m.clone()],
        )
        .unwrap();
        let a = Sip::draw_copula(&copula, 0, &seeds(1956), 1, 10_000).unwrap();
        let b = Sip::draw_copula(&copula, 1, &seeds(1956), 1, 10_000).unwrap();
        let expected = 6.0 / std::f64::consts::PI * (0.5f64 / 2.0).asin();
        let got = spearman(&a, &b).unwrap();
        assert!(
            (got - expected).abs() <= 0.05,
            "Spearman {got} outside implied {expected} +- 0.05"
        );
    }

    #[test]
    fn unequal_lengths_are_an_error_not_nan() {
        let a = Sip::new(vec![1.0, 2.0, 3.0], fresh_id()).unwrap();
        let b = Sip::new(vec![1.0, 2.0], fresh_id()).unwrap();
        assert_eq!(
            spearman(&a, &b).unwrap_err(),
            RankError::UnequalLengths {
                expected: 3,
                got: 2
            }
        );
    }

    #[test]
    fn constant_input_is_an_error_not_nan() {
        let constant = Sip::new(vec![2.0, 2.0, 2.0], fresh_id()).unwrap();
        let varied = Sip::new(vec![1.0, 2.0, 3.0], fresh_id()).unwrap();
        assert_eq!(
            spearman(&constant, &varied).unwrap_err(),
            RankError::Constant
        );
        assert_eq!(
            spearman(&varied, &constant).unwrap_err(),
            RankError::Constant
        );
        assert_eq!(
            spearman(&constant, &constant).unwrap_err(),
            RankError::Constant
        );
    }

    /// Ties share the average of the ranks they span. Hand-computed:
    /// a = [1, 2, 2, 4] ranks [1, 2.5, 2.5, 4]; b = [1, 3, 2, 4] ranks
    /// [1, 3, 2, 4]; Pearson of the ranks is 4.5 / √(4.5 · 5.0).
    #[test]
    fn ties_take_average_ranks() {
        let a = Sip::new(vec![1.0, 2.0, 2.0, 4.0], fresh_id()).unwrap();
        let b = Sip::new(vec![1.0, 3.0, 2.0, 4.0], fresh_id()).unwrap();
        let expected = 4.5 / (4.5 * 5.0f64).sqrt();
        let got = spearman(&a, &b).unwrap();
        assert!(
            (got - expected).abs() < 1e-12,
            "Spearman {got}, expected {expected}"
        );
    }

    #[test]
    fn perfect_positive_and_negative_correlation() {
        let a = Sip::new(vec![1.0, 2.0, 3.0, 4.0], fresh_id()).unwrap();
        let same = Sip::new(vec![1.0, 2.0, 3.0, 4.0], fresh_id()).unwrap();
        let reversed = Sip::new(vec![4.0, 3.0, 2.0, 1.0], fresh_id()).unwrap();
        assert!((spearman(&a, &same).unwrap() - 1.0).abs() < 1e-12);
        assert!((spearman(&a, &reversed).unwrap() + 1.0).abs() < 1e-12);
    }

    #[test]
    fn matrix_is_symmetric_with_unit_diagonal() {
        let m = logistic();
        let copula = GaussianCopula::new(
            vec![
                vec![1.0, 0.5, 0.5],
                vec![0.5, 1.0, 0.5],
                vec![0.5, 0.5, 1.0],
            ],
            vec![m.clone(), m.clone(), m.clone()],
        )
        .unwrap();
        let sips: Vec<Sip> = (0..3)
            .map(|dim| Sip::draw_copula(&copula, dim, &seeds(1956), 1, 10_000).unwrap())
            .collect();
        let refs: Vec<&Sip> = sips.iter().collect();
        let matrix = spearman_matrix(&refs).unwrap();
        let expected = 6.0 / std::f64::consts::PI * (0.5f64 / 2.0).asin();
        for (i, row) in matrix.iter().enumerate() {
            assert!((row[i] - 1.0).abs() < 1e-12, "diagonal {i} not 1.0");
            for (j, &v) in row.iter().enumerate() {
                assert!(
                    (v - matrix[j][i]).abs() < 1e-12,
                    "matrix not symmetric at ({i}, {j})"
                );
                if i != j {
                    assert!(
                        (v - expected).abs() <= 0.05,
                        "matrix[{i}][{j}] {v} outside implied {expected} +- 0.05"
                    );
                }
            }
        }
    }

    #[test]
    fn matrix_errors_on_constant_member() {
        let a = Sip::new(vec![1.0, 2.0, 3.0], fresh_id()).unwrap();
        let constant = Sip::new(vec![5.0, 5.0, 5.0], fresh_id()).unwrap();
        assert_eq!(
            spearman_matrix(&[&a, &constant]).unwrap_err(),
            RankError::Constant
        );
        assert_eq!(
            spearman_matrix(&[&constant]).unwrap_err(),
            RankError::Constant
        );
    }

    /// The matrix ranks each column once; every entry must still be the
    /// same bits as the pairwise `spearman` of its two columns, ties and
    /// the diagonal included.
    #[test]
    fn matrix_entries_are_bitwise_the_pairwise_spearman() {
        let columns: Vec<Vec<f64>> = (0..4u32)
            .map(|c| {
                (0..50u32)
                    .map(|t| {
                        f64::from((t * (7 + 3 * c) + c * c * 5) % 17) / 3.0 + f64::from(t % (c + 2))
                    })
                    .collect()
            })
            .collect();
        let sips: Vec<Sip> = columns
            .into_iter()
            .map(|c| Sip::new(c, fresh_id()).unwrap())
            .collect();
        let refs: Vec<&Sip> = sips.iter().collect();
        let matrix = spearman_matrix(&refs).unwrap();
        for i in 0..sips.len() {
            for j in i..sips.len() {
                let pair = spearman(&sips[i], &sips[j]).unwrap();
                assert_eq!(matrix[i][j].to_bits(), pair.to_bits(), "({i}, {j})");
                assert_eq!(matrix[j][i].to_bits(), pair.to_bits(), "({j}, {i})");
            }
        }
    }

    /// The first error is the one the old pair-by-pair loop (i, then
    /// j >= i) reached first: a length mismatch at (0, 1) beats a
    /// constant column 2, and a constant column 0 beats everything.
    #[test]
    fn matrix_reports_the_first_error_in_pair_order() {
        let ok = Sip::new(vec![1.0, 2.0, 3.0], fresh_id()).unwrap();
        let short = Sip::new(vec![1.0, 2.0], fresh_id()).unwrap();
        let constant = Sip::new(vec![5.0, 5.0, 5.0], fresh_id()).unwrap();
        assert_eq!(
            spearman_matrix(&[&ok, &short, &constant]).unwrap_err(),
            RankError::UnequalLengths {
                expected: 3,
                got: 2
            }
        );
        assert_eq!(
            spearman_matrix(&[&constant, &ok, &short]).unwrap_err(),
            RankError::Constant
        );
        assert_eq!(
            spearman_matrix(&[&ok, &constant, &short]).unwrap_err(),
            RankError::Constant
        );
    }

    #[test]
    fn matrix_of_empty_set_is_empty() {
        assert_eq!(spearman_matrix(&[]).unwrap(), Vec::<Vec<f64>>::new());
    }
}
