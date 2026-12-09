//! Hubbard Decision Research HDR 2.0 counter-based PRNG (ProbabilityManagement.org seed standard).
//!
//! Every input is an integer in `[0, MAX_SEED]`. Within that domain every intermediate product
//! is below 2^53, so `u64` arithmetic never overflows and results match the reference
//! spreadsheet bit for bit.
//!
//! The integer half (seeds, validation, the raw 32-bit output) lives in `sipkit-core`; this
//! module re-exports its public types and adds the one real-number step: mapping the 32-bit
//! output to a uniform in (0, 1).

pub use sipkit_core::hdr::{HdrError, HdrSeeds, MAX_SEED};
use sipkit_core::hdr::{Offsets, check_window, hdr_bits};

const TWO_32: f64 = 4_294_967_296.0;

/// Map the raw 32-bit HDR output to a uniform in (0, 1): `(bits + 0.5) / 2^32`.
#[inline]
fn bits_to_uniform(bits: u64) -> f64 {
    (bits as f64 + 0.5) / TWO_32
}

/// HDR 2.0 uniform in (0, 1) for one trial `counter`.
pub fn hdr_uniform(counter: u32, seeds: &HdrSeeds) -> Result<f64, HdrError> {
    Ok(bits_to_uniform(hdr_bits(counter, seeds)?))
}

/// `out[i] = HDR(first_counter + i)`; validates seeds and the last counter once, then runs an
/// unchecked loop. Leaves `out` untouched on error.
pub fn hdr_fill(seeds: &HdrSeeds, first_counter: u32, out: &mut [f64]) -> Result<(), HdrError> {
    check_window(seeds, first_counter, out.len())?;
    let offsets = Offsets::new(seeds);
    for (counter, slot) in (u64::from(first_counter)..).zip(out.iter_mut()) {
        *slot = bits_to_uniform(offsets.bits(counter));
    }
    Ok(())
}
