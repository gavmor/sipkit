//! Canonical byte plumbing for content hashes and coherence ids: little-endian
//! integer and length-prefixed string builders, hex, and [`ContentHash`].
//!
//! Digests themselves (SHA-256) are computed by `sipkit`; this crate only builds the
//! preimages and holds the resulting bytes.

use std::fmt;

use crate::hdr::HdrSeeds;

/// Domain tag for every content-hash digest input. Distinct from
/// [`COHERENCE_DOMAIN`] by design.
pub const CONTENT_DOMAIN: &[u8] = b"sipkit-content/v1\0";

/// Domain tag for every coherence-identity digest input.
pub const COHERENCE_DOMAIN: &[u8] = b"sipkit-coherence/v1\0";

/// Append a little-endian `u32`.
pub fn push_u32(b: &mut Vec<u8>, v: u32) {
    b.extend_from_slice(&v.to_le_bytes());
}

/// Append a little-endian `u64`.
pub fn push_u64(b: &mut Vec<u8>, v: u64) {
    b.extend_from_slice(&v.to_le_bytes());
}

/// Append a string, length-prefixed (byte length as `u64`).
pub fn push_str(b: &mut Vec<u8>, s: &str) {
    push_u64(b, s.len() as u64);
    b.extend_from_slice(s.as_bytes());
}

/// Hex-encode bytes, two lowercase characters per byte.
pub fn hex_encode(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Decode exactly 64 hex characters (either case) into 32 bytes.
/// `None` if the length is wrong or any character is not a hex digit.
pub fn hex_decode_32(hex: &str) -> Option<[u8; 32]> {
    let bytes = hex.as_bytes();
    if bytes.len() != 64 || !bytes.iter().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let mut out = [0u8; 32];
    for i in 0..32 {
        let hi = (bytes[2 * i] as char).to_digit(16)?;
        let lo = (bytes[2 * i + 1] as char).to_digit(16)?;
        out[i] = ((hi << 4) | lo) as u8;
    }
    Some(out)
}

/// Canonical bytes for a stored-array identity: domain tag, kind, and
/// 16 bytes of system randomness. The id is minted, not derived from the
/// trials — a re-sorted column keeps its id. The random bytes are fixed
/// length, so no length-prefix is needed for unambiguous concatenation.
pub fn canonical_stored_bytes(random: &[u8; 16]) -> Vec<u8> {
    let mut b = Vec::new();
    b.extend_from_slice(COHERENCE_DOMAIN);
    b.extend_from_slice(b"stored\0");
    b.extend_from_slice(random);
    b
}

/// Integer prefix of a virtual SIP's identity bytes: domain tag, kind, HDR
/// seed set, first counter. The copula identity (`none` or the correlation
/// matrix) is appended by the caller.
pub fn canonical_virtual_prefix(seeds: &HdrSeeds, first_counter: u32) -> Vec<u8> {
    let mut b = Vec::new();
    b.extend_from_slice(COHERENCE_DOMAIN);
    b.extend_from_slice(b"virtual\0");
    b.extend_from_slice(&seeds.entity.to_le_bytes());
    b.extend_from_slice(&seeds.var_id.to_le_bytes());
    b.extend_from_slice(&seeds.seed3.to_le_bytes());
    b.extend_from_slice(&seeds.seed4.to_le_bytes());
    b.extend_from_slice(&first_counter.to_le_bytes());
    b
}

/// A deterministic content hash: a SHA-256 digest of canonical bytes.
/// Opaque — compare it, hex-encode it, persist it; do not read meaning
/// into the bytes. See the `sipkit::content_hash` module docs for what a
/// hash does and does not prove.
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
