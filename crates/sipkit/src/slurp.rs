//! Slurp bundle: marginals + Gaussian copula + seeds + provenance, with
//! save/load as SIPmath 3.1 JSON (#14).
//!
//! A bundle is a *virtual SLURP*: the JSON library carries the generator
//! inputs (Metalog marginals, Gaussian copula, HDR seeds, trial window)
//! and the draws are reproduced on any platform from those inputs, bit
//! for bit. Nothing is stored except the generator inputs, the provenance,
//! and the coherence ids of stored SIPs — the trials themselves are
//! always recomputed, so a saved bundle lets the P10/P90 bands reproduce
//! exactly from git.
//!
//! ## Format
//!
//! The JSON follows the SIPmath 3.1 model shape (the repo's TS
//! `SipMathModelSchema` models the same shape): top-level `name`,
//! `objectType: "sipModel"`, `libraryType`, `version`, `provenance`,
//! `PM_Trials`, `globalVariables` (correlation matrices, sparse
//! upper-triangular), `U01: {rng, copula}`, `sips`. One group is one
//! Gaussian copula node plus its marginal SIPs; a group's dimensions draw
//! from one HDR seed set with `var_id + i` per dimension, exactly as
//! [`GaussianCopula`] samples. `PM_Index` is 1-based: the bundle's
//! `firstCounter` (default 1) is the first trial's counter.
//!
//! Three sipkit-specific pieces live under a top-level `"sipkit"` object
//! (the published schema sets `additionalProperties: true`, so the extra
//! key does not break schema validation):
//!
//! * `"format": "sipkit-slurp/1"` — the bundle format identifier. An
//!   unknown format is a typed error; a file without the block is read as
//!   plain SIPmath 3.1 (see [`Slurp::from_sipmath_json`]).
//! * `"provenance": {"source", "retrieved", "method"}` — the structured
//!   provenance. The top-level `provenance` string is derived from it
//!   (`"{source}; retrieved {retrieved}; {method}"`), so the published
//!   schema (which types `provenance` as a string) still validates.
//! * `"firstCounter"` — the first trial's counter for every group.
//!
//! Coherence ids travel in each SIP's `metadata` as
//! `{"coherenceId": "<hex>"}`. For virtual SIPs the id is re-derived on
//! load from the persisted generator inputs and must match the stored
//! value; for stored SIPs the id is persisted and restored, never
//! re-minted — that is what makes ids survive save/load.
//!
//! ## Compatibility verdict: SIPmath 3.1 compatible (bounded scope)
//!
//! The emitted JSON validates against the published schema
//! (`multi-lib-schema-2021-08-19.json`, draft-07 — vendored as a test
//! fixture) **and** the kernel reproduces canonical library #9's published
//! calibration trials: the first three trials of `Variable1`,
//! `Variable2_seed3_param` (Seed3 = 1) and `StandardNormal` match the
//! published values to max |diff| ≈ 4.5e-7, inside the 1e-6 tolerance
//! (the published values are rounded to 6 decimals). Both halves of #14's
//! rule are therefore verified, so the format is called "SIPmath 3.1
//! compatible" — for the Gaussian-copula Metalog subset only (canonical
//! Lib 02 shape). The verdict's limits, stated plainly:
//!
//! * There is **no separate SIPmath 3.1 Standard document**: 3.1 is the
//!   3.0 Standard (28 Oct 2021, rev. 24 Jan 2022) plus Analytica's
//!   SipMath 3.1 feature table. `libraryType` is therefore `"SIPmath 3.1"`
//!   as a label for that combination, not a pointer to a 3.1 document.
//! * The published schema is weak: its root requires only `name`, and it
//!   does not mention `objectType`, `libraryType`, or `PM_Trials` at all.
//!   Schema validation alone would pass almost anything, so the tests
//!   additionally enforce the prose-level requirements (`objectType ==
//!   "sipModel"`, well-formed `U01.rng`/`U01.copula`/`sips`, Metalog
//!   arguments carrying `aCoefficients`).
//! * `Metalog_1_0` is emitted (what the canonical libraries use). The
//!   1.0/2.0 distinction is not specified in the retrieved material and
//!   the repo's runner treats both identically.
//! * Out of scope for this cut: other copula families, empirical copula
//!   layers, discrete (`Lookup_Table`) SIPs, shares-summing-to-1, the
//!   agent skill, and environment-specific functions (`PsiNormal`,
//!   `RiskNormal`), which are skipped with a note on import.
//!
//! ## Scope notes
//!
//! * Duplicate seed sets are rejected (independence by default): two
//!   groups sharing `(entity, seed3, seed4)` with overlapping `var_id`
//!   ranges cannot both be in one bundle. That also means two SIPs
//!   sharing one rng node cannot both be imported — the first cut has no
//!   representation for deliberate shared-rng coupling.
//! * A copula's dimensions must share one seed set with consecutive
//!   `var_id`s (`var_id .. var_id + dims`); a file whose copula
//!   dimensions use unrelated seeds fails import with a typed error.
//! * `counter` must be `"PM_Index"` on import; a numeric (fixed) counter
//!   is rejected — the bundle draws a trial window, not one fixed trial.

use std::collections::{HashMap, HashSet};
use std::fmt;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::content_hash::{
    ContentHash, DOMAIN as CONTENT_DOMAIN, digest, push_correlation, push_metalog, push_str,
    push_u32, push_u64,
};
use crate::convert::{Conversion, ConversionError, ConversionOptions};
use crate::copula::{CopulaError, GaussianCopula};
use crate::hdr::{HdrError, HdrSeeds, MAX_SEED, check_seeds as hdr_check_seeds};
use crate::metalog::{Metalog, MetalogBounds, MetalogError};
use crate::sip::{CoherenceId, Sip, SipError, hex_encode};

/// Bundle format identifier (see module docs). Unknown values are a
/// typed error on load.
pub const SLURP_FORMAT: &str = "sipkit-slurp/1";
/// `libraryType` written on emitted bundles.
pub const LIBRARY_TYPE: &str = "SIPmath 3.1";
/// Default trial count when an imported 3.1 file carries no `PM_Trials`
/// (lib 09 has none); matches the treemap convention.
pub const DEFAULT_TRIALS: usize = 10_000;

#[derive(Debug)]
pub enum SlurpError {
    /// JSON parsing or serialization failed.
    Json(serde_json::Error),
    /// The input is not a well-formed bundle or 3.1 library (message
    /// says what is wrong).
    Malformed(String),
    /// `sipkit.format` is present but not a format this code reads.
    UnknownFormat(String),
    /// Two groups share a seed set (same entity/seed3/seed4 with
    /// overlapping `var_id` ranges); independence by default.
    DuplicateSeedSet {
        first: String,
        second: String,
    },
    /// A parameterised seed (e.g. `{"type": "parameter", "name": ...}`)
    /// was not supplied on import.
    UnresolvedParameter(String),
    /// A function the first cut does not implement (message names the
    /// SIP/copula and the function).
    UnsupportedFunction(String),
    /// A persisted coherence id does not match the id re-derived from
    /// the persisted generator inputs.
    IdMismatch {
        sip: String,
        expected: String,
        got: String,
    },
    Metalog(MetalogError),
    Copula(CopulaError),
    Hdr(HdrError),
    Sip(SipError),
}

impl fmt::Display for SlurpError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Json(e) => write!(f, "invalid JSON: {e}"),
            Self::Malformed(m) => write!(f, "malformed bundle: {m}"),
            Self::UnknownFormat(v) => write!(f, "unknown slurp format: {v}"),
            Self::DuplicateSeedSet { first, second } => write!(
                f,
                "duplicate seed set: groups \"{first}\" and \"{second}\" share seeds"
            ),
            Self::UnresolvedParameter(n) => {
                write!(f, "parameterised seed \"{n}\" was not supplied on import")
            }
            Self::UnsupportedFunction(m) => write!(f, "unsupported: {m}"),
            Self::IdMismatch { sip, expected, got } => write!(
                f,
                "coherence id mismatch for \"{sip}\": persisted {expected}, re-derived {got}"
            ),
            Self::Metalog(e) => write!(f, "{e}"),
            Self::Copula(e) => write!(f, "{e}"),
            Self::Hdr(e) => write!(f, "{e}"),
            Self::Sip(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for SlurpError {}

impl From<serde_json::Error> for SlurpError {
    fn from(e: serde_json::Error) -> Self {
        Self::Json(e)
    }
}

impl From<MetalogError> for SlurpError {
    fn from(e: MetalogError) -> Self {
        Self::Metalog(e)
    }
}

impl From<CopulaError> for SlurpError {
    fn from(e: CopulaError) -> Self {
        Self::Copula(e)
    }
}

impl From<HdrError> for SlurpError {
    fn from(e: HdrError) -> Self {
        Self::Hdr(e)
    }
}

impl From<SipError> for SlurpError {
    fn from(e: SipError) -> Self {
        Self::Sip(e)
    }
}

fn malformed(msg: impl Into<String>) -> SlurpError {
    SlurpError::Malformed(msg.into())
}

/// Provenance minimum (issue #14): source name, retrieval date, method.
/// `source` must be non-empty; the other two may be empty on import
/// (defaulted from the file's `dateCreated` / `"unknown"`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Provenance {
    pub source: String,
    pub retrieved: String,
    pub method: String,
}

impl Provenance {
    pub fn new(source: String, retrieved: String, method: String) -> Result<Self, SlurpError> {
        if source.is_empty() {
            return Err(malformed("provenance source must be non-empty"));
        }
        Ok(Self {
            source,
            retrieved,
            method,
        })
    }

    /// The top-level `provenance` string (the published schema types
    /// `provenance` as a string); derived from the structured fields so
    /// the two representations cannot disagree.
    pub fn as_string(&self) -> String {
        format!(
            "{}; retrieved {}; {}",
            self.source, self.retrieved, self.method
        )
    }
}

/// One named Metalog marginal.
#[derive(Debug, Clone, PartialEq)]
pub struct NamedMetalog {
    pub name: String,
    pub metalog: Metalog,
}

/// One coupled set of marginals: a Gaussian copula over `marginals`
/// (or independent direct draws when `correlation` is `None`), all drawn
/// from one HDR seed set with `var_id + i` per dimension `i`.
#[derive(Debug, Clone, PartialEq)]
pub struct SlurpGroup {
    pub name: String,
    pub seeds: HdrSeeds,
    pub correlation: Option<Vec<Vec<f64>>>,
    pub marginals: Vec<NamedMetalog>,
}

impl SlurpGroup {
    /// The marginal Metalogs of a marginal list, in order.
    fn metalogs(marginals: &[NamedMetalog]) -> Vec<Metalog> {
        marginals.iter().map(|m| m.metalog.clone()).collect()
    }

    /// Validate a group: non-empty name and marginals; seeds in range;
    /// `var_id + dims - 1` in range; the correlation (when present) a
    /// valid Gaussian copula for exactly these marginals.
    pub fn new(
        name: String,
        seeds: HdrSeeds,
        correlation: Option<Vec<Vec<f64>>>,
        marginals: Vec<NamedMetalog>,
    ) -> Result<Self, SlurpError> {
        if name.is_empty() {
            return Err(malformed("group name must be non-empty"));
        }
        if marginals.is_empty() {
            return Err(malformed(format!(
                "group \"{name}\" must have at least one marginal"
            )));
        }
        check_seeds(&seeds)?;
        let dims = marginals.len() as u64;
        if seeds.var_id as u64 + dims - 1 > MAX_SEED as u64 {
            return Err(malformed(format!(
                "group \"{name}\": var_id {} + {} dims exceeds MAX_SEED",
                seeds.var_id, dims
            )));
        }
        if let Some(matrix) = &correlation {
            GaussianCopula::new(matrix.clone(), Self::metalogs(&marginals))?;
        }
        Ok(Self {
            name,
            seeds,
            correlation,
            marginals,
        })
    }

    /// `var_id` interval this group draws from: `[var_id, var_id + dims)`.
    fn var_id_range(&self) -> (u64, u64) {
        let start = self.seeds.var_id as u64;
        (start, start + self.marginals.len() as u64)
    }

    /// The copula for this group (when it has one).
    fn copula(&self) -> Result<Option<GaussianCopula>, SlurpError> {
        match &self.correlation {
            None => Ok(None),
            Some(matrix) => {
                let ms = Self::metalogs(&self.marginals);
                Ok(Some(GaussianCopula::new(matrix.clone(), ms)?))
            }
        }
    }
}

/// One stored SIP: raw trials plus the coherence id they were
/// constructed with. The id is persisted on save and restored on load,
/// never re-minted.
#[derive(Debug, Clone, PartialEq)]
pub struct StoredSip {
    pub name: String,
    pub trials: Vec<f64>,
    pub coherence: CoherenceId,
}

impl StoredSip {
    pub fn new(name: String, trials: Vec<f64>, coherence: CoherenceId) -> Result<Self, SlurpError> {
        if name.is_empty() {
            return Err(malformed("stored SIP name must be non-empty"));
        }
        Sip::validate_trials(&trials)?;
        Ok(Self {
            name,
            trials,
            coherence,
        })
    }
}

/// A drawn SIP: its name and the validated carrier.
#[derive(Debug, Clone, PartialEq)]
pub struct DrawnSip {
    pub name: String,
    pub sip: Sip,
}

/// A Slurp bundle: named, versioned, with provenance; one or more
/// coupled groups and/or stored SIPs, drawn over `trials` trials from
/// counter `first_counter` (PM_Index is 1-based).
#[derive(Debug, Clone, PartialEq)]
pub struct Slurp {
    pub name: String,
    pub version: String,
    pub provenance: Provenance,
    pub trials: usize,
    pub first_counter: u32,
    pub groups: Vec<SlurpGroup>,
    pub stored: Vec<StoredSip>,
}

impl Slurp {
    /// Validate and build a bundle. Rejects: empty name/version; zero
    /// trials; `first_counter` 0 (PM_Index is 1-based) or a window
    /// running past `MAX_SEED`; no groups and no stored SIPs; duplicate
    /// group, marginal, or stored names; duplicate seed sets
    /// (independence by default — see module docs).
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        name: String,
        version: String,
        provenance: Provenance,
        trials: usize,
        first_counter: u32,
        groups: Vec<SlurpGroup>,
        stored: Vec<StoredSip>,
    ) -> Result<Self, SlurpError> {
        if name.is_empty() {
            return Err(malformed("bundle name must be non-empty"));
        }
        if version.is_empty() {
            return Err(malformed("bundle version must be non-empty"));
        }
        if trials == 0 {
            return Err(malformed("bundle must draw at least one trial"));
        }
        if first_counter == 0 {
            return Err(malformed(
                "first_counter must be >= 1 (PM_Index is 1-based)",
            ));
        }
        let window_end = first_counter as u64 + trials as u64 - 1;
        if window_end > MAX_SEED as u64 {
            return Err(malformed(format!(
                "trial window {first_counter}..{window_end} exceeds MAX_SEED",
            )));
        }
        if groups.is_empty() && stored.is_empty() {
            return Err(malformed(
                "bundle must have at least one group or stored SIP",
            ));
        }
        check_unique_names(&groups, &stored)?;
        check_no_duplicate_seed_sets(&groups)?;
        Ok(Self {
            name,
            version,
            provenance,
            trials,
            first_counter,
            groups,
            stored,
        })
    }

    /// The content hash of this bundle (#15): a manifest hash over
    /// the name, version, trial count, and first counter, then, in
    /// order, each group's parameters (name, HDR seed set, correlation
    /// matrix or "none", each marginal's name, Metalog coefficients,
    /// and bounds) and each stored SIP (name, the content hash of its
    /// trials, and its persisted coherence id). The manifest hashes
    /// the virtual library's *parameters*, not drawn trials. Provenance
    /// is excluded (retrieval metadata, not content). See the
    /// `content_hash` module docs for the canonicalization rule and
    /// for what a hash does not prove.
    pub fn content_hash(&self) -> ContentHash {
        let mut b = Vec::new();
        b.extend_from_slice(CONTENT_DOMAIN);
        b.extend_from_slice(b"slurp\0");
        push_str(&mut b, &self.name);
        push_str(&mut b, &self.version);
        push_u64(&mut b, self.trials as u64);
        push_u32(&mut b, self.first_counter);
        push_u64(&mut b, self.groups.len() as u64);
        for group in &self.groups {
            push_str(&mut b, &group.name);
            push_u32(&mut b, group.seeds.entity);
            push_u32(&mut b, group.seeds.var_id);
            push_u32(&mut b, group.seeds.seed3);
            push_u32(&mut b, group.seeds.seed4);
            push_correlation(&mut b, group.correlation.as_deref());
            push_u64(&mut b, group.marginals.len() as u64);
            for marginal in &group.marginals {
                push_str(&mut b, &marginal.name);
                push_metalog(&mut b, &marginal.metalog);
            }
        }
        push_u64(&mut b, self.stored.len() as u64);
        for stored in &self.stored {
            push_str(&mut b, &stored.name);
            // Fixed-length digests need no length prefix: the manifest
            // commits to the trials through their hash.
            b.extend_from_slice(crate::content_hash::hash_trials(&stored.trials).as_bytes());
            b.extend_from_slice(stored.coherence.as_bytes());
        }
        digest(&b)
    }

    /// Draw every SIP in the bundle: each group's marginals in order,
    /// then the stored SIPs. Deterministic in the bundle contents.
    pub fn draw(&self) -> Result<Vec<DrawnSip>, SlurpError> {
        self.draw_n(self.trials)
    }

    /// Draw `count` trials per SIP (the calibration tests draw 3).
    pub fn draw_n(&self, count: usize) -> Result<Vec<DrawnSip>, SlurpError> {
        let mut out = Vec::new();
        for group in &self.groups {
            out.extend(draw_group_marginals(group, self.first_counter, count)?);
        }
        for s in &self.stored {
            out.push(DrawnSip {
                name: s.name.clone(),
                sip: Sip::new(s.trials.clone(), s.coherence)?,
            });
        }
        Ok(out)
    }

    /// Draw `count` trials for one group, by name.
    pub fn draw_group(&self, name: &str, count: usize) -> Result<Vec<DrawnSip>, SlurpError> {
        let group = self
            .groups
            .iter()
            .find(|g| g.name == name)
            .ok_or_else(|| malformed(format!("unknown group \"{name}\"")))?;
        draw_group_marginals(group, self.first_counter, count)
    }

    /// Convert this bundle's stored arrays to a virtual group (#23):
    /// same name, bumped version, the original's groups carried over,
    /// the stored SIPs replaced by one new virtual group, plus a
    /// before/after comparison. The source bundle is never mutated.
    /// See `convert::convert_to_virtual` for the pipeline, the
    /// calibration, and the lossiness the comparison carries.
    pub fn to_virtual(&self, options: ConversionOptions) -> Result<Conversion, ConversionError> {
        crate::convert::convert_to_virtual(self, options)
    }

    /// The coherence id a group's marginal draws with — the same
    /// derivation the draw performs, without drawing.
    pub fn group_marginal_id(
        &self,
        group: &str,
        marginal: &str,
    ) -> Result<CoherenceId, SlurpError> {
        let g = self
            .groups
            .iter()
            .find(|g| g.name == group)
            .ok_or_else(|| malformed(format!("unknown group \"{group}\"")))?;
        let dim = g
            .marginals
            .iter()
            .position(|m| m.name == marginal)
            .ok_or_else(|| {
                malformed(format!("group \"{group}\" has no marginal \"{marginal}\""))
            })?;
        derive_group_marginal_id(g, dim, self.first_counter)
    }
}

/// Names must be unambiguous where they are used as keys: group names
/// among groups (lookup by name), marginal and stored names among draw
/// outputs (one map). A group may share its name with its single
/// marginal — import does exactly that (a singleton direct group named
/// after its SIP) — because the group name never appears as a draw key.
fn check_unique_names(groups: &[SlurpGroup], stored: &[StoredSip]) -> Result<(), SlurpError> {
    let mut group_names: HashSet<&str> = HashSet::new();
    let mut sip_names: HashSet<&str> = HashSet::new();
    for g in groups {
        if !group_names.insert(g.name.as_str()) {
            return Err(malformed(format!("duplicate group name \"{}\"", g.name)));
        }
        for m in &g.marginals {
            if !sip_names.insert(m.name.as_str()) {
                return Err(malformed(format!("duplicate SIP name \"{}\"", m.name)));
            }
        }
    }
    for s in stored {
        if !sip_names.insert(s.name.as_str()) {
            return Err(malformed(format!("duplicate SIP name \"{}\"", s.name)));
        }
    }
    Ok(())
}

/// Duplicate seed sets: same (entity, seed3, seed4) with overlapping
/// var_id ranges draw identical uniforms.
fn check_no_duplicate_seed_sets(groups: &[SlurpGroup]) -> Result<(), SlurpError> {
    for i in 0..groups.len() {
        for j in (i + 1)..groups.len() {
            let (a, b) = (&groups[i], &groups[j]);
            if a.seeds.entity == b.seeds.entity
                && a.seeds.seed3 == b.seeds.seed3
                && a.seeds.seed4 == b.seeds.seed4
            {
                let (a0, a1) = a.var_id_range();
                let (b0, b1) = b.var_id_range();
                if a0 < b1 && b0 < a1 {
                    return Err(SlurpError::DuplicateSeedSet {
                        first: a.name.clone(),
                        second: b.name.clone(),
                    });
                }
            }
        }
    }
    Ok(())
}

/// Seed-range validation, shared with the HDR module: the error text
/// is preserved by mapping hdr's error into the same malformed message.
fn check_seeds(seeds: &HdrSeeds) -> Result<(), SlurpError> {
    hdr_check_seeds(seeds).map_err(|e| malformed(e.to_string()))
}

/// Draw one group's marginals. Copula groups share one id (same seeds,
/// copula, window); direct-draw marginals each use `var_id + i`, so
/// their ids differ.
fn draw_group_marginals(
    group: &SlurpGroup,
    first_counter: u32,
    count: usize,
) -> Result<Vec<DrawnSip>, SlurpError> {
    let mut out = Vec::with_capacity(group.marginals.len());
    match group.copula()? {
        Some(copula) => {
            // One joint draw serves every marginal.
            let sips = Sip::draw_copula_all(&copula, &group.seeds, first_counter, count)?;
            for (m, sip) in group.marginals.iter().zip(sips) {
                out.push(DrawnSip {
                    name: m.name.clone(),
                    sip,
                });
            }
        }
        None => {
            for (i, m) in group.marginals.iter().enumerate() {
                let dim_seeds = HdrSeeds {
                    var_id: group.seeds.var_id + i as u32,
                    ..group.seeds
                };
                out.push(DrawnSip {
                    name: m.name.clone(),
                    sip: Sip::draw(&m.metalog, &dim_seeds, first_counter, count)?,
                });
            }
        }
    }
    Ok(out)
}

/// The coherence id a group's marginal `dim` draws with — the same
/// derivation [`Sip::draw`] / [`Sip::draw_copula`] perform, factored out
/// so save and load agree without drawing.
fn derive_group_marginal_id(
    group: &SlurpGroup,
    dim: usize,
    first_counter: u32,
) -> Result<CoherenceId, SlurpError> {
    match group.copula()? {
        Some(copula) => Ok(CoherenceId::for_virtual(
            &group.seeds,
            first_counter,
            Some(&copula),
        )),
        None => {
            let dim_seeds = HdrSeeds {
                var_id: group.seeds.var_id + dim as u32,
                ..group.seeds
            };
            Ok(CoherenceId::for_virtual(&dim_seeds, first_counter, None))
        }
    }
}

// ---------------------------------------------------------------------------
// JSON model (serde structs mirroring the 3.1 shape)
// ---------------------------------------------------------------------------

/// Derived wiring names. The copula node takes the group name itself, so
/// a group round-trips exactly; rng / matrix / layer names derive from it.
fn rng_name(group: &str, dim: usize) -> String {
    format!("rng_{group}_{dim}")
}
fn matrix_name(group: &str) -> String {
    format!("corr_{group}")
}
fn layer_name(group: &str, dim: usize) -> String {
    format!("cl_{group}_{dim}")
}

#[derive(Serialize, Deserialize)]
struct BundleJson {
    name: String,
    // Optional in the struct so import can report a proper typed error
    // instead of a bare serde "missing field"; the code checks them.
    #[serde(rename = "objectType", default)]
    object_type: Option<String>,
    #[serde(rename = "libraryType", default)]
    library_type: Option<String>,
    #[serde(default)]
    version: Option<String>,
    #[serde(
        rename = "dateCreated",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    date_created: Option<String>,
    #[serde(default)]
    provenance: Option<String>,
    #[serde(rename = "PM_Trials", default)]
    pm_trials: Option<usize>,
    #[serde(
        rename = "globalVariables",
        default,
        skip_serializing_if = "Vec::is_empty"
    )]
    global_variables: Vec<GlobalVarJson>,
    #[serde(rename = "U01", default)]
    u01: U01Json,
    #[serde(default)]
    sips: Vec<SipJson>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    sipkit: Option<SipkitJson>,
}

#[derive(Serialize, Deserialize, Default)]
struct U01Json {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    rng: Vec<RngJson>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    copula: Vec<CopulaJson>,
}

#[derive(Serialize, Deserialize, Clone)]
struct RngJson {
    name: String,
    function: String,
    arguments: Value,
}

#[derive(Serialize, Deserialize)]
struct CopulaJson {
    name: String,
    function: String,
    arguments: Value,
    #[serde(rename = "copulaLayer")]
    copula_layer: Vec<String>,
}

#[derive(Serialize, Deserialize)]
struct GlobalVarJson {
    name: String,
    value: Value,
}

#[derive(Serialize, Deserialize)]
struct SipJson {
    name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    environment: Option<String>,
    #[serde(rename = "ref")]
    ref_: SipRefJson,
    function: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    rounding: Option<String>,
    arguments: Value,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    metadata: Option<Value>,
}

#[derive(Serialize, Deserialize, Clone)]
struct SipRefJson {
    source: String,
    name: String,
    #[serde(
        rename = "copulaLayer",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    copula_layer: Option<String>,
}

#[derive(Serialize, Deserialize)]
struct SipkitJson {
    format: String,
    provenance: Provenance,
    #[serde(rename = "firstCounter")]
    first_counter: u32,
    groups: Vec<SipkitGroupJson>,
}

#[derive(Serialize, Deserialize)]
struct SipkitGroupJson {
    name: String,
    marginals: Vec<String>,
}

// ---------------------------------------------------------------------------
// Small Value-parsing helpers (typed errors, not panics)
// ---------------------------------------------------------------------------

fn obj<'a>(v: &'a Value, what: &str) -> Result<&'a serde_json::Map<String, Value>, SlurpError> {
    v.as_object()
        .ok_or_else(|| malformed(format!("{what} must be a JSON object")))
}

fn req<'a>(
    o: &'a serde_json::Map<String, Value>,
    field: &str,
    what: &str,
) -> Result<&'a Value, SlurpError> {
    o.get(field)
        .ok_or_else(|| malformed(format!("{what} is missing required field \"{field}\"")))
}

fn as_str<'a>(v: &'a Value, what: &str) -> Result<&'a str, SlurpError> {
    v.as_str()
        .ok_or_else(|| malformed(format!("{what} must be a string")))
}

fn as_f64(v: &Value, what: &str) -> Result<f64, SlurpError> {
    let x = v
        .as_f64()
        .ok_or_else(|| malformed(format!("{what} must be a number")))?;
    if !x.is_finite() {
        return Err(malformed(format!("{what} must be finite")));
    }
    Ok(x)
}

fn as_array<'a>(v: &'a Value, what: &str) -> Result<&'a Vec<Value>, SlurpError> {
    v.as_array()
        .ok_or_else(|| malformed(format!("{what} must be an array")))
}

fn bounds_to_json(bounds: &MetalogBounds) -> (Option<f64>, Option<f64>) {
    match bounds {
        MetalogBounds::Unbounded => (None, None),
        MetalogBounds::Lower(b) => (Some(*b), None),
        MetalogBounds::Upper(b) => (None, Some(*b)),
        MetalogBounds::Bounded { lower, upper } => (Some(*lower), Some(*upper)),
    }
}

fn bounds_from_json(lower: Option<f64>, upper: Option<f64>) -> MetalogBounds {
    match (lower, upper) {
        (None, None) => MetalogBounds::Unbounded,
        (Some(l), None) => MetalogBounds::Lower(l),
        (None, Some(u)) => MetalogBounds::Upper(u),
        (Some(l), Some(u)) => MetalogBounds::Bounded { lower: l, upper: u },
    }
}

/// Dense correlation matrix -> sparse upper-triangular `{columns, rows,
/// matrix}` global-variable value, as in the canonical Lib 02 example.
fn matrix_to_sparse(matrix: &[Vec<f64>], names: &[String]) -> Value {
    let mut entries = Vec::new();
    for (i, row) in matrix.iter().enumerate() {
        for (j, v) in row.iter().enumerate().skip(i) {
            entries.push(serde_json::json!({
                "row": names[i],
                "col": names[j],
                "value": v,
            }));
        }
    }
    serde_json::json!({
        "columns": names,
        "rows": names,
        "matrix": entries,
    })
}

/// Sparse `{columns, rows, matrix}` value -> dense matrix, filling
/// symmetrically (missing triangle filled from its mirror, per
/// Analytica). `columns` and `rows` must be the same list; its order is
/// the dimension order.
fn sparse_to_dense(value: &Value, what: &str) -> Result<Vec<Vec<f64>>, SlurpError> {
    let o = obj(value, what)?;
    let columns = as_array(req(o, "columns", what)?, &format!("{what}.columns"))?;
    let rows = as_array(req(o, "rows", what)?, &format!("{what}.rows"))?;
    if columns.len() != rows.len() {
        return Err(malformed(format!(
            "{what}: columns ({}) and rows ({}) differ in length",
            columns.len(),
            rows.len()
        )));
    }
    let mut names = Vec::with_capacity(rows.len());
    for (i, (c, r)) in columns.iter().zip(rows.iter()).enumerate() {
        let c = as_str(c, &format!("{what}.columns[{i}]"))?;
        let r = as_str(r, &format!("{what}.rows[{i}]"))?;
        if c != r {
            return Err(malformed(format!(
                "{what}: columns[{i}] \"{c}\" != rows[{i}] \"{r}\""
            )));
        }
        names.push(c.to_string());
    }
    let n = names.len();
    let mut dense: Vec<Vec<Option<f64>>> = vec![vec![None; n]; n];
    for (i, e) in as_array(req(o, "matrix", what)?, &format!("{what}.matrix"))?
        .iter()
        .enumerate()
    {
        let eo = obj(e, &format!("{what}.matrix[{i}]"))?;
        let row = as_str(req(eo, "row", &format!("{what}.matrix[{i}]"))?, "row")?;
        let col = as_str(req(eo, "col", &format!("{what}.matrix[{i}]"))?, "col")?;
        let value = as_f64(
            req(eo, "value", &format!("{what}.matrix[{i}]"))?,
            "matrix value",
        )?;
        let ri = names
            .iter()
            .position(|x| x == row)
            .ok_or_else(|| malformed(format!("{what}: unknown row \"{row}\"")))?;
        let ci = names
            .iter()
            .position(|x| x == col)
            .ok_or_else(|| malformed(format!("{what}: unknown col \"{col}\"")))?;
        dense[ri][ci] = Some(value);
        dense[ci][ri] = Some(value);
    }
    let mut out = vec![vec![0.0; n]; n];
    for i in 0..n {
        for j in 0..n {
            match dense[i][j] {
                Some(v) => out[i][j] = v,
                None => {
                    return Err(malformed(format!(
                        "{what}: missing matrix entry for ({}, {})",
                        names[i], names[j]
                    )));
                }
            }
        }
    }
    Ok(out)
}

// ---------------------------------------------------------------------------
// Export
// ---------------------------------------------------------------------------

impl Slurp {
    /// Full bundle JSON (with the `sipkit` block), pretty-printed.
    /// Floats serialize with ryu shortest-round-trip representation, so
    /// they parse back bit for bit.
    pub fn to_json(&self) -> Result<String, SlurpError> {
        let mut bundle = self.to_bundle_json()?;
        bundle.sipkit = Some(self.sipkit_block());
        Ok(serde_json::to_string_pretty(&bundle)?)
    }

    /// Pure SIPmath 3.1 JSON (no `sipkit` block): the shape other SIPmath
    /// tools read. Provenance is the derived string; the trial window
    /// (`firstCounter`) is not carried — 3.1 draws from `PM_Index`,
    /// i.e. counter 1.
    pub fn to_sipmath_json(&self) -> Result<String, SlurpError> {
        let bundle = self.to_bundle_json()?;
        Ok(serde_json::to_string_pretty(&bundle)?)
    }

    /// The `sipkit` block: format, provenance, trial window, and the
    /// group plan.
    fn sipkit_block(&self) -> SipkitJson {
        SipkitJson {
            format: SLURP_FORMAT.to_string(),
            provenance: self.provenance.clone(),
            first_counter: self.first_counter,
            groups: self
                .groups
                .iter()
                .map(|g| SipkitGroupJson {
                    name: g.name.clone(),
                    marginals: g.marginals.iter().map(|m| m.name.clone()).collect(),
                })
                .collect(),
        }
    }

    /// Bundle JSON without the `sipkit` block (added by `to_json`).
    fn to_bundle_json(&self) -> Result<BundleJson, SlurpError> {
        let mut parts = BundleParts::default();
        for group in &self.groups {
            parts.add_group(self, group)?;
        }
        if !self.stored.is_empty() {
            parts.add_stored(&self.stored);
        }
        Ok(BundleJson {
            name: self.name.clone(),
            object_type: Some("sipModel".to_string()),
            library_type: Some(LIBRARY_TYPE.to_string()),
            version: Some(self.version.clone()),
            date_created: Some(self.provenance.retrieved.clone()),
            provenance: Some(self.provenance.as_string()),
            pm_trials: Some(self.trials),
            global_variables: parts.global_variables,
            u01: U01Json {
                rng: parts.rng_nodes,
                copula: parts.copula_nodes,
            },
            sips: parts.sips,
            sipkit: None,
        })
    }

    /// One SIP node per marginal: copula refs (with layers) for coupled
    /// groups, rng refs for direct groups.
    fn build_sip_nodes(
        &self,
        group: &SlurpGroup,
        rng_names: &[String],
        layers: Option<&[String]>,
    ) -> Result<Vec<SipJson>, SlurpError> {
        let mut sips = Vec::with_capacity(group.marginals.len());
        for (i, m) in group.marginals.iter().enumerate() {
            let ref_ = match layers {
                Some(layers) => SipRefJson {
                    source: "copula".to_string(),
                    name: group.name.clone(),
                    copula_layer: Some(layers[i].clone()),
                },
                None => SipRefJson {
                    source: "rng".to_string(),
                    name: rng_names[i].clone(),
                    copula_layer: None,
                },
            };
            sips.push(self.metalog_sip_json(group, i, m, ref_)?);
        }
        Ok(sips)
    }

    fn metalog_sip_json(
        &self,
        group: &SlurpGroup,
        dim: usize,
        m: &NamedMetalog,
        ref_: SipRefJson,
    ) -> Result<SipJson, SlurpError> {
        let (lower, upper) = bounds_to_json(m.metalog.bounds());
        let mut args = serde_json::json!({ "aCoefficients": m.metalog.coefficients() });
        if let Some(l) = lower {
            args["lowerBound"] = serde_json::json!(l);
        }
        if let Some(u) = upper {
            args["upperBound"] = serde_json::json!(u);
        }
        Ok(SipJson {
            name: m.name.clone(),
            environment: None,
            ref_,
            function: "Metalog_1_0".to_string(),
            rounding: None,
            arguments: args,
            metadata: Some(serde_json::json!({
                "coherenceId": coherence_hex(derive_group_marginal_id(group, dim, self.first_counter)?),
            })),
        })
    }
}

/// The JSON nodes of a bundle, accumulated group by group.
#[derive(Default)]
struct BundleParts {
    global_variables: Vec<GlobalVarJson>,
    rng_nodes: Vec<RngJson>,
    copula_nodes: Vec<CopulaJson>,
    sips: Vec<SipJson>,
}

impl BundleParts {
    fn add_group(&mut self, slurp: &Slurp, group: &SlurpGroup) -> Result<(), SlurpError> {
        let rng_nodes = build_rng_nodes(group);
        let rng_names: Vec<String> = rng_nodes.iter().map(|r| r.name.clone()).collect();
        let (global_var, copula_node, layers) = build_copula_nodes(group, &rng_names);
        let sips = slurp.build_sip_nodes(group, &rng_names, layers.as_deref())?;
        self.rng_nodes.extend(rng_nodes);
        if let Some(gv) = global_var {
            self.global_variables.push(gv);
        }
        if let Some(cn) = copula_node {
            self.copula_nodes.push(cn);
        }
        self.sips.extend(sips);
        Ok(())
    }

    fn add_stored(&mut self, stored: &[StoredSip]) {
        let (index_rng, sips) = build_stored_nodes(stored);
        self.rng_nodes.push(index_rng);
        self.sips.extend(sips);
    }
}

/// One HDR rng node per dimension of the group.
fn build_rng_nodes(group: &SlurpGroup) -> Vec<RngJson> {
    (0..group.marginals.len())
        .map(|i| RngJson {
            name: rng_name(&group.name, i),
            function: "HDR_2_0".to_string(),
            arguments: serde_json::json!({
                "counter": "PM_Index",
                "entity": group.seeds.entity,
                "varId": group.seeds.var_id + i as u32,
                "seed3": group.seeds.seed3,
                "seed4": group.seeds.seed4,
            }),
        })
        .collect()
}

/// The copula node and its correlation global variable for a coupled
/// group, plus the copula layer names — all `None` for a direct-draw
/// group.
fn build_copula_nodes(
    group: &SlurpGroup,
    rng_names: &[String],
) -> (
    Option<GlobalVarJson>,
    Option<CopulaJson>,
    Option<Vec<String>>,
) {
    match &group.correlation {
        Some(matrix) => {
            let dim_names: Vec<String> = group.marginals.iter().map(|m| m.name.clone()).collect();
            let layers: Vec<String> = (0..group.marginals.len())
                .map(|i| layer_name(&group.name, i))
                .collect();
            (
                Some(GlobalVarJson {
                    name: matrix_name(&group.name),
                    value: matrix_to_sparse(matrix, &dim_names),
                }),
                Some(CopulaJson {
                    name: group.name.clone(),
                    function: "GaussianCopula".to_string(),
                    arguments: serde_json::json!({
                        "correlationMatrix": {
                            "type": "globalVariables",
                            "value": matrix_name(&group.name),
                        },
                        "rng": rng_names,
                    }),
                    copula_layer: layers.clone(),
                }),
                Some(layers),
            )
        }
        None => (None, None, None),
    }
}

/// The `Index` rng node plus one `SIP_Array` node per stored SIP.
fn build_stored_nodes(stored: &[StoredSip]) -> (RngJson, Vec<SipJson>) {
    let rng = RngJson {
        name: "indexRng".to_string(),
        function: "Index".to_string(),
        arguments: serde_json::json!({ "counter": "PM_Index" }),
    };
    let sips = stored
        .iter()
        .map(|s| SipJson {
            name: s.name.clone(),
            environment: None,
            ref_: SipRefJson {
                source: "rng".to_string(),
                name: "indexRng".to_string(),
                copula_layer: None,
            },
            function: "SIP_Array".to_string(),
            rounding: None,
            arguments: serde_json::json!({
                "type": "array",
                "value": s.trials,
            }),
            metadata: Some(serde_json::json!({
                "coherenceId": coherence_hex(s.coherence),
            })),
        })
        .collect();
    (rng, sips)
}

// ---------------------------------------------------------------------------
// Import / load
// ---------------------------------------------------------------------------

impl Slurp {
    /// Load a sipkit bundle (requires the `sipkit` block with a known
    /// format). Strict: unsupported functions, missing stored-SIP ids,
    /// and grouping inconsistencies are errors, not skips.
    pub fn from_json(text: &str) -> Result<Self, SlurpError> {
        let bundle: BundleJson = serde_json::from_str(text)?;
        let block = bundle.sipkit.as_ref().ok_or_else(|| {
            malformed(
                "not a sipkit bundle: no \"sipkit\" block \
                 (use from_sipmath_json for plain SIPmath 3.1 files)",
            )
        })?;
        if block.format != SLURP_FORMAT {
            return Err(SlurpError::UnknownFormat(block.format.clone()));
        }
        let (slurp, _) = reconstruct_strict(&bundle, &HashMap::new())?;
        Ok(slurp)
    }

    /// Import a SIPmath 3.1 library. Returns the bundle and the import
    /// notes (SIPs/copulas skipped as out of scope for the first cut).
    /// `params` resolves parameterised seeds
    /// (`{"type": "parameter", "name": ...}`).
    pub fn from_sipmath_json(
        text: &str,
        params: &HashMap<String, u32>,
    ) -> Result<(Self, Vec<String>), SlurpError> {
        let bundle: BundleJson = serde_json::from_str(text)?;
        if let Some(block) = &bundle.sipkit
            && block.format != SLURP_FORMAT
        {
            return Err(SlurpError::UnknownFormat(block.format.clone()));
        }
        reconstruct_lenient(&bundle, params)
    }
}

enum RngDef {
    Hdr(HdrSeeds),
    Index,
}

struct CopulaDef {
    matrix_var: String,
    rng_names: Vec<String>,
    layers: Vec<String>,
}

/// Strictness of reconstruction: the bundle path (`from_json`) errors on
/// anything out of scope; the import path (`from_sipmath_json`) skips it
/// with a note instead (and mints fresh stored ids where the file
/// carries none).
#[derive(Clone, Copy, PartialEq, Eq)]
enum ImportMode {
    Strict,
    Lenient,
}

impl ImportMode {
    fn is_strict(self) -> bool {
        self == ImportMode::Strict
    }
}

/// Header fields every reconstruction needs, resolved from the bundle
/// with mode-dependent defaults (strict requires them present).
struct Header {
    version: String,
    trials: usize,
    provenance: Provenance,
    first_counter: u32,
}

/// Group plan: in bundle mode the sipkit block lists the groups; in
/// import mode groups are inferred, so the plan is empty.
struct GroupPlan {
    order: Vec<String>,
    marginals: HashMap<String, Vec<String>>,
}

/// One SIP as parsed from the file, before group membership is
/// resolved.
struct ParsedSip {
    name: String,
    metalog: Option<Metalog>,
    stored_trials: Option<Vec<f64>>,
    ref_source: String,
    ref_name: String,
    ref_layer: Option<String>,
    coherence_hex: Option<String>,
}

/// Shared reconstruction for both load paths, split into phases so each
/// step can be read on its own. The two entry points differ only in
/// mode.
struct Rebuilder<'a> {
    bundle: &'a BundleJson,
    params: &'a HashMap<String, u32>,
    mode: ImportMode,
}

fn reconstruct_strict(
    bundle: &BundleJson,
    params: &HashMap<String, u32>,
) -> Result<(Slurp, Vec<String>), SlurpError> {
    Rebuilder::new(bundle, params, ImportMode::Strict).rebuild()
}

fn reconstruct_lenient(
    bundle: &BundleJson,
    params: &HashMap<String, u32>,
) -> Result<(Slurp, Vec<String>), SlurpError> {
    Rebuilder::new(bundle, params, ImportMode::Lenient).rebuild()
}

impl<'a> Rebuilder<'a> {
    fn new(bundle: &'a BundleJson, params: &'a HashMap<String, u32>, mode: ImportMode) -> Self {
        Self {
            bundle,
            params,
            mode,
        }
    }

    fn rebuild(self) -> Result<(Slurp, Vec<String>), SlurpError> {
        let mut notes = Vec::new();
        let header = self.parse_header()?;
        let global_vars = self.parse_global_vars()?;
        let rngs = self.parse_rngs(&mut notes)?;
        let copulas = self.parse_copulas(&mut notes)?;
        let plan = self.plan_groups()?;
        let parsed = self.parse_sips(&mut notes)?;
        let groups = self.build_groups(&plan, &parsed, &copulas, &rngs, &global_vars)?;
        let stored = self.build_stored_sips(&parsed, &mut notes)?;
        let slurp = Slurp::new(
            self.bundle.name.clone(),
            header.version,
            header.provenance,
            header.trials,
            header.first_counter,
            groups,
            stored,
        )?;
        self.verify_virtual_ids(&slurp)?;
        Ok((slurp, notes))
    }

    fn parse_header(&self) -> Result<Header, SlurpError> {
        // objectType is required by the standard's prose in all SIPmath
        // libraries; the published schema does not enforce it, so check it
        // here (the honest bar for "compatible").
        match &self.bundle.object_type {
            Some(t) if t == "sipModel" => {}
            Some(t) => {
                return Err(malformed(format!(
                    "objectType must be \"sipModel\", got \"{t}\""
                )));
            }
            None => {
                return Err(malformed(
                    "missing required \"objectType\" (must be \"sipModel\")",
                ));
            }
        }
        if let Some(l) = &self.bundle.library_type {
            if !l.starts_with("SIPmath") {
                return Err(malformed(format!(
                    "libraryType must start with \"SIPmath\", got \"{l}\""
                )));
            }
        } else if self.mode.is_strict() {
            return Err(malformed("missing required \"libraryType\""));
        }
        if self.bundle.name.is_empty() {
            return Err(malformed("bundle name must be non-empty"));
        }
        let block = self.bundle.sipkit.as_ref();
        let version = match &self.bundle.version {
            Some(v) if !v.is_empty() => v.clone(),
            _ => {
                if self.mode.is_strict() {
                    return Err(malformed("missing required \"version\""));
                }
                "1".to_string()
            }
        };
        let trials = match self.bundle.pm_trials {
            Some(t) => t,
            None => {
                if self.mode.is_strict() {
                    return Err(malformed("missing required \"PM_Trials\""));
                }
                DEFAULT_TRIALS
            }
        };
        let (provenance, first_counter) = match block {
            Some(b) => (b.provenance.clone(), b.first_counter),
            None => (
                Provenance {
                    source: self
                        .bundle
                        .provenance
                        .clone()
                        .unwrap_or_else(|| "unknown".to_string()),
                    retrieved: self
                        .bundle
                        .date_created
                        .clone()
                        .unwrap_or_else(|| "unknown".to_string()),
                    method: "imported from SIPmath 3.1 JSON".to_string(),
                },
                1,
            ),
        };
        Ok(Header {
            version,
            trials,
            provenance,
            first_counter,
        })
    }

    /// Global variables (matrices are parsed lazily, when referenced).
    fn parse_global_vars(&self) -> Result<HashMap<String, &Value>, SlurpError> {
        let mut global_vars: HashMap<String, &Value> = HashMap::new();
        for gv in &self.bundle.global_variables {
            if global_vars.insert(gv.name.clone(), &gv.value).is_some() {
                return Err(malformed(format!(
                    "duplicate global variable \"{}\"",
                    gv.name
                )));
            }
        }
        Ok(global_vars)
    }

    fn parse_rngs(&self, notes: &mut Vec<String>) -> Result<HashMap<String, RngDef>, SlurpError> {
        let mut rngs: HashMap<String, RngDef> = HashMap::new();
        for node in &self.bundle.u01.rng {
            let def = match node.function.as_str() {
                "HDR_2_0" => RngDef::Hdr(parse_hdr_args(&node.arguments, self.params, &node.name)?),
                "Index" => RngDef::Index,
                other => {
                    if self.mode.is_strict() {
                        return Err(SlurpError::UnsupportedFunction(format!(
                            "rng \"{}\" uses function \"{other}\"",
                            node.name
                        )));
                    }
                    notes.push(format!(
                        "skipped rng \"{}\" (unsupported function \"{other}\")",
                        node.name
                    ));
                    continue;
                }
            };
            if rngs.insert(node.name.clone(), def).is_some() {
                return Err(malformed(format!("duplicate rng name \"{}\"", node.name)));
            }
        }
        Ok(rngs)
    }

    fn parse_copulas(
        &self,
        notes: &mut Vec<String>,
    ) -> Result<HashMap<String, CopulaDef>, SlurpError> {
        let mut copulas: HashMap<String, CopulaDef> = HashMap::new();
        for node in &self.bundle.u01.copula {
            let def = match node.function.as_str() {
                "GaussianCopula" => parse_gaussian_args(&node.arguments, &node.name)?,
                other => {
                    if self.mode.is_strict() {
                        return Err(SlurpError::UnsupportedFunction(format!(
                            "copula \"{}\" uses function \"{other}\"",
                            node.name
                        )));
                    }
                    notes.push(format!(
                        "skipped copula \"{}\" (unsupported function \"{other}\")",
                        node.name
                    ));
                    continue;
                }
            };
            if def.1.len() != node.copula_layer.len() {
                return Err(malformed(format!(
                    "copula \"{}\": {} rng names but {} copula layers",
                    node.name,
                    def.1.len(),
                    node.copula_layer.len()
                )));
            }
            let def = CopulaDef {
                matrix_var: def.0,
                rng_names: def.1,
                layers: node.copula_layer.clone(),
            };
            if copulas.insert(node.name.clone(), def).is_some() {
                return Err(malformed(format!(
                    "duplicate copula name \"{}\"",
                    node.name
                )));
            }
        }
        Ok(copulas)
    }

    /// Group plan: in bundle mode the sipkit block lists the groups; in
    /// import mode groups are inferred (copula groups from copula nodes,
    /// one singleton group per direct SIP).
    fn plan_groups(&self) -> Result<GroupPlan, SlurpError> {
        let mut order: Vec<String> = Vec::new();
        let mut marginals: HashMap<String, Vec<String>> = HashMap::new();
        if let Some(b) = self.bundle.sipkit.as_ref() {
            for g in &b.groups {
                if g.marginals.is_empty() {
                    return Err(malformed(format!(
                        "sipkit group \"{}\" has no marginals",
                        g.name
                    )));
                }
                if marginals
                    .insert(g.name.clone(), g.marginals.clone())
                    .is_some()
                {
                    return Err(malformed(format!("duplicate sipkit group \"{}\"", g.name)));
                }
                order.push(g.name.clone());
            }
        }
        Ok(GroupPlan { order, marginals })
    }

    /// First pass over SIPs: parse metalogs and stored arrays, record
    /// refs; group membership is resolved in the second pass.
    fn parse_sips(&self, notes: &mut Vec<String>) -> Result<Vec<ParsedSip>, SlurpError> {
        let mut parsed: Vec<ParsedSip> = Vec::new();
        for sip in &self.bundle.sips {
            // Environment first: an environment-specific variant (e.g.
            // lib 09's PsiNormal/RiskNormal StandardNormal) is skipped
            // as environment-specific whatever its function is.
            if let Some(env) = &sip.environment {
                if self.mode.is_strict() {
                    return Err(SlurpError::UnsupportedFunction(format!(
                        "SIP \"{}\" is environment-specific (\"{env}\")",
                        sip.name
                    )));
                }
                notes.push(format!(
                    "skipped SIP \"{}\" (environment-specific \"{env}\")",
                    sip.name
                ));
                continue;
            }
            let is_stored = sip.function == "SIP_Array";
            let is_metalog = sip.function == "Metalog_1_0" || sip.function == "Metalog_2_0";
            if !is_metalog && !is_stored {
                if self.mode.is_strict() {
                    return Err(SlurpError::UnsupportedFunction(format!(
                        "SIP \"{}\" uses function \"{}\"",
                        sip.name, sip.function
                    )));
                }
                notes.push(format!(
                    "skipped SIP \"{}\" (unsupported function \"{}\")",
                    sip.name, sip.function
                ));
                continue;
            }
            if let Some(r) = &sip.rounding
                && r != "none"
            {
                return Err(SlurpError::UnsupportedFunction(format!(
                    "SIP \"{}\" uses rounding \"{r}\" (trial values would differ unrounded)",
                    sip.name
                )));
            }
            let coherence_hex = sip
                .metadata
                .as_ref()
                .and_then(|m| m.get("coherenceId"))
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            if is_metalog {
                let args = obj(&sip.arguments, &format!("SIP \"{}\" arguments", sip.name))?;
                let coeffs = as_array(
                    req(
                        args,
                        "aCoefficients",
                        &format!("SIP \"{}\" arguments", sip.name),
                    )?,
                    "aCoefficients",
                )?
                .iter()
                .map(|v| as_f64(v, "aCoefficients entry"))
                .collect::<Result<Vec<f64>, _>>()?;
                let lower = match args.get("lowerBound") {
                    Some(v) => Some(as_f64(v, "lowerBound")?),
                    None => None,
                };
                let upper = match args.get("upperBound") {
                    Some(v) => Some(as_f64(v, "upperBound")?),
                    None => None,
                };
                let metalog = Metalog::new(coeffs, bounds_from_json(lower, upper))?;
                parsed.push(ParsedSip {
                    name: sip.name.clone(),
                    metalog: Some(metalog),
                    stored_trials: None,
                    ref_source: sip.ref_.source.clone(),
                    ref_name: sip.ref_.name.clone(),
                    ref_layer: sip.ref_.copula_layer.clone(),
                    coherence_hex,
                });
            } else {
                let args = obj(&sip.arguments, &format!("SIP \"{}\" arguments", sip.name))?;
                let kind = as_str(
                    req(args, "type", &format!("SIP \"{}\" arguments", sip.name))?,
                    "SIP_Array type",
                )?;
                if kind != "array" {
                    if self.mode.is_strict() {
                        return Err(SlurpError::UnsupportedFunction(format!(
                            "SIP \"{}\" is an external SIP_Array (type \"{kind}\")",
                            sip.name
                        )));
                    }
                    notes.push(format!(
                        "skipped SIP \"{}\" (external SIP_Array type \"{kind}\")",
                        sip.name
                    ));
                    continue;
                }
                let trials = as_array(
                    req(args, "value", &format!("SIP \"{}\" arguments", sip.name))?,
                    "SIP_Array value",
                )?
                .iter()
                .map(|v| as_f64(v, "SIP_Array value entry"))
                .collect::<Result<Vec<f64>, _>>()?;
                parsed.push(ParsedSip {
                    name: sip.name.clone(),
                    metalog: None,
                    stored_trials: Some(trials),
                    ref_source: sip.ref_.source.clone(),
                    ref_name: sip.ref_.name.clone(),
                    ref_layer: sip.ref_.copula_layer.clone(),
                    coherence_hex,
                });
            }
        }
        Ok(parsed)
    }

    /// Second pass: build groups from the plan (bundle mode) or infer
    /// them (import mode).
    fn build_groups(
        &self,
        plan: &GroupPlan,
        parsed: &[ParsedSip],
        copulas: &HashMap<String, CopulaDef>,
        rngs: &HashMap<String, RngDef>,
        global_vars: &HashMap<String, &Value>,
    ) -> Result<Vec<SlurpGroup>, SlurpError> {
        let mut groups: Vec<SlurpGroup> = Vec::new();
        let mut seen_marginals: HashSet<String> = HashSet::new();
        // Copula groups, in first-appearance order of their SIPs.
        let mut copula_group_names: Vec<String> = Vec::new();
        for p in parsed {
            if p.metalog.is_none() || p.ref_source != "copula" {
                continue;
            }
            if !copula_group_names.contains(&p.ref_name) {
                copula_group_names.push(p.ref_name.clone());
            }
        }
        // In bundle mode the block lists the groups; every copula group in
        // the file must be listed, and every listed group must exist.
        if self.bundle.sipkit.is_some() {
            for name in &copula_group_names {
                if !plan.marginals.contains_key(name) {
                    return Err(malformed(format!(
                        "copula group \"{name}\" is not listed in the sipkit block"
                    )));
                }
            }
        }
        if self.bundle.sipkit.is_some() {
            for gname in &plan.order {
                let marginal_names = plan.marginals.get(gname).unwrap().clone();
                for m in &marginal_names {
                    if !seen_marginals.insert(m.clone()) {
                        return Err(malformed(format!(
                            "SIP \"{m}\" appears in more than one sipkit group"
                        )));
                    }
                }
                groups.push(build_group(
                    gname,
                    &marginal_names,
                    parsed,
                    copulas,
                    rngs,
                    global_vars,
                )?);
            }
            // Every parsed metalog SIP must be in exactly one listed group.
            for p in parsed {
                if p.metalog.is_some() && !seen_marginals.contains(&p.name) {
                    return Err(malformed(format!(
                        "SIP \"{}\" is not listed in any sipkit group",
                        p.name
                    )));
                }
            }
        } else {
            // Import mode: copula groups from copula nodes (name = node
            // name), one singleton group per direct SIP (name = SIP name).
            for cname in &copula_group_names {
                let marginal_names: Vec<String> = parsed
                    .iter()
                    .filter(|p| {
                        p.metalog.is_some() && p.ref_source == "copula" && &p.ref_name == cname
                    })
                    .map(|p| p.name.clone())
                    .collect();
                // Order by layer position.
                let def = copulas.get(cname).unwrap();
                let mut ordered = marginal_names.clone();
                ordered.sort_by_key(|m| {
                    let p = parsed.iter().find(|p| &p.name == m).unwrap();
                    def.layers
                        .iter()
                        .position(|l| Some(l) == p.ref_layer.as_ref())
                        .unwrap_or(usize::MAX)
                });
                for m in &ordered {
                    seen_marginals.insert(m.clone());
                }
                groups.push(build_group(
                    cname,
                    &ordered,
                    parsed,
                    copulas,
                    rngs,
                    global_vars,
                )?);
            }
            for p in parsed {
                if p.metalog.is_some() && p.ref_source == "rng" && !seen_marginals.contains(&p.name)
                {
                    seen_marginals.insert(p.name.clone());
                    groups.push(build_group(
                        &p.name,
                        std::slice::from_ref(&p.name),
                        parsed,
                        copulas,
                        rngs,
                        global_vars,
                    )?);
                }
            }
        }
        Ok(groups)
    }

    fn build_stored_sips(
        &self,
        parsed: &[ParsedSip],
        notes: &mut Vec<String>,
    ) -> Result<Vec<StoredSip>, SlurpError> {
        let mut stored: Vec<StoredSip> = Vec::new();
        for p in parsed {
            let trials = match &p.stored_trials {
                Some(t) => t,
                None => continue,
            };
            let coherence = match &p.coherence_hex {
                Some(hex) => parse_coherence_hex(hex, &p.name)?,
                None => {
                    if self.mode.is_strict() {
                        return Err(malformed(format!(
                            "stored SIP \"{}\" has no persisted coherenceId",
                            p.name
                        )));
                    }
                    notes.push(format!(
                        "minted a fresh stored id for \"{}\" (file carries none)",
                        p.name
                    ));
                    CoherenceId::fresh_stored()?
                }
            };
            stored.push(StoredSip::new(p.name.clone(), trials.clone(), coherence)?);
        }
        Ok(stored)
    }

    /// Verify persisted virtual ids against re-derivation.
    fn verify_virtual_ids(&self, slurp: &Slurp) -> Result<(), SlurpError> {
        for sip in &self.bundle.sips {
            let Some(hex) = sip
                .metadata
                .as_ref()
                .and_then(|m| m.get("coherenceId"))
                .and_then(|v| v.as_str())
            else {
                continue;
            };
            let Some(group) = slurp
                .groups
                .iter()
                .find(|g| g.marginals.iter().any(|m| m.name == sip.name))
            else {
                continue;
            };
            let dim = group
                .marginals
                .iter()
                .position(|m| m.name == sip.name)
                .unwrap();
            let expected =
                coherence_hex(derive_group_marginal_id(group, dim, slurp.first_counter)?);
            if hex != expected {
                return Err(SlurpError::IdMismatch {
                    sip: sip.name.clone(),
                    expected,
                    got: hex.to_string(),
                });
            }
        }
        Ok(())
    }
}

/// Build one group from its marginal names: resolve each marginal's
/// parsed SIP, check its ref (copula or rng), then assemble the group
/// from the copula node or the shared direct seed set.
fn build_group(
    name: &str,
    marginal_names: &[String],
    parsed: &[ParsedSip],
    copulas: &HashMap<String, CopulaDef>,
    rngs: &HashMap<String, RngDef>,
    global_vars: &HashMap<String, &Value>,
) -> Result<SlurpGroup, SlurpError> {
    let mut marginals: Vec<NamedMetalog> = Vec::new();
    let mut copula_node: Option<&str> = None;
    for mname in marginal_names {
        let p = parsed
            .iter()
            .find(|p| &p.name == mname)
            .ok_or_else(|| malformed(format!("group \"{name}\" lists unknown SIP \"{mname}\"")))?;
        let metalog = p.metalog.clone().ok_or_else(|| {
            malformed(format!(
                "group \"{name}\" lists non-Metalog SIP \"{mname}\""
            ))
        })?;
        match p.ref_source.as_str() {
            "copula" => {
                match copula_node {
                    None => copula_node = Some(p.ref_name.as_str()),
                    Some(n) if n != p.ref_name => {
                        return Err(malformed(format!(
                            "group \"{name}\" mixes copulas \"{n}\" and \"{}\"",
                            p.ref_name
                        )));
                    }
                    _ => {}
                }
                if p.ref_layer.is_none() {
                    return Err(malformed(format!(
                        "SIP \"{mname}\" refs copula without a copulaLayer"
                    )));
                }
            }
            "rng" => {
                if copula_node.is_some() {
                    return Err(malformed(format!(
                        "group \"{name}\" mixes copula and rng refs"
                    )));
                }
            }
            other => {
                return Err(malformed(format!(
                    "SIP \"{mname}\" has unknown ref source \"{other}\""
                )));
            }
        }
        marginals.push(NamedMetalog {
            name: mname.clone(),
            metalog,
        });
    }
    match copula_node {
        Some(cname) => {
            let def = copulas
                .get(cname)
                .ok_or_else(|| malformed(format!("SIP refs unknown copula \"{cname}\"")))?;
            if def.rng_names.len() != marginals.len() {
                return Err(malformed(format!(
                    "copula \"{cname}\" has {} dimensions but group \"{name}\" has {} marginals",
                    def.rng_names.len(),
                    marginals.len()
                )));
            }
            // Marginal order is layer order: marginals[i] must ref layers[i].
            for (i, m) in marginals.iter().enumerate() {
                let p = parsed.iter().find(|p| p.name == m.name).unwrap();
                if p.ref_layer.as_deref() != Some(def.layers[i].as_str()) {
                    return Err(malformed(format!(
                        "group \"{name}\": marginal \"{}\" refs layer {:?}, expected \"{}\" (dimension {i})",
                        m.name, p.ref_layer, def.layers[i]
                    )));
                }
            }
            let seeds = shared_seeds(&def.rng_names, rngs)?;
            let matrix = {
                let v = global_vars.get(&def.matrix_var).ok_or_else(|| {
                    malformed(format!(
                        "copula \"{cname}\" references unknown global variable \"{}\"",
                        def.matrix_var
                    ))
                })?;
                sparse_to_dense(v, &format!("global variable \"{}\"", def.matrix_var))?
            };
            if matrix.len() != marginals.len() {
                return Err(malformed(format!(
                    "copula \"{cname}\": matrix is {}x{} but the group has {} marginals",
                    matrix.len(),
                    matrix.len(),
                    marginals.len()
                )));
            }
            SlurpGroup::new(name.to_string(), seeds, Some(matrix), marginals)
        }
        None => {
            // Direct group: every marginal refs its own rng node; the
            // nodes must share (entity, seed3, seed4) with consecutive
            // varIds in marginal order.
            let mut dim_seeds = Vec::with_capacity(marginals.len());
            for m in &marginals {
                let p = parsed.iter().find(|p| p.name == m.name).unwrap();
                dim_seeds.push(rng_seeds(&p.ref_name, rngs)?);
            }
            let seeds = shared_direct_seeds(&dim_seeds, name)?;
            SlurpGroup::new(name.to_string(), seeds, None, marginals)
        }
    }
}

fn parse_hdr_args(
    args: &Value,
    params: &HashMap<String, u32>,
    name: &str,
) -> Result<HdrSeeds, SlurpError> {
    let o = obj(args, &format!("rng \"{name}\" arguments"))?;
    let counter = req(o, "counter", &format!("rng \"{name}\" arguments"))?;
    match counter.as_str() {
        Some("PM_Index") => {}
        Some(other) => {
            return Err(malformed(format!(
                "rng \"{name}\": counter \"{other}\" is not supported (use \"PM_Index\")"
            )));
        }
        None => {
            return Err(malformed(format!(
                "rng \"{name}\": numeric counter is not supported (use \"PM_Index\")"
            )));
        }
    }
    let seed = |field: &str| -> Result<u32, SlurpError> {
        let v = req(o, field, &format!("rng \"{name}\" arguments"))?;
        if let Some(n) = v.as_u64() {
            return u32::try_from(n)
                .map_err(|_| malformed(format!("rng \"{name}\": {field} exceeds u32")));
        }
        let vo = obj(v, &format!("rng \"{name}\" {field}"))?;
        let t = as_str(
            req(vo, "type", &format!("rng \"{name}\" {field}"))?,
            "seed type",
        )?;
        if t != "parameter" {
            return Err(malformed(format!(
                "rng \"{name}\": {field} has unsupported type \"{t}\""
            )));
        }
        let pname = as_str(
            req(vo, "name", &format!("rng \"{name}\" {field}"))?,
            "parameter name",
        )?;
        params
            .get(pname)
            .copied()
            .ok_or_else(|| SlurpError::UnresolvedParameter(pname.to_string()))
    };
    let seeds = HdrSeeds {
        entity: seed("entity")?,
        var_id: seed("varId")?,
        seed3: seed("seed3")?,
        seed4: seed("seed4")?,
    };
    check_seeds(&seeds)?;
    Ok(seeds)
}

fn parse_gaussian_args(args: &Value, name: &str) -> Result<(String, Vec<String>), SlurpError> {
    let o = obj(args, &format!("copula \"{name}\" arguments"))?;
    let cm = obj(
        req(
            o,
            "correlationMatrix",
            &format!("copula \"{name}\" arguments"),
        )?,
        "correlationMatrix",
    )?;
    let t = as_str(
        req(cm, "type", "correlationMatrix")?,
        "correlationMatrix type",
    )?;
    if t != "globalVariables" {
        return Err(malformed(format!(
            "copula \"{name}\": correlationMatrix type must be \"globalVariables\", got \"{t}\""
        )));
    }
    let var = as_str(
        req(cm, "value", "correlationMatrix")?,
        "correlationMatrix value",
    )?
    .to_string();
    let rngs = as_array(
        req(o, "rng", &format!("copula \"{name}\" arguments"))?,
        "copula rng list",
    )?
    .iter()
    .map(|v| as_str(v, "copula rng entry").map(|s| s.to_string()))
    .collect::<Result<Vec<String>, _>>()?;
    if rngs.is_empty() {
        return Err(malformed(format!(
            "copula \"{name}\": rng list must be non-empty"
        )));
    }
    Ok((var, rngs))
}

fn rng_seeds(name: &str, rngs: &HashMap<String, RngDef>) -> Result<HdrSeeds, SlurpError> {
    match rngs.get(name) {
        Some(RngDef::Hdr(s)) => Ok(*s),
        Some(RngDef::Index) => Err(malformed(format!(
            "rng \"{name}\" is an Index rng, not an HDR stream"
        ))),
        None => Err(malformed(format!("unknown rng \"{name}\""))),
    }
}

/// What a shared-seed-set check can find wrong with a dimension.
enum SeedSetMismatch {
    /// No dimensions at all.
    Empty,
    /// A dimension differs in entity/seed3/seed4.
    DifferentSet,
    /// Dimension `index` has a non-consecutive varId.
    NonConsecutive { index: usize, got: u32, want: u32 },
}

/// The one seed set a dimension list shares: same (entity, seed3,
/// seed4) with consecutive varIds in list order.
fn shared_seed_set(seeds: &[HdrSeeds]) -> Result<HdrSeeds, SeedSetMismatch> {
    let Some(first) = seeds.first() else {
        return Err(SeedSetMismatch::Empty);
    };
    for (i, s) in seeds.iter().enumerate() {
        if s.entity != first.entity || s.seed3 != first.seed3 || s.seed4 != first.seed4 {
            return Err(SeedSetMismatch::DifferentSet);
        }
        if s.var_id != first.var_id + i as u32 {
            return Err(SeedSetMismatch::NonConsecutive {
                index: i,
                got: s.var_id,
                want: first.var_id + i as u32,
            });
        }
    }
    Ok(*first)
}

/// The one seed set a copula's dimensions share: same (entity, seed3,
/// seed4) with consecutive varIds in rng-list order.
fn shared_seeds(
    rng_names: &[String],
    rngs: &HashMap<String, RngDef>,
) -> Result<HdrSeeds, SlurpError> {
    let mut seeds = Vec::with_capacity(rng_names.len());
    for name in rng_names {
        seeds.push(rng_seeds(name, rngs)?);
    }
    shared_seed_set(&seeds).map_err(|m| match m {
        SeedSetMismatch::Empty => malformed("copula has no dimensions"),
        SeedSetMismatch::DifferentSet => malformed(
            "copula dimensions do not share one seed set \
             (entity/seed3/seed4 differ)",
        ),
        SeedSetMismatch::NonConsecutive { index, got, want } => malformed(format!(
            "copula dimension {index} (rng \"{}\") has varId {got}, expected {want} (consecutive varIds)",
            rng_names[index]
        )),
    })
}

/// The one seed set a direct group's marginals share: same
/// (entity, seed3, seed4) with consecutive varIds in marginal order.
fn shared_direct_seeds(dim_seeds: &[HdrSeeds], group: &str) -> Result<HdrSeeds, SlurpError> {
    shared_seed_set(dim_seeds).map_err(|m| match m {
        SeedSetMismatch::Empty => {
            malformed(format!("group \"{group}\" has no marginals"))
        }
        SeedSetMismatch::DifferentSet => malformed(format!(
            "group \"{group}\": direct marginals do not share one seed set"
        )),
        SeedSetMismatch::NonConsecutive { index, got, want } => malformed(format!(
            "group \"{group}\": direct marginal {index} has varId {got}, expected {want} (consecutive varIds)"
        )),
    })
}

/// Hex of an id's raw digest bytes. This is the persisted form:
/// `CoherenceId::to_hex()` is a one-way display hash of the same
/// bytes and cannot be inverted, so the bundle stores the bytes
/// themselves (hex-encoded) and restores them with `from_bytes`.
fn coherence_hex(id: CoherenceId) -> String {
    hex_encode(id.as_bytes())
}

fn parse_coherence_hex(hex: &str, sip: &str) -> Result<CoherenceId, SlurpError> {
    let bytes = hex.as_bytes();
    if bytes.len() != 64 || !bytes.iter().all(|b| b.is_ascii_hexdigit()) {
        return Err(malformed(format!(
            "SIP \"{sip}\": coherenceId must be 64 hex characters"
        )));
    }
    let mut out = [0u8; 32];
    for i in 0..32 {
        let hi = (bytes[2 * i] as char).to_digit(16).unwrap();
        let lo = (bytes[2 * i + 1] as char).to_digit(16).unwrap();
        out[i] = ((hi << 4) | lo) as u8;
    }
    // Rebuild from the decoded bytes through the public constructor.
    Ok(CoherenceId::from_bytes(out))
}
