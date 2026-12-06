//! Content hash for SIPs and SLURP versions: integrity, not coherence (#15).
//!
//! A [`ContentHash`] is a SHA-256 digest of canonical bytes, computed with
//! the `sha2` crate — an established hash implementation, never a
//! hand-rolled one. Two hashes answer one question: is this copy
//! byte-for-byte what was published?
//!
//! ## What is hashed
//!
//! * A SIP ([`crate::sip::Sip::content_hash`]): the trials, in trial
//!   order, serialized exactly (`to_bits`, no decimal rounding drift).
//!   The hash covers the trials only — not the coherence id. Two SIPs
//!   with identical trials hash identically even if they were constructed
//!   under different coherence ids; the id is a claim about the set, not
//!   content. Reordering trials changes the hash: the order *is* the
//!   content.
//! * A Slurp bundle ([`crate::slurp::Slurp::content_hash`]): a manifest
//!   hash — the bundle name, version, trial count, and first counter,
//!   then, in order, each group's parameters (name, HDR seed set,
//!   correlation matrix or "none", and each marginal's name, Metalog
//!   coefficients, and bounds) and each stored SIP (name, the
//!   content hash of its trials, and its persisted coherence id). The
//!   manifest hashes the virtual library's *parameters*, not drawn
//!   trials: the draw is deterministic in the parameters, so the
//!   parameters are the content. Provenance is deliberately excluded:
//!   re-recording where a copy was retrieved from does not change its
//!   content.
//!
//! ## Canonicalization (#15's rule, shared with #12's coherence ids)
//!
//! The domain tag is `sipkit-content/v1` (distinct from the coherence
//! domain `sipkit-coherence/v1`, so a content hash can never be confused
//! with a coherence id's preimage). Floats enter as exact `to_bits`
//! (little-endian); integers as little-endian; variable-length parts
//! (strings, trial lists, coefficient lists, matrices) are
//! length-prefixed so distinct inputs cannot collide by concatenation.
//! Nothing platform-dependent enters the bytes — no `HashMap` iteration
//! order, no pointer or padding bytes — so the same input hashes the
//! same on every platform. The digest is fixture-pinned in the tests.
//!
//! ## Explicit limit — read this before using a hash as evidence
//!
//! A hash shows a copy is **unmodified**. It does NOT show row
//! alignment, "same run", or that the original was coherent. A
//! re-sorted column has a different hash (the order changed), but a
//! copy whose rows were never aligned in the first place hashes just
//! as happily. A legitimately re-seeded copy has a different hash and
//! is a new version, not tampering. Do not name or document a hash as
//! a coherence check: the coherence identity (#12) and rank
//! correlation (#16) are the diagnostics for that, not the hash.
//!
//! The jug stories driving this are gavmor/jug#96 (itemized integrity
//! check: hash match is one item) and jug#103 (stamp results with
//! SLURP name, version, and hash).

use std::fmt;

use sha2::{Digest, Sha256};

use crate::metalog::{Metalog, MetalogBounds};
use crate::sip::hex_encode;

/// Domain tag for every content-hash digest input. Distinct from the
/// coherence domain in `sip.rs` by design.
pub(crate) const DOMAIN: &[u8] = b"sipkit-content/v1\0";

/// Append a little-endian `u32`.
pub(crate) fn push_u32(b: &mut Vec<u8>, v: u32) {
    b.extend_from_slice(&v.to_le_bytes());
}

/// Append a little-endian `u64`.
pub(crate) fn push_u64(b: &mut Vec<u8>, v: u64) {
    b.extend_from_slice(&v.to_le_bytes());
}

/// Append a float exactly, as `to_bits` — no decimal rounding drift.
/// Note `to_bits` distinguishes `0.0` from `-0.0`, as it must: they
/// are different bit patterns, so they hash differently.
pub(crate) fn push_f64(b: &mut Vec<u8>, v: f64) {
    b.extend_from_slice(&v.to_bits().to_le_bytes());
}

/// Append a string, length-prefixed (byte length as `u64`).
pub(crate) fn push_str(b: &mut Vec<u8>, s: &str) {
    push_u64(b, s.len() as u64);
    b.extend_from_slice(s.as_bytes());
}

/// Append a Metalog: coefficient count, each coefficient exactly, then
/// the bounds as a tag plus its bound values.
pub(crate) fn push_metalog(b: &mut Vec<u8>, m: &Metalog) {
    push_u64(b, m.coefficients().len() as u64);
    for &a in m.coefficients() {
        push_f64(b, a);
    }
    match m.bounds() {
        MetalogBounds::Unbounded => b.extend_from_slice(b"unbounded\0"),
        MetalogBounds::Lower(v) => {
            b.extend_from_slice(b"lower\0");
            push_f64(b, *v);
        }
        MetalogBounds::Upper(v) => {
            b.extend_from_slice(b"upper\0");
            push_f64(b, *v);
        }
        MetalogBounds::Bounded { lower, upper } => {
            b.extend_from_slice(b"bounded\0");
            push_f64(b, *lower);
            push_f64(b, *upper);
        }
    }
}

/// Append a correlation matrix: `"none"` for independent draws, else
/// `"gauss"` plus dimensions and each entry exactly.
pub(crate) fn push_correlation(b: &mut Vec<u8>, correlation: Option<&[Vec<f64>]>) {
    match correlation {
        None => b.extend_from_slice(b"none\0"),
        Some(matrix) => {
            b.extend_from_slice(b"gauss\0");
            push_u64(b, matrix.len() as u64);
            for row in matrix {
                push_u64(b, row.len() as u64);
                for &v in row {
                    push_f64(b, v);
                }
            }
        }
    }
}

/// Canonical bytes for a SIP's trials: domain tag, kind, trial count,
/// each trial exactly, in trial order.
fn canonical_trial_bytes(trials: &[f64]) -> Vec<u8> {
    let mut b = Vec::new();
    b.extend_from_slice(DOMAIN);
    b.extend_from_slice(b"sip\0");
    push_u64(&mut b, trials.len() as u64);
    for &t in trials {
        push_f64(&mut b, t);
    }
    b
}

/// SHA-256 digest of canonical bytes, as a [`ContentHash`].
pub(crate) fn digest(bytes: &[u8]) -> ContentHash {
    ContentHash(Sha256::digest(bytes).into())
}

/// Content hash of a trial array: the primitive behind
/// [`crate::sip::Sip::content_hash`] and the stored-SIP entries of a
/// Slurp manifest. Deterministic and platform-independent by
/// construction (see the module docs).
pub fn hash_trials(trials: &[f64]) -> ContentHash {
    digest(&canonical_trial_bytes(trials))
}

/// A deterministic content hash: a SHA-256 digest of canonical bytes.
/// Opaque — compare it, hex-encode it, persist it; do not read meaning
/// into the bytes. See the module docs for what a hash does and does
/// not prove.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ContentHash([u8; 32]);

impl ContentHash {
    /// Raw digest bytes.
    pub fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }

    /// Rebuild from raw digest bytes (e.g. a hex hash persisted in a
    /// bundle or a result stamp). No validation is possible: the bytes
    /// are an opaque digest.
    pub fn from_bytes(bytes: [u8; 32]) -> Self {
        Self(bytes)
    }

    /// Lowercase hex of the digest.
    pub fn to_hex(&self) -> String {
        hex_encode(&self.0)
    }
}

impl fmt::Debug for ContentHash {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "ContentHash({})", self.to_hex())
    }
}

impl fmt::Display for ContentHash {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_hex())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hdr::HdrSeeds;
    use crate::metalog::MetalogBounds;
    use crate::sip::{CoherenceId, Sip};
    use crate::slurp::{NamedMetalog, Provenance, Slurp, SlurpGroup, StoredSip};

    /// A small bundle for the manifest tests: one 2-marginal group and
    /// one stored SIP. The stored id is fixed (not freshly minted) so
    /// the manifest hash is deterministic across runs.
    fn fixture_slurp() -> Slurp {
        let group = SlurpGroup::new(
            "sudan".to_string(),
            HdrSeeds {
                entity: 1956,
                var_id: 1,
                seed3: 0,
                seed4: 0,
            },
            Some(vec![vec![1.0, 0.5], vec![0.5, 1.0]]),
            vec![
                NamedMetalog {
                    name: "need".to_string(),
                    metalog: Metalog::new(vec![20.0f64.ln(), 0.5], MetalogBounds::Lower(0.0))
                        .unwrap(),
                },
                NamedMetalog {
                    name: "deaths".to_string(),
                    metalog: Metalog::new(vec![10.0f64.ln(), 0.8], MetalogBounds::Lower(0.0))
                        .unwrap(),
                },
            ],
        )
        .unwrap();
        let stored = StoredSip::new(
            "stored_need".to_string(),
            vec![1.0, 2.0, 3.0, 4.0, 5.0],
            CoherenceId::from_bytes([0x42; 32]),
        )
        .unwrap();
        Slurp::new(
            "test".to_string(),
            "v1".to_string(),
            Provenance {
                source: "test".to_string(),
                retrieved: "2026-12-06".to_string(),
                method: "unit test".to_string(),
            },
            10_000,
            1,
            vec![group],
            vec![stored],
        )
        .unwrap()
    }

    #[test]
    fn sip_hash_is_fixture_pinned() {
        // Pinned digest for [1.0, -2.5, 3.0]: the acceptance criterion
        // that identical SIPs hash identically across runs and
        // platforms. If the canonicalization ever changes, this pin
        // fails loudly instead of silently redefining every hash.
        let sip = Sip::new(vec![1.0, -2.5, 3.0], CoherenceId::from_bytes([0x42; 32])).unwrap();
        assert_eq!(
            sip.content_hash().to_hex(),
            "ca966e8db45e47566ebe58142ca8e5298427c4ad312443a465d7351c41e27a85"
        );
    }

    #[test]
    fn slurp_hash_is_fixture_pinned() {
        assert_eq!(
            fixture_slurp().content_hash().to_hex(),
            "4424e6694d6ff55175b4ccb7d5ee43b37f9610b6c4c73843f3a18245b5872b9e"
        );
    }

    #[test]
    fn same_trials_same_hash_regardless_of_id() {
        let a = Sip::new(vec![1.0, 2.0, 3.0], CoherenceId::from_bytes([0x01; 32])).unwrap();
        let b = Sip::new(vec![1.0, 2.0, 3.0], CoherenceId::from_bytes([0x02; 32])).unwrap();
        assert_eq!(a.content_hash(), b.content_hash());
        // And the free function agrees with the method.
        assert_eq!(hash_trials(&[1.0, 2.0, 3.0]), a.content_hash());
    }

    /// Acceptance criteria (#15): changing one trial, or reordering
    /// trials, changes the hash.
    #[test]
    fn one_trial_or_reorder_changes_hash() {
        let base = Sip::new(vec![1.0, 2.0, 3.0], CoherenceId::from_bytes([0x42; 32])).unwrap();
        let changed = Sip::new(vec![1.0, 2.0, 3.5], CoherenceId::from_bytes([0x42; 32])).unwrap();
        assert_ne!(base.content_hash(), changed.content_hash());
        let reordered = Sip::new(vec![3.0, 2.0, 1.0], CoherenceId::from_bytes([0x42; 32])).unwrap();
        assert_ne!(base.content_hash(), reordered.content_hash());
    }

    /// Exact float serialization: 0.0 and -0.0 are different bit
    /// patterns, so they hash differently — a decimal rendering would
    /// have collapsed them.
    #[test]
    fn zero_and_negative_zero_hash_differently() {
        let pos = Sip::new(vec![0.0], CoherenceId::from_bytes([0x42; 32])).unwrap();
        let neg = Sip::new(vec![-0.0], CoherenceId::from_bytes([0x42; 32])).unwrap();
        assert_ne!(pos.content_hash(), neg.content_hash());
    }

    /// Acceptance criterion (#15): changing a seed changes the hash of
    /// the virtual library. So do a changed coefficient, a changed
    /// version, and a changed stored trial; changing provenance does
    /// not (it is retrieval metadata, not content — see module docs).
    #[test]
    fn slurp_hash_tracks_parameters_not_provenance() {
        let base = fixture_slurp();
        let base_hash = base.content_hash();

        let mut reseeded = base.clone();
        reseeded.groups[0].seeds.entity = 1957;
        assert_ne!(reseeded.content_hash(), base_hash);

        let mut refit = base.clone();
        refit.groups[0].marginals[0].metalog =
            Metalog::new(vec![21.0f64.ln(), 0.5], MetalogBounds::Lower(0.0)).unwrap();
        assert_ne!(refit.content_hash(), base_hash);

        let mut bumped = base.clone();
        bumped.version = "v2".to_string();
        assert_ne!(bumped.content_hash(), base_hash);

        let mut retried = base.clone();
        retried.stored[0].trials[0] = 9.0;
        assert_ne!(retried.content_hash(), base_hash);

        let mut reprovenanced = base.clone();
        reprovenanced.provenance.source = "elsewhere".to_string();
        assert_eq!(reprovenanced.content_hash(), base_hash);
    }

    /// Acceptance criterion (#15): the hash of the same virtual
    /// library is stable under save/load round trip (#14).
    #[test]
    fn slurp_hash_stable_under_save_load() {
        let original = fixture_slurp();
        let json = original.to_json().unwrap();
        let reloaded = Slurp::from_json(&json).unwrap();
        assert_eq!(reloaded, original);
        assert_eq!(reloaded.content_hash(), original.content_hash());
    }

    #[test]
    fn content_hash_hex_round_trips() {
        let hash = hash_trials(&[1.0, 2.0, 3.0]);
        assert_eq!(hash.to_hex().len(), 64);
        assert_eq!(format!("{hash}"), hash.to_hex());
    }
}
