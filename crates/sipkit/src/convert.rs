//! Convert a stored-array Slurp to a virtual (Metalog + Gaussian
//! copula) Slurp as a new version, with a before/after comparison (#23).
//!
//! ## Pipeline
//!
//! 1. The stored SIPs must form one coherent set: same trial count,
//!    otherwise a typed error (`UnequalStoredLengths`) — a copula
//!    couples aligned trials, and `Slurp::new` does not itself enforce
//!    equal stored lengths, so the conversion checks.
//! 2. Rank correlation: the Spearman matrix of the stored trials
//!    (`rank::spearman_matrix`, #16).
//! 3. Calibration: each off-diagonal Spearman value `s` becomes a
//!    Gaussian correlation `ρ = 2·sin(π·s/6)` — the inverse of the
//!    Gaussian-copula identity `Spearman = (6/π)·asin(ρ/2)` (stated
//!    specification in `Rank.lean`; the identity itself is a deferred
//!    theorem, not proven here). The calibrated matrix is used as-is:
//!    if it is not positive semidefinite, the copula constructor
//!    errors (`NotPositiveSemidefinite`) — never silently clipped,
//!    per the copula module's rule. The diagonal is 1.0 by
//!    construction; values are clamped to `[-1, 1]` as floating-point
//!    hygiene (the Pearson ratio can overshoot by an ulp).
//! 4. Marginals: each stored SIP's trials are sorted and fitted with
//!    `fit_from_quantiles` (#11) at plotting positions
//!    `yᵢ = (i+1)/(n+1)` — every trial becomes a fit point, so the
//!    fit sees the whole empirical quantile function, not a few
//!    stated points. The fit inherits #11's properties: least
//!    squares on the metalog basis, and it does **not** validate
//!    monotonicity — a non-monotone fit is a modelling hazard the
//!    comparison below can expose but does not refuse.
//! 5. The new version: same name, bumped version
//!    ([`bump_version`]), the original's groups carried over
//!    unchanged, the stored SIPs replaced by one new virtual group
//!    (the caller-supplied seed set, which must not collide with an
//!    existing group's seed set — `DuplicateSeedSet` otherwise), and
//!    the trial count set to the stored arrays' length. The original
//!    bundle is never mutated: `convert_to_virtual` takes `&Slurp`
//!    and returns a new one. A single stored SIP becomes a
//!    direct-draw group (no copula); two or more become a Gaussian
//!    copula group.
//! 6. Comparison: the new group is drawn over the same trial window
//!    and each SIP's P10/P50/P90 (nearest-rank, `Sip::percentile`)
//!    is compared stored-vs-virtual, with the Spearman matrix before
//!    and after.
//!
//! ## Lossiness — read this before trusting a conversion
//!
//! The conversion is lossy, in two independent ways, and the
//! comparison carries the statement in its output
//! ([`LOSSY_NOTE`], printed by the report's `Display`), not just
//! here:
//!
//! * **Dependence:** the Gaussian copula approximates the stored
//!   dependence by its rank correlation alone. Non-Gaussian
//!   dependence (tail dependence, asymmetry, multimodality) is
//!   dropped — the fitted copula reproduces the Spearman matrix, not
//!   the joint distribution. Two stored sets with the same marginals
//!   and the same Spearman matrix convert identically even if their
//!   joint behaviour differs.
//! * **Marginals:** the Metalog fit smooths the empirical quantiles
//!   (least squares, `terms` coefficients over `n` points). The
//!   fitted P10/P50/P90 are close to the stored ones, not equal, and
//!   the fit can be non-monotone (see step 4).
//!
//! The comparison judges the loss: if the before/after P10/P50/P90
//! or the Spearman matrices differ by more than the caller accepts,
//! the conversion should not be trusted — but no threshold is built
//! in here, because "acceptable" is a modelling decision, not a
//! kernel fact.
//!
//! ## Calibration limits
//!
//! * Spearman is estimated from finite trials: its standard error is
//!   ≈ `1/√(n−1)` (≈ 0.01 at n = 10,000), so the calibrated ρ
//!   carries sampling noise of the same order.
//! * The calibration assumes the stored dependence is Gaussian. For
//!   a genuinely Gaussian pair the calibrated ρ recovers the copula
//!   parameter (up to the sampling noise above); for anything else
//!   it is the Gaussian correlation with the same rank correlation —
//!   the best Gaussian approximation, not the true dependence.
//! * A constant stored SIP has no defined rank correlation
//!   (`RankError::Constant`) and the conversion fails with a typed
//!   error rather than dropping the comparison silently.
//!
//! Out of scope: WASM endpoints (none in this PR — a follow-up if
//! the cabinet needs one), and any automatic judgement of the
//! comparison.

use std::fmt;

use crate::copula::CopulaError;
use crate::fit::{FitError, fit_from_quantiles};
use crate::hdr::HdrSeeds;
use crate::metalog::MetalogBounds;
use crate::rank::{RankError, spearman_matrix};
use crate::sip::{Sip, SipError};
use crate::slurp::{NamedMetalog, Slurp, SlurpError, SlurpGroup};

/// The lossiness statement the conversion comparison carries. See the
/// module docs for the two ways a conversion loses information.
pub const LOSSY_NOTE: &str = "Lossy: the Gaussian copula reproduces the \
stored rank correlation, not the joint distribution — non-Gaussian \
dependence (tail dependence, asymmetry, multimodality) is only \
approximated. The Metalog marginals are least-squares fits to the \
empirical quantiles, not the stored trials themselves.";

/// Options for [`convert_to_virtual`]: the seed set for the new
/// virtual group, the Metalog term count and bounds shared by all
/// fitted marginals, and the new group's name.
#[derive(Debug, Clone)]
pub struct ConversionOptions {
    /// HDR seed set for the new virtual group. Must not collide with
    /// any existing group's seed set (checked by `Slurp::new`).
    pub seeds: HdrSeeds,
    /// Metalog term count for every fitted marginal (`MIN_TERMS..=
    /// MAX_TERMS`, checked by the fit).
    pub terms: usize,
    /// Bounds for every fitted marginal. Counts are non-negative, so
    /// `Lower(0.0)` is the natural choice — and a stored trial at or
    /// below the bound is a fit error, never silently clipped.
    pub bounds: MetalogBounds,
    /// Name of the new virtual group (must be non-empty and not
    /// already used by a group in the source bundle).
    pub group_name: String,
}

/// Errors from [`convert_to_virtual`]. Conversion-specific failures
/// are typed here; the underlying operations surface as their own
/// typed errors, never silent degradation.
#[derive(Debug)]
pub enum ConversionError {
    /// The source bundle has no stored SIPs: there is nothing to
    /// convert.
    NoStoredSips,
    /// The stored SIPs do not share one trial count (`expected` is
    /// the first SIP's count, `got` the offending SIP's).
    UnequalStoredLengths {
        expected: usize,
        got: usize,
    },
    Fit(FitError),
    Copula(CopulaError),
    Rank(RankError),
    Sip(SipError),
    Slurp(SlurpError),
}

impl fmt::Display for ConversionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoStoredSips => write!(
                f,
                "conversion needs stored SIPs: the source bundle has none"
            ),
            Self::UnequalStoredLengths { expected, got } => write!(
                f,
                "stored SIPs must share one trial count: expected {expected}, got {got}"
            ),
            Self::Fit(e) => write!(f, "{e}"),
            Self::Copula(e) => write!(f, "{e}"),
            Self::Rank(e) => write!(f, "{e}"),
            Self::Sip(e) => write!(f, "{e}"),
            Self::Slurp(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for ConversionError {}

impl From<FitError> for ConversionError {
    fn from(e: FitError) -> Self {
        Self::Fit(e)
    }
}

impl From<CopulaError> for ConversionError {
    fn from(e: CopulaError) -> Self {
        Self::Copula(e)
    }
}

impl From<RankError> for ConversionError {
    fn from(e: RankError) -> Self {
        Self::Rank(e)
    }
}

impl From<SipError> for ConversionError {
    fn from(e: SipError) -> Self {
        Self::Sip(e)
    }
}

impl From<SlurpError> for ConversionError {
    fn from(e: SlurpError) -> Self {
        Self::Slurp(e)
    }
}

/// One SIP's before/after comparison: nearest-rank P10/P50/P90 of the
/// stored trials against the fitted virtual draw over the same trial
/// window.
#[derive(Debug, Clone, PartialEq)]
pub struct SipComparison {
    pub name: String,
    pub stored_p10: f64,
    pub stored_p50: f64,
    pub stored_p90: f64,
    pub virtual_p10: f64,
    pub virtual_p50: f64,
    pub virtual_p90: f64,
}

/// The result of [`convert_to_virtual`]: the new virtual Slurp and
/// the comparison that judges the conversion.
#[derive(Debug)]
pub struct Conversion {
    pub slurp: Slurp,
    pub report: ConversionReport,
}

/// A conversion's before/after comparison: one row per SIP plus the
/// Spearman matrix before and after. The `lossiness` field carries
/// the lossiness statement ([`LOSSY_NOTE`]) as data, so the limit is
/// in the comparison output itself — a caller that prints or stores
/// the report cannot silently drop it.
#[derive(Debug, Clone, PartialEq)]
pub struct ConversionReport {
    pub lossiness: &'static str,
    pub per_sip: Vec<SipComparison>,
    pub spearman_before: Vec<Vec<f64>>,
    pub spearman_after: Vec<Vec<f64>>,
}

/// Bump a bundle version to the next one: a trailing integer is
/// incremented (`"1"` → `"2"`, `"v2"` → `"v3"`, `"1.2"` → `"1.3"`);
/// a version with no trailing integer gains `"-v2"` (`"draft"` →
/// `"draft-v2"`). Versions are free-form strings — this is the
/// conversion's rule, not a Slurp invariant.
pub fn bump_version(version: &str) -> String {
    let digits = version
        .bytes()
        .rev()
        .take_while(|b| b.is_ascii_digit())
        .count();
    let split = version.len() - digits;
    if split < version.len()
        && let Ok(n) = version[split..].parse::<u64>()
    {
        return format!("{}{}", &version[..split], n.saturating_add(1));
    }
    format!("{version}-v2")
}

/// Calibrate one Spearman value to a Gaussian correlation: the
/// inverse of `Spearman = (6/π)·asin(ρ/2)`. Clamped to `[-1, 1]` as
/// floating-point hygiene (the Pearson ratio can overshoot by an
/// ulp); the clamp is not a modelling choice.
fn calibrate_rho(spearman: f64) -> f64 {
    (2.0 * (std::f64::consts::PI * spearman / 6.0).sin()).clamp(-1.0, 1.0)
}

/// The full Spearman matrix calibrated to a Gaussian correlation
/// matrix: unit diagonal, symmetric, off-diagonals from
/// [`calibrate_rho`].
fn calibrate_matrix(spearman: &[Vec<f64>]) -> Vec<Vec<f64>> {
    let n = spearman.len();
    let mut out = vec![vec![0.0; n]; n];
    for i in 0..n {
        for j in 0..n {
            out[i][j] = if i == j {
                1.0
            } else {
                calibrate_rho(spearman[i][j])
            };
        }
    }
    out
}

/// Empirical quantile points for a fit: the sorted trials at plotting
/// positions `yᵢ = (i+1)/(n+1)`, so every trial is a fit point and
/// the probabilities are distinct and inside `(0, 1)`.
fn empirical_points(trials: &[f64]) -> Vec<(f64, f64)> {
    let mut sorted = trials.to_vec();
    sorted.sort_by(|a, b| a.partial_cmp(b).expect("trials are finite"));
    let n = sorted.len() as f64;
    sorted
        .into_iter()
        .enumerate()
        .map(|(i, x)| ((i as f64 + 1.0) / (n + 1.0), x))
        .collect()
}

/// Convert a stored-array Slurp to a virtual Slurp as a new version
/// (#23): same name, bumped version, the original's groups carried
/// over unchanged, the stored SIPs replaced by one new virtual group
/// fitted from their trials, plus a before/after comparison. The
/// source bundle is never mutated. See the module docs for the
/// pipeline, the calibration, and the lossiness the comparison
/// carries.
pub fn convert_to_virtual(
    source: &Slurp,
    options: ConversionOptions,
) -> Result<Conversion, ConversionError> {
    if source.stored.is_empty() {
        return Err(ConversionError::NoStoredSips);
    }
    let trials = source.stored[0].trials.len();
    for s in &source.stored[1..] {
        if s.trials.len() != trials {
            return Err(ConversionError::UnequalStoredLengths {
                expected: trials,
                got: s.trials.len(),
            });
        }
    }

    // The stored SIPs as carriers, for the rank correlation and the
    // stored percentiles.
    let stored_sips: Vec<Sip> = source
        .stored
        .iter()
        .map(|s| Sip::new(s.trials.clone(), s.coherence))
        .collect::<Result<Vec<_>, _>>()?;
    let stored_refs: Vec<&Sip> = stored_sips.iter().collect();
    let spearman_before = spearman_matrix(&stored_refs)?;

    // Fit each marginal from its empirical quantiles.
    let mut marginals: Vec<NamedMetalog> = Vec::with_capacity(source.stored.len());
    for stored in &source.stored {
        let points = empirical_points(&stored.trials);
        let metalog = fit_from_quantiles(&points, options.terms, options.bounds)?;
        marginals.push(NamedMetalog {
            name: stored.name.clone(),
            metalog,
        });
    }

    // The copula: none for a single SIP, calibrated from the stored
    // Spearman matrix otherwise.
    let correlation = if source.stored.len() == 1 {
        None
    } else {
        Some(calibrate_matrix(&spearman_before))
    };
    let group = SlurpGroup::new(
        options.group_name.clone(),
        options.seeds,
        correlation,
        marginals,
    )?;

    // The new version: same name, bumped version, original groups
    // carried over, trial count = the stored arrays' length.
    let mut groups = source.groups.clone();
    groups.push(group);
    let provenance = crate::slurp::Provenance {
        source: source.provenance.source.clone(),
        retrieved: source.provenance.retrieved.clone(),
        method: format!(
            "converted stored arrays to virtual (Metalog + Gaussian copula) via #23; original method: {}",
            source.provenance.method
        ),
    };
    let converted = Slurp::new(
        source.name.clone(),
        bump_version(&source.version),
        provenance,
        trials,
        source.first_counter,
        groups,
        Vec::new(),
    )?;

    // The comparison: draw the new group over the same trial window.
    let drawn = converted.draw_group(&options.group_name, trials)?;
    let mut per_sip = Vec::with_capacity(source.stored.len());
    for (stored_sip, stored) in stored_sips.iter().zip(source.stored.iter()) {
        let virtual_sip = drawn
            .iter()
            .find(|d| d.name == stored.name)
            .expect("drawn group has one SIP per stored SIP");
        per_sip.push(SipComparison {
            name: stored.name.clone(),
            stored_p10: stored_sip.percentile(0.10)?,
            stored_p50: stored_sip.percentile(0.50)?,
            stored_p90: stored_sip.percentile(0.90)?,
            virtual_p10: virtual_sip.sip.percentile(0.10)?,
            virtual_p50: virtual_sip.sip.percentile(0.50)?,
            virtual_p90: virtual_sip.sip.percentile(0.90)?,
        });
    }
    let virtual_refs: Vec<&Sip> = drawn.iter().map(|d| &d.sip).collect();
    let spearman_after = spearman_matrix(&virtual_refs)?;

    Ok(Conversion {
        slurp: converted,
        report: ConversionReport {
            lossiness: LOSSY_NOTE,
            per_sip,
            spearman_before,
            spearman_after,
        },
    })
}

// ---------------------------------------------------------------------------
// The report's Display prints the lossiness statement first, so it
// cannot be missed by a caller that prints the report.
// ---------------------------------------------------------------------------

impl fmt::Display for ConversionReport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "{}", self.lossiness)?;
        writeln!(f)?;
        writeln!(f, "per-SIP P10 / P50 / P90 (stored vs virtual):")?;
        for c in &self.per_sip {
            writeln!(
                f,
                "  {}: stored {:.6} / {:.6} / {:.6}; virtual {:.6} / {:.6} / {:.6}",
                c.name,
                c.stored_p10,
                c.stored_p50,
                c.stored_p90,
                c.virtual_p10,
                c.virtual_p50,
                c.virtual_p90,
            )?;
        }
        writeln!(f)?;
        writeln!(f, "Spearman before:")?;
        write_matrix(f, &self.spearman_before)?;
        writeln!(f, "Spearman after:")?;
        write_matrix(f, &self.spearman_after)?;
        Ok(())
    }
}

fn write_matrix(f: &mut fmt::Formatter<'_>, matrix: &[Vec<f64>]) -> fmt::Result {
    for row in matrix {
        write!(f, "  [")?;
        for (i, v) in row.iter().enumerate() {
            if i > 0 {
                write!(f, ", ")?;
            }
            write!(f, "{v:.4}")?;
        }
        writeln!(f, "]")?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_bump_increments_trailing_integers() {
        assert_eq!(bump_version("1"), "2");
        assert_eq!(bump_version("v2"), "v3");
        assert_eq!(bump_version("1.2"), "1.3");
        assert_eq!(bump_version("v1.2.9"), "v1.2.10");
        assert_eq!(bump_version("draft"), "draft-v2");
        assert_eq!(bump_version(""), "-v2");
    }

    #[test]
    fn calibration_inverts_the_gaussian_identity() {
        // ρ = 0.5 implies Spearman (6/π)·asin(0.25) ≈ 0.4826; the
        // calibration must recover 0.5 from it.
        let implied = 6.0 / std::f64::consts::PI * (0.5f64 / 2.0).asin();
        let rho = calibrate_rho(implied);
        assert!((rho - 0.5).abs() < 1e-12, "calibrated {rho}, want 0.5");
        assert!((calibrate_rho(0.0)).abs() < 1e-12);
        assert!((calibrate_rho(1.0) - 1.0).abs() < 1e-12);
        assert!((calibrate_rho(-1.0) + 1.0).abs() < 1e-12);
    }

    #[test]
    fn empirical_points_use_plotting_positions() {
        let points = empirical_points(&[3.0, 1.0, 2.0]);
        assert_eq!(
            points,
            vec![(0.25, 1.0), (0.5, 2.0), (0.75, 3.0)],
            "sorted trials at (i+1)/(n+1)"
        );
    }
}
