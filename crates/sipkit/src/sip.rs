//! Validated SIP carrier: an array of trials plus a coherence identity (#12).
//!
//! A raw `Vec<f64>` cannot carry the guarantee SIPmath 3.1 §2.1 requires
//! for arithmetic — coherent SIPs of the same dimension. Validation belongs
//! in the type, so malformed or incoherent trials cannot silently enter
//! arithmetic (the Flaw of Averages returning in a new form).
//!
//! ## The coherence identity
//!
//! The carrier holds a [`CoherenceId`] alongside the trials. Equal trial
//! count is necessary but not sufficient: two independent 10k-trial SIPs
//! pass a length check and are still incoherent. Arithmetic (#13) requires
//! equal length *and* equal `CoherenceId`. Different ids are not
//! an error by themselves — independent SIPs are legitimate; only
//! arithmetic that assumes coherence refuses.
//!
//! The id is derived differently for the two ways a SIP comes into being:
//!
//! * **Virtual SIPs** (drawn from a Metalog, directly or through a
//!   Gaussian copula): the id is a SHA-256 digest of canonical generator
//!   bytes — the HDR seed set (entity, var_id, seed3, seed4), the first
//!   counter, and the copula identity (the correlation matrix, or "none"
//!   for a direct draw). Two SIPs drawn from the same seeds and copula
//!   over the same trial window share an id; a different seed set gives a
//!   different id. The first counter is part of the id because the id
//!   identifies a *trial set*, not just a process: two draws from the same
//!   seeds and copula over different windows have misaligned rows, so
//!   they must not share an id. The marginals are *not* part of the id —
//!   the alignment lives in the uniforms, so two SIPs through different
//!   marginals from the same uniforms are still row-aligned.
//!   Canonicalization follows #15's rule: exact float representation
//!   (`to_bits`), length-prefixed, domain-tagged; the digest uses the
//!   `sha2` crate, an established hash implementation, not a hand-rolled
//!   one. Because the id is deterministic in the generator inputs, it
//!   survives save/load (#14) whenever the bundle persists those inputs.
//! * **Stored arrays** (a SLURP constructor taking the arrays together):
//!   the id is minted fresh by the constructor — one id for the whole set
//!   ([`Sip::coherent_set`], which rejects an unequal-length member per
//!   jug#97) — from 128 bits of system randomness (`getrandom`, with the
//!   `wasm_js` feature for the browser backend), hashed with SHA-256 over
//!   the domain tag and the random bytes. No process id, no counter: the
//!   id is unique across processes, containers, and runs, so a set loaded
//!   from a file (#14) cannot collide with a newly minted one by pid or
//!   counter reuse — a collision would give false coherence, which is the
//!   failure this id exists to prevent. It is still a *claim by the
//!   constructor*, not something sipkit can verify from the data: a
//!   re-sorted column keeps its id, and the id cannot prove row alignment
//!   or "same run". The content hash (#15) and rank correlation (#16) are
//!   the diagnostics for that, not the id. Whether a stored id survives
//!   save/load is #14's question (its acceptance criteria now require
//!   save, load, and the id is equal).
//!
//! The jug stories driving this are gavmor/jug#97 (refuse a stored-array
//! SLURP with unequal trial counts), #98 (refuse single-SIP edits inside
//! a saved version — needs the identity to tell "same set"), and #102
//! (warn when a model mixes SIPs from different SLURPs or versions).
//!
//! ## Arithmetic (#13)
//!
//! Element-wise add, subtract, multiply, and divide across aligned SIPs
//! ([`Sip::add`], [`Sip::sub`], [`Sip::mul`], [`Sip::div`]) — SIPmath
//! 3.1 §2.1 item 2, coherent SIPs used "like numbers". Every operation
//! checks, in order: equal trial count, then equal coherence id. Equal id
//! implies matching trial windows, since the id folds in the first
//! counter (#12): two draws from the same seeds but different windows
//! have different ids and are refused as incoherent. There is no
//! automatic alignment, ever — a mismatch is a typed error
//! ([`SipError::UnequalLengths`] or [`SipError::Incoherent`]), not a
//! re-sort or a re-draw.
//!
//! The result is a `Sip` with the same trial count carrying the same
//! coherence id: the operation stays inside one trial set, so the result
//! *is* that trial set. Division by zero in any trial is a defined
//! error ([`SipError::DivisionByZero`]), not silent inf/NaN — and an
//! operation whose result overflows to infinity is refused the same way
//! the carrier refuses any non-finite trial ([`SipError::NonFinite`]).
//!
//! The jug story driving this is gavmor/jug#102 (arithmetic across SIPs
//! from different coherent sets must be detectable, not silently
//! allowed).
//!
//! Out of scope here: JSON / save-load (#14), copulas beyond the
//! identity read ([`GaussianCopula::correlation`]).

use std::fmt;

use sha2::{Digest, Sha256};

use crate::content_hash::{ContentHash, hash_trials};
use crate::copula::{CopulaError, GaussianCopula};
use crate::hdr::{HdrError, HdrSeeds, hdr_fill};
use crate::metalog::Metalog;

/// Domain tag for every coherence-identity digest input.
const DOMAIN: &[u8] = b"sipkit-coherence/v1\0";

/// Canonical bytes for a stored-array identity: domain tag, kind, and
/// 16 bytes of system randomness. The id is minted, not derived from the
/// trials — a re-sorted column keeps its id. The random bytes are fixed
/// length, so no length-prefix is needed for unambiguous concatenation.
fn canonical_stored_bytes(random: &[u8; 16]) -> Vec<u8> {
    let mut b = Vec::new();
    b.extend_from_slice(DOMAIN);
    b.extend_from_slice(b"stored\0");
    b.extend_from_slice(random);
    b
}

/// Canonical bytes for a virtual SIP's identity: domain tag, kind, HDR
/// seed set, first counter, copula identity. Floats enter as exact
/// `to_bits` (no decimal rounding drift); variable-length parts are
/// length-prefixed so distinct inputs cannot collide by concatenation.
fn canonical_virtual_bytes(
    seeds: &HdrSeeds,
    first_counter: u32,
    correlation: Option<&[Vec<f64>]>,
) -> Vec<u8> {
    let mut b = Vec::new();
    b.extend_from_slice(DOMAIN);
    b.extend_from_slice(b"virtual\0");
    b.extend_from_slice(&seeds.entity.to_le_bytes());
    b.extend_from_slice(&seeds.var_id.to_le_bytes());
    b.extend_from_slice(&seeds.seed3.to_le_bytes());
    b.extend_from_slice(&seeds.seed4.to_le_bytes());
    b.extend_from_slice(&first_counter.to_le_bytes());
    match correlation {
        None => b.extend_from_slice(b"none\0"),
        Some(matrix) => {
            b.extend_from_slice(b"gauss\0");
            b.extend_from_slice(&(matrix.len() as u64).to_le_bytes());
            for row in matrix {
                b.extend_from_slice(&(row.len() as u64).to_le_bytes());
                for &v in row {
                    b.extend_from_slice(&v.to_bits().to_le_bytes());
                }
            }
        }
    }
    b
}

/// Hex-encode bytes, two lowercase characters per byte.
pub(crate) fn hex_encode(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Opaque identifier for the coherent set a SIP belongs to: two SIPs with
/// the same id were generated together (virtual) or constructed together
/// (stored); two SIPs with different ids may still be legitimately
/// independent. See the module docs for what the id does and does not
/// prove.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct CoherenceId([u8; 32]);

impl CoherenceId {
    /// Deterministic id for a virtual SIP: SHA-256 of the canonical
    /// generator bytes (seed set, first counter, copula identity).
    /// `copula` is `None` for a direct Metalog draw.
    pub fn for_virtual(
        seeds: &HdrSeeds,
        first_counter: u32,
        copula: Option<&GaussianCopula>,
    ) -> Self {
        let bytes = canonical_virtual_bytes(seeds, first_counter, copula.map(|c| c.correlation()));
        Self(Sha256::digest(bytes).into())
    }

    /// Fresh id for a stored array, minted by the constructor from 128
    /// bits of system randomness (`getrandom`; Web Crypto on wasm via
    /// the `wasm_js` feature). A claim, not a derivation: it carries no
    /// information about the trials themselves. Fails only if the system
    /// RNG is unavailable.
    pub fn fresh_stored() -> Result<Self, SipError> {
        let mut random = [0u8; 16];
        getrandom::fill(&mut random)?;
        Ok(Self(Sha256::digest(canonical_stored_bytes(&random)).into()))
    }

    /// Raw digest bytes.
    pub fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }

    /// Rebuild from raw digest bytes (e.g. a hex id persisted in a
    /// bundle). No validation is possible: the bytes are an opaque
    /// digest, and the id is whatever the constructor claimed.
    pub fn from_bytes(bytes: [u8; 32]) -> Self {
        Self(bytes)
    }

    /// Lowercase hex of the digest.
    pub fn to_hex(&self) -> String {
        hex_encode(&self.0)
    }
}

impl fmt::Debug for CoherenceId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "CoherenceId({})", self.to_hex())
    }
}

impl fmt::Display for CoherenceId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_hex())
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum SipError {
    /// Trial `index` is not finite (`value` is NaN or infinite).
    NonFinite {
        index: usize,
        value: f64,
    },
    /// No trials at all.
    Empty,
    /// A member of a coherent set has a different length from the first
    /// (`expected`).
    UnequalLengths {
        expected: usize,
        got: usize,
    },
    /// `dim` is not a dimension of the copula (`dims` dimensions).
    DimensionOutOfRange {
        dim: usize,
        dims: usize,
    },
    /// `p` is not a percentile in (0, 1).
    InvalidPercentile {
        p: f64,
    },
    /// The two SIPs belong to different coherent sets (`left` vs
    /// `right` ids). Arithmetic assumes coherence; it never aligns.
    Incoherent {
        left: CoherenceId,
        right: CoherenceId,
    },
    /// Trial `index` of the divisor is zero.
    DivisionByZero {
        index: usize,
    },
    /// The system RNG was unavailable when minting a stored-array id.
    Random(getrandom::Error),
    Hdr(HdrError),
    Copula(CopulaError),
}

impl fmt::Display for SipError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NonFinite { index, value } => {
                write!(f, "trial {index} must be finite, got {value}")
            }
            Self::Empty => write!(f, "a SIP must have at least one trial"),
            Self::UnequalLengths { expected, got } => write!(
                f,
                "coherent set members must have equal length: expected {expected}, got {got}"
            ),
            Self::DimensionOutOfRange { dim, dims } => {
                write!(f, "copula has {dims} dimensions, no dimension {dim}")
            }
            Self::InvalidPercentile { p } => {
                write!(f, "percentile must be in (0, 1), got {p}")
            }
            Self::Incoherent { left, right } => write!(
                f,
                "SIPs belong to different coherent sets: {left} vs {right}; no automatic alignment"
            ),
            Self::DivisionByZero { index } => {
                write!(f, "division by zero in trial {index}")
            }
            Self::Random(e) => write!(f, "system randomness unavailable: {e}"),
            Self::Hdr(e) => write!(f, "{e}"),
            Self::Copula(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for SipError {}

impl From<getrandom::Error> for SipError {
    fn from(e: getrandom::Error) -> Self {
        Self::Random(e)
    }
}

impl From<HdrError> for SipError {
    fn from(e: HdrError) -> Self {
        Self::Hdr(e)
    }
}

impl From<CopulaError> for SipError {
    fn from(e: CopulaError) -> Self {
        Self::Copula(e)
    }
}

/// A validated SIP: a non-empty array of finite trials plus the
/// [`CoherenceId`] of the coherent set it belongs to. Constructible only
/// through the validated constructors below — there is no way to build a
/// `Sip` holding NaN, infinity, or zero trials. The sorted copy is kept
/// alongside so [`Sip::percentile`] does not clone and sort on every call.
#[derive(Debug, Clone, PartialEq)]
pub struct Sip {
    trials: Vec<f64>,
    sorted_trials: Vec<f64>,
    coherence: CoherenceId,
}

impl Sip {
    /// Validate trial data without constructing: non-empty, all finite.
    pub(crate) fn validate_trials(trials: &[f64]) -> Result<(), SipError> {
        if trials.is_empty() {
            return Err(SipError::Empty);
        }
        if let Some((index, &value)) = trials.iter().enumerate().find(|(_, v)| !v.is_finite()) {
            return Err(SipError::NonFinite { index, value });
        }
        Ok(())
    }

    /// Attach `coherence` to raw trials (the stored-array path), rejecting
    /// NaN, infinity, or an empty array with a typed error.
    pub fn new(trials: Vec<f64>, coherence: CoherenceId) -> Result<Self, SipError> {
        Self::validate_trials(&trials)?;
        let mut sorted_trials = trials.clone();
        crate::sort_finite(&mut sorted_trials);
        Ok(Self {
            trials,
            sorted_trials,
            coherence,
        })
    }

    /// Draw `count` trials of `metalog` with HDR `seeds`, counters
    /// `first_counter .. first_counter + count - 1`, through the Metalog
    /// quantile (independent / no copula). The coherence id is derived
    /// from the generator inputs.
    pub fn draw(
        metalog: &Metalog,
        seeds: &HdrSeeds,
        first_counter: u32,
        count: usize,
    ) -> Result<Self, SipError> {
        let mut uniforms = vec![0.0; count];
        hdr_fill(seeds, first_counter, &mut uniforms)?;
        let trials: Vec<f64> = uniforms.iter().map(|&u| metalog.quantile(u)).collect();
        let coherence = CoherenceId::for_virtual(seeds, first_counter, None);
        Self::new(trials, coherence)
    }

    /// Draw dimension `dim` of `copula` over `count` trials with HDR
    /// `seeds`, counters `first_counter .. first_counter + count - 1`.
    /// The coherence id is derived from the seeds and the copula
    /// identity, so every marginal drawn from the same copula, seeds,
    /// and window shares it.
    pub fn draw_copula(
        copula: &GaussianCopula,
        dim: usize,
        seeds: &HdrSeeds,
        first_counter: u32,
        count: usize,
    ) -> Result<Self, SipError> {
        if dim >= copula.marginals().len() {
            return Err(SipError::DimensionOutOfRange {
                dim,
                dims: copula.marginals().len(),
            });
        }
        let joint = copula.sample_many(first_counter, count, seeds)?;
        let trials: Vec<f64> = joint.iter().map(|row| row[dim]).collect();
        let coherence = CoherenceId::for_virtual(seeds, first_counter, Some(copula));
        Self::new(trials, coherence)
    }

    /// Every marginal of `copula` at once: element `dim` is what
    /// [`Sip::draw_copula`] returns for `dim`, bit for bit, but the joint
    /// sample is drawn once instead of once per dimension.
    pub fn draw_copula_all(
        copula: &GaussianCopula,
        seeds: &HdrSeeds,
        first_counter: u32,
        count: usize,
    ) -> Result<Vec<Self>, SipError> {
        let joint = copula.sample_many(first_counter, count, seeds)?;
        let coherence = CoherenceId::for_virtual(seeds, first_counter, Some(copula));
        let dims = copula.marginals().len();
        let mut out = Vec::with_capacity(dims);
        for dim in 0..dims {
            let trials: Vec<f64> = joint.iter().map(|row| row[dim]).collect();
            out.push(Self::new(trials, coherence)?);
        }
        Ok(out)
    }

    /// Build a stored-array coherent set: one freshly minted id for all
    /// members (jug#97). Rejects an empty set, an empty or non-finite
    /// member, and any member whose length differs from the first.
    pub fn coherent_set(members: Vec<Vec<f64>>) -> Result<Vec<Sip>, SipError> {
        if members.is_empty() {
            return Err(SipError::Empty);
        }
        let expected = members[0].len();
        let coherence = CoherenceId::fresh_stored()?;
        let mut out = Vec::with_capacity(members.len());
        for trials in members {
            if trials.len() != expected {
                return Err(SipError::UnequalLengths {
                    expected,
                    got: trials.len(),
                });
            }
            out.push(Sip::new(trials, coherence)?);
        }
        Ok(out)
    }

    /// The trials, in trial order. The order is the coherence: do not
    /// permute one SIP of a set without permuting the others the same way.
    pub fn trials(&self) -> &[f64] {
        &self.trials
    }

    /// Trial count N.
    pub fn trial_count(&self) -> usize {
        self.trials.len()
    }

    /// The coherent set this SIP belongs to.
    pub fn coherence(&self) -> CoherenceId {
        self.coherence
    }

    /// The content hash of this SIP's trials (#15): a SHA-256 digest
    /// of the canonical trial bytes — trial count and each trial
    /// exactly, in trial order. The hash covers the trials only, not
    /// the coherence id (see the `content_hash` module docs). It shows
    /// a copy is unmodified; it does NOT show row alignment, "same
    /// run", or coherence.
    pub fn content_hash(&self) -> ContentHash {
        hash_trials(&self.trials)
    }

    /// Empirical percentile by nearest-rank on the sorted trials (cached
    /// at construction); a typed error unless `0 < p < 1`. The rank math
    /// is unchanged from the pre-cache version.
    pub fn percentile(&self, p: f64) -> Result<f64, SipError> {
        if !(p > 0.0 && p < 1.0) {
            return Err(SipError::InvalidPercentile { p });
        }
        let rank = (p * self.sorted_trials.len() as f64).ceil() as usize;
        Ok(self.sorted_trials[rank.saturating_sub(1).min(self.sorted_trials.len() - 1)])
    }

    /// The two checks every arithmetic operation performs, in order:
    /// equal trial count, then equal coherence id. Length first, so a
    /// length mismatch is reported even when the ids also differ.
    fn check_coherent(&self, other: &Self) -> Result<(), SipError> {
        if self.trials.len() != other.trials.len() {
            return Err(SipError::UnequalLengths {
                expected: self.trials.len(),
                got: other.trials.len(),
            });
        }
        if self.coherence != other.coherence {
            return Err(SipError::Incoherent {
                left: self.coherence,
                right: other.coherence,
            });
        }
        Ok(())
    }

    /// Element-wise binary operation after the coherence checks. The
    /// result carries `self`'s coherence id: the operation stays inside
    /// one trial set, so the result *is* that trial set. A result that
    /// overflows to infinity is refused with `NonFinite` — the carrier
    /// cannot hold a non-finite trial.
    fn binary_op<F>(&self, other: &Self, op: F) -> Result<Self, SipError>
    where
        F: Fn(f64, f64) -> f64,
    {
        self.check_coherent(other)?;
        let trials: Vec<f64> = self
            .trials
            .iter()
            .zip(other.trials.iter())
            .map(|(&a, &b)| op(a, b))
            .collect();
        Self::new(trials, self.coherence)
    }

    /// Element-wise addition across aligned trials. Requires equal trial
    /// count and equal coherence id; see the module docs.
    pub fn add(&self, other: &Self) -> Result<Self, SipError> {
        self.binary_op(other, |a, b| a + b)
    }

    /// Element-wise subtraction across aligned trials.
    pub fn sub(&self, other: &Self) -> Result<Self, SipError> {
        self.binary_op(other, |a, b| a - b)
    }

    /// Element-wise multiplication across aligned trials.
    pub fn mul(&self, other: &Self) -> Result<Self, SipError> {
        self.binary_op(other, |a, b| a * b)
    }

    /// Element-wise division across aligned trials. A zero divisor in
    /// any trial is a typed error ([`SipError::DivisionByZero`]), not
    /// silent inf/NaN.
    pub fn div(&self, other: &Self) -> Result<Self, SipError> {
        self.check_coherent(other)?;
        let mut trials = Vec::with_capacity(self.trials.len());
        for (index, (&a, &b)) in self.trials.iter().zip(other.trials.iter()).enumerate() {
            if b == 0.0 {
                return Err(SipError::DivisionByZero { index });
            }
            trials.push(a / b);
        }
        Self::new(trials, self.coherence)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::metalog::MetalogBounds;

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

    /// A fresh stored id for tests (unwraps the fallible mint).
    fn fresh_id() -> CoherenceId {
        CoherenceId::fresh_stored().unwrap()
    }

    /// P10/P90 of a seeded 10k-trial draw match the Metalog quantiles
    /// within 0.15 (~4.5 SE; see the tolerance math on
    /// metalog_draw_p10_p90_match_quantiles). `what` names the draw in
    /// failure messages.
    fn assert_p10_p90_within(sip: &Sip, m: &Metalog, what: &str) {
        for p in [0.10, 0.90] {
            let got = sip.percentile(p).unwrap();
            let want = m.quantile(p);
            assert!(
                (got - want).abs() < 0.15,
                "{what} P{}: empirical {got}, Metalog quantile {want}",
                (p * 100.0) as u32
            );
        }
    }

    #[test]
    fn new_accepts_finite_trials() {
        let id = fresh_id();
        let sip = Sip::new(vec![1.0, -2.5, 3.0], id).unwrap();
        assert_eq!(sip.trial_count(), 3);
        assert_eq!(sip.trials(), &[1.0, -2.5, 3.0]);
        assert_eq!(sip.coherence(), id);
    }

    #[test]
    fn new_rejects_nan() {
        // NaN != NaN, so match the variant instead of asserting equality.
        let err = Sip::new(vec![1.0, f64::NAN], fresh_id()).unwrap_err();
        assert!(
            matches!(err, SipError::NonFinite { index: 1, value } if value.is_nan()),
            "got {err:?}"
        );
    }

    #[test]
    fn new_rejects_infinite() {
        for value in [f64::INFINITY, f64::NEG_INFINITY] {
            let err = Sip::new(vec![value], fresh_id()).unwrap_err();
            assert_eq!(err, SipError::NonFinite { index: 0, value });
        }
    }

    #[test]
    fn new_rejects_empty() {
        let err = Sip::new(vec![], fresh_id()).unwrap_err();
        assert_eq!(err, SipError::Empty);
    }

    /// Acceptance criterion (#12): a SIP built from a seeded 10k-trial
    /// Metalog draw has P10/P90 matching the Metalog quantiles.
    ///
    /// Tolerance 0.15: the standard error of an empirical 10th/90th
    /// percentile of the standard logistic at n = 10,000 is
    /// sqrt(p(1-p)/n)/f(x_p) = 0.003/0.09 ≈ 0.033, so 0.15 is ~4.5 SE.
    /// The draw is seeded, so the test is deterministic; the observed
    /// deviations at seed 1956 are 0.065 (P10) and 0.091 (P90), inside.
    #[test]
    fn metalog_draw_p10_p90_match_quantiles() {
        let m = logistic();
        let sip = Sip::draw(&m, &seeds(1956), 1, 10_000).unwrap();
        assert_eq!(sip.trial_count(), 10_000);
        assert_p10_p90_within(&sip, &m, "draw");
    }

    #[test]
    fn copula_draw_p10_p90_match_marginals() {
        let m = logistic();
        let copula = GaussianCopula::new(
            vec![vec![1.0, 0.5], vec![0.5, 1.0]],
            vec![m.clone(), m.clone()],
        )
        .unwrap();
        for dim in 0..2 {
            let sip = Sip::draw_copula(&copula, dim, &seeds(1956), 1, 10_000).unwrap();
            assert_p10_p90_within(&sip, &m, &format!("dim {dim}"));
        }
    }

    #[test]
    fn same_seed_set_and_copula_share_id() {
        let copula = GaussianCopula::new(
            vec![vec![1.0, 0.5], vec![0.5, 1.0]],
            vec![logistic(), logistic()],
        )
        .unwrap();
        let a = Sip::draw_copula(&copula, 0, &seeds(1956), 1, 100).unwrap();
        let b = Sip::draw_copula(&copula, 1, &seeds(1956), 1, 100).unwrap();
        assert_eq!(a.coherence(), b.coherence());
        // Same seeds, no copula: the two direct draws also share an id.
        let c = Sip::draw(&logistic(), &seeds(1956), 1, 100).unwrap();
        let d = Sip::draw(&logistic(), &seeds(1956), 1, 100).unwrap();
        assert_eq!(c.coherence(), d.coherence());
    }

    #[test]
    fn different_seed_sets_have_different_ids() {
        let a = Sip::draw(&logistic(), &seeds(1956), 1, 100).unwrap();
        let b = Sip::draw(&logistic(), &seeds(1957), 1, 100).unwrap();
        assert_ne!(a.coherence(), b.coherence());
    }

    #[test]
    fn different_copula_or_window_gives_different_id() {
        let rho05 = GaussianCopula::new(
            vec![vec![1.0, 0.5], vec![0.5, 1.0]],
            vec![logistic(), logistic()],
        )
        .unwrap();
        let rho00 = GaussianCopula::new(
            vec![vec![1.0, 0.0], vec![0.0, 1.0]],
            vec![logistic(), logistic()],
        )
        .unwrap();
        let a = Sip::draw_copula(&rho05, 0, &seeds(1956), 1, 100).unwrap();
        let b = Sip::draw_copula(&rho00, 0, &seeds(1956), 1, 100).unwrap();
        assert_ne!(a.coherence(), b.coherence());
        // Same seeds and copula, different trial window: rows do not
        // align, so the id must differ.
        let c = Sip::draw_copula(&rho05, 0, &seeds(1956), 10_001, 100).unwrap();
        assert_ne!(a.coherence(), c.coherence());
        // Direct draw vs copula draw from the same seeds: different
        // uniforms, different id.
        let d = Sip::draw(&logistic(), &seeds(1956), 1, 100).unwrap();
        assert_ne!(a.coherence(), d.coherence());
    }

    /// Equal length alone does not imply coherence: two independent
    /// same-length draws have different ids.
    #[test]
    fn equal_length_alone_is_not_coherence() {
        let a = Sip::draw(&logistic(), &seeds(1956), 1, 10_000).unwrap();
        let b = Sip::draw(&logistic(), &seeds(1957), 1, 10_000).unwrap();
        assert_eq!(a.trial_count(), b.trial_count());
        assert_ne!(a.coherence(), b.coherence());
    }

    #[test]
    fn coherent_set_assigns_one_id() {
        let set = Sip::coherent_set(vec![vec![1.0, 2.0], vec![3.0, 4.0], vec![5.0, 6.0]]).unwrap();
        assert_eq!(set.len(), 3);
        assert!(set.iter().all(|s| s.coherence() == set[0].coherence()));
        // A second set mints a different id.
        let other = Sip::coherent_set(vec![vec![1.0, 2.0]]).unwrap();
        assert_ne!(other[0].coherence(), set[0].coherence());
    }

    /// jug#97: refuse a stored-array SLURP with unequal trial counts.
    #[test]
    fn coherent_set_rejects_unequal_lengths() {
        let err = Sip::coherent_set(vec![vec![1.0, 2.0], vec![3.0]]).unwrap_err();
        assert_eq!(
            err,
            SipError::UnequalLengths {
                expected: 2,
                got: 1
            }
        );
    }

    #[test]
    fn coherent_set_rejects_empty_and_nonfinite() {
        assert_eq!(Sip::coherent_set(vec![]).unwrap_err(), SipError::Empty);
        assert_eq!(
            Sip::coherent_set(vec![vec![]]).unwrap_err(),
            SipError::Empty
        );
        // NaN != NaN, so match the variant instead of asserting equality.
        let err = Sip::coherent_set(vec![vec![1.0, f64::NAN]]).unwrap_err();
        assert!(
            matches!(err, SipError::NonFinite { index: 1, value } if value.is_nan()),
            "got {err:?}"
        );
    }

    /// A re-sorted column keeps its id: the id is the constructor's claim,
    /// not a content check. #15 (hash) and #16 (rank correlation) are the
    /// diagnostics for reordering, not the id.
    #[test]
    fn resorted_column_keeps_id() {
        let id = fresh_id();
        let original = Sip::new(vec![3.0, 1.0, 2.0], id).unwrap();
        let resorted = Sip::new(vec![1.0, 2.0, 3.0], id).unwrap();
        assert_eq!(original.coherence(), resorted.coherence());
    }

    #[test]
    fn fresh_stored_ids_are_unique() {
        assert_ne!(fresh_id(), fresh_id());
    }

    #[test]
    fn draw_copula_all_matches_draw_copula_per_dimension() {
        let m = Metalog::new(vec![0.0, 1.0], MetalogBounds::Unbounded).unwrap();
        let copula = GaussianCopula::new(
            vec![
                vec![1.0, 0.4, -0.2],
                vec![0.4, 1.0, 0.1],
                vec![-0.2, 0.1, 1.0],
            ],
            vec![m.clone(), m.clone(), m],
        )
        .unwrap();
        let all = Sip::draw_copula_all(&copula, &seeds(1956), 1, 200).unwrap();
        assert_eq!(all.len(), 3);
        for (dim, sip) in all.iter().enumerate() {
            let one = Sip::draw_copula(&copula, dim, &seeds(1956), 1, 200).unwrap();
            assert_eq!(*sip, one, "dimension {dim}");
        }
    }

    #[test]
    fn draw_copula_rejects_bad_dimension() {
        let copula = GaussianCopula::new(vec![vec![1.0]], vec![logistic()]).unwrap();
        let err = Sip::draw_copula(&copula, 1, &seeds(1956), 1, 10).unwrap_err();
        assert_eq!(err, SipError::DimensionOutOfRange { dim: 1, dims: 1 });
    }

    #[test]
    fn percentile_nearest_rank() {
        let sip = Sip::new(vec![5.0, 1.0, 3.0, 2.0, 4.0], fresh_id()).unwrap();
        assert_eq!(sip.percentile(0.10).unwrap(), 1.0);
        assert_eq!(sip.percentile(0.50).unwrap(), 3.0);
        assert_eq!(sip.percentile(0.90).unwrap(), 5.0);
        // Out-of-range p is a typed error, not NaN.
        assert_eq!(
            sip.percentile(0.0).unwrap_err(),
            SipError::InvalidPercentile { p: 0.0 }
        );
        assert_eq!(
            sip.percentile(1.0).unwrap_err(),
            SipError::InvalidPercentile { p: 1.0 }
        );
        assert!(matches!(
            sip.percentile(f64::NAN).unwrap_err(),
            SipError::InvalidPercentile { p } if p.is_nan()
        ));
    }

    /// `to_hex` is the lowercase hex of the id's own 32 bytes, as
    /// `ContentHash::to_hex` is of its digest, so `Display`, `Debug` and the
    /// `Incoherent` message show the id that `as_bytes` and a persisted
    /// bundle carry. (It once printed the hex of the SHA-256 of those bytes.)
    #[test]
    fn coherence_id_hex_is_the_hex_of_its_bytes() {
        let mut bytes = [0u8; 32];
        for (i, b) in bytes.iter_mut().enumerate() {
            *b = i as u8;
        }
        let id = CoherenceId::from_bytes(bytes);
        let hex = "000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f";
        assert_eq!(id.to_hex(), hex);
        assert_eq!(format!("{id}"), hex);
        assert_eq!(format!("{id:?}"), format!("CoherenceId({hex})"));
        let other = CoherenceId::from_bytes([0xff; 32]);
        let message = SipError::Incoherent {
            left: id,
            right: other,
        }
        .to_string();
        assert!(message.contains(&format!("{hex} vs {}", "ff".repeat(32))));
    }

    #[test]
    fn coherence_id_hex_round_trips() {
        let id = CoherenceId::for_virtual(&seeds(1956), 1, None);
        assert_eq!(id.to_hex().len(), 64);
        assert_eq!(format!("{id}"), id.to_hex());
    }

    /// Acceptance criteria (#13): the four operations are element-wise,
    /// and the result keeps the trial count and the coherence id.
    #[test]
    fn arithmetic_is_element_wise_and_keeps_id() {
        let set = Sip::coherent_set(vec![vec![10.0, -4.0, 2.5], vec![2.0, 2.0, 0.5]]).unwrap();
        let (a, b) = (&set[0], &set[1]);
        for (result, want) in [
            (a.add(b).unwrap(), vec![12.0, -2.0, 3.0]),
            (a.sub(b).unwrap(), vec![8.0, -6.0, 2.0]),
            (a.mul(b).unwrap(), vec![20.0, -8.0, 1.25]),
            (a.div(b).unwrap(), vec![5.0, -2.0, 5.0]),
        ] {
            assert_eq!(result.trials(), &want);
            assert_eq!(result.trial_count(), 3);
            assert_eq!(result.coherence(), a.coherence());
        }
    }

    #[test]
    fn arithmetic_refuses_mismatched_lengths() {
        let id = CoherenceId::fresh_stored().unwrap();
        let a = Sip::new(vec![1.0, 2.0, 3.0], id).unwrap();
        let b = Sip::new(vec![1.0, 2.0], id).unwrap();
        assert_eq!(
            a.add(&b).unwrap_err(),
            SipError::UnequalLengths {
                expected: 3,
                got: 2
            }
        );
        // Length is checked first: a length mismatch is reported even
        // when the ids also differ.
        let c = Sip::draw(&logistic(), &seeds(1957), 1, 2).unwrap();
        assert_eq!(
            a.add(&c).unwrap_err(),
            SipError::UnequalLengths {
                expected: 3,
                got: 2
            }
        );
    }

    /// jug#102: arithmetic across SIPs from different coherent sets must
    /// be detectable, not silently allowed. All four operations refuse.
    #[test]
    fn arithmetic_refuses_incoherent_ids() {
        let a = Sip::draw(&logistic(), &seeds(1956), 1, 100).unwrap();
        let b = Sip::draw(&logistic(), &seeds(1957), 1, 100).unwrap();
        assert_ne!(a.coherence(), b.coherence());
        for op in [Sip::add, Sip::sub, Sip::mul, Sip::div] {
            assert_eq!(
                op(&a, &b).unwrap_err(),
                SipError::Incoherent {
                    left: a.coherence(),
                    right: b.coherence()
                }
            );
        }
    }

    /// Acceptance criterion (#13): arithmetic requires matching trial
    /// windows, not just matching seeds. Same seeds and copula, different
    /// first counter: the ids differ, so the operation is refused.
    #[test]
    fn arithmetic_refuses_different_windows() {
        let copula = GaussianCopula::new(
            vec![vec![1.0, 0.5], vec![0.5, 1.0]],
            vec![logistic(), logistic()],
        )
        .unwrap();
        let a = Sip::draw_copula(&copula, 0, &seeds(1956), 1, 100).unwrap();
        let b = Sip::draw_copula(&copula, 0, &seeds(1956), 10_001, 100).unwrap();
        assert_ne!(a.coherence(), b.coherence());
        assert_eq!(
            a.add(&b).unwrap_err(),
            SipError::Incoherent {
                left: a.coherence(),
                right: b.coherence()
            }
        );
    }

    #[test]
    fn div_refuses_zero_divisor() {
        let set = Sip::coherent_set(vec![vec![1.0, 2.0, 3.0], vec![1.0, 0.0, 2.0]]).unwrap();
        assert_eq!(
            set[0].div(&set[1]).unwrap_err(),
            SipError::DivisionByZero { index: 1 }
        );
        // -0.0 is zero too.
        let set = Sip::coherent_set(vec![vec![1.0, 2.0], vec![-0.0, 1.0]]).unwrap();
        assert_eq!(
            set[0].div(&set[1]).unwrap_err(),
            SipError::DivisionByZero { index: 0 }
        );
    }

    /// An operation that overflows to infinity is refused with the
    /// carrier's non-finite error — no SIP can hold an infinite trial.
    #[test]
    fn arithmetic_overflow_is_refused() {
        let set = Sip::coherent_set(vec![vec![1e308, 1.0], vec![1e308, 1.0]]).unwrap();
        let err = set[0].add(&set[1]).unwrap_err();
        assert!(
            matches!(err, SipError::NonFinite { index: 0, value } if value.is_infinite()),
            "got {err:?}"
        );
    }

    /// Acceptance criterion (#13), worked example: per-capita need =
    /// need / population, per trial, with P10/P50/P90 read from the
    /// result. Need and population are drawn as the two marginals of one
    /// copula (rho 0.5) from one seed set and window, so they share a
    /// coherence id. The draw is seeded, so the test is deterministic.
    /// Need is in millions (median 20), population in millions
    /// (median 80), so per-capita P50 sits near 0.25.
    #[test]
    fn per_capita_need_acceptance() {
        let need_m = Metalog::new(vec![20.0f64.ln(), 0.5], MetalogBounds::Lower(0.0)).unwrap();
        let pop_m = Metalog::new(vec![80.0f64.ln(), 0.3], MetalogBounds::Lower(0.0)).unwrap();
        let copula =
            GaussianCopula::new(vec![vec![1.0, 0.5], vec![0.5, 1.0]], vec![need_m, pop_m]).unwrap();
        let need = Sip::draw_copula(&copula, 0, &seeds(1956), 1, 10_000).unwrap();
        let population = Sip::draw_copula(&copula, 1, &seeds(1956), 1, 10_000).unwrap();
        assert_eq!(need.coherence(), population.coherence());

        let per_capita = need.div(&population).unwrap();
        assert_eq!(per_capita.trial_count(), 10_000);
        assert_eq!(per_capita.coherence(), need.coherence());
        // Every trial is exactly the per-trial division.
        for (i, &got) in per_capita.trials().iter().enumerate() {
            assert_eq!(got, need.trials()[i] / population.trials()[i], "trial {i}");
        }
        let (p10, p50, p90) = (
            per_capita.percentile(0.10).unwrap(),
            per_capita.percentile(0.50).unwrap(),
            per_capita.percentile(0.90).unwrap(),
        );
        assert!(
            p10 > 0.0 && p10 <= p50 && p50 <= p90,
            "P10 {p10}, P50 {p50}, P90 {p90}"
        );
        assert!(
            (0.15..0.40).contains(&p50),
            "P50 {p50} outside the expected band near 20/80"
        );
    }
}
