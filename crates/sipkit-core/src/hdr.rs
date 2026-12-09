//! Hubbard Decision Research HDR 2.0 counter-based PRNG (ProbabilityManagement.org seed standard),
//! integer half.
//!
//! Every input is an integer in `[0, MAX_SEED]`. Within that domain every intermediate product
//! is below 2^53, so `u64` arithmetic never overflows and results match the reference
//! spreadsheet bit for bit. This module stops at the raw 32-bit output ([`Offsets::bits`]);
//! turning it into a uniform in (0, 1) is the caller's job.

use std::fmt;

/// Largest admissible counter or seed value (8 decimal digits).
pub const MAX_SEED: u32 = 99_999_999;

/// Seeds identifying an independent HDR stream. `seed3`/`seed4` default to 0.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct HdrSeeds {
    pub entity: u32,
    pub var_id: u32,
    pub seed3: u32,
    pub seed4: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HdrError {
    /// `name` is the offending input (`counter`, `entity`, `var_id`, `seed3`, `seed4`).
    SeedOutOfRange { name: &'static str, value: u64 },
}

impl fmt::Display for HdrError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::SeedOutOfRange { name, value } => {
                write!(f, "HDR {name} = {value} is outside [0, {MAX_SEED}]")
            }
        }
    }
}

impl std::error::Error for HdrError {}

const K: u64 = 999_999_999_999_989;

fn check(name: &'static str, value: u64) -> Result<(), HdrError> {
    if value > u64::from(MAX_SEED) {
        Err(HdrError::SeedOutOfRange { name, value })
    } else {
        Ok(())
    }
}

pub fn check_seeds(seeds: &HdrSeeds) -> Result<(), HdrError> {
    check("entity", seeds.entity.into())?;
    check("var_id", seeds.var_id.into())?;
    check("seed3", seeds.seed3.into())?;
    check("seed4", seeds.seed4.into())
}

/// Stream-constant parts of the two linear combinations, hoisted out of per-trial work.
#[derive(Clone, Copy)]
pub struct Offsets {
    o1: u64,
    o2: u64,
}

impl Offsets {
    /// Requires seeds already validated by [`check_seeds`].
    pub fn new(s: &HdrSeeds) -> Self {
        let (v, e, s3, s4) = (
            u64::from(s.var_id),
            u64::from(s.entity),
            u64::from(s.seed3),
            u64::from(s.seed4),
        );
        Self {
            o1: v * 1_800_451 + e * 2_000_371 + s3 * 1_796_777 + s4 * 2_299_603,
            o2: v * 2_399_993 + e * 2_100_869 + s3 * 1_918_303 + s4 * 1_624_729,
        }
    }

    /// The raw 32-bit HDR output for one trial, in `[0, 2^32)`.
    ///
    /// Requires `counter <= MAX_SEED` and offsets built from in-range seeds.
    #[inline]
    pub fn bits(self, counter: u64) -> u64 {
        bits_scalar(self.o1, self.o2, counter)
    }
}

/// [`Offsets::bits`] over plain scalars: Anneal's default (scalar) MIR profile
/// admits this signature but not the `Offsets` struct receiver, so the
/// machine-checked spec in `anneal/bits_scalar/` targets this function.
#[inline]
pub fn bits_scalar(o1: u64, o2: u64, counter: u64) -> u64 {
    let x1 = (counter * 2_499_997 + o1) % 7_450_589;
    let t1 = ((K % (x1 * 4_658 + 7_450_581)) * 383) % 99_991;
    let x2 = (counter * 2_246_527 + o2) % 7_450_987;
    let t2 = ((K % (x2 * 7_580 + 7_560_584)) * 17_669) % 7_440_893;
    ((t1 * 7_440_893 + t2) * 1_343) % (1 << 32)
}

/// Raw 32-bit HDR output for one trial `counter`, after validating the counter and seeds.
pub fn hdr_bits(counter: u32, seeds: &HdrSeeds) -> Result<u64, HdrError> {
    check("counter", counter.into())?;
    check_seeds(seeds)?;
    Ok(Offsets::new(seeds).bits(counter.into()))
}

/// Validates seeds and every counter in `first_counter .. first_counter + len` once, so a
/// caller can run an unchecked loop over [`Offsets::bits`] afterwards.
pub fn check_window(seeds: &HdrSeeds, first_counter: u32, len: usize) -> Result<(), HdrError> {
    check_seeds(seeds)?;
    check("counter", first_counter.into())?;
    if let Some(span) = len.checked_sub(1) {
        check(
            "counter",
            u64::from(first_counter).saturating_add(span as u64),
        )?;
    }
    Ok(())
}

/// Seeds for dimension `i` of a multi-dimensional draw: `var_id + i`, everything else shared.
pub fn dim_seeds(seeds: &HdrSeeds, i: usize) -> Result<HdrSeeds, HdrError> {
    Ok(HdrSeeds {
        var_id: seeds
            .var_id
            .checked_add(i as u32)
            .ok_or(HdrError::SeedOutOfRange {
                name: "var_id",
                value: u64::from(seeds.var_id) + i as u64,
            })?,
        ..*seeds
    })
}
