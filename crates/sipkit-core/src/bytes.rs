//! Canonical byte plumbing for coherence identities: little-endian integer
//! and hex helpers.
//!
//! Digests themselves (SHA-256) are computed by `sipkit`; this crate only
//! builds the canonical preimages and decodes their persisted hex form.

use crate::hdr::HdrSeeds;

/// Domain tag for every coherence-identity digest input.
pub const COHERENCE_DOMAIN: &[u8] = b"sipkit-coherence/v1\0";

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
