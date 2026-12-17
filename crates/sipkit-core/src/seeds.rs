//! Seed-set predicates for HDR streams.

use crate::hdr::HdrSeeds;

/// What a shared-seed-set check can find wrong with a dimension.
pub enum SeedSetMismatch {
    /// No dimensions at all.
    Empty,
    /// A dimension differs in entity/seed3/seed4.
    DifferentSet,
    /// Dimension `index` has a non-consecutive varId.
    NonConsecutive { index: usize, got: u32, want: u32 },
}

/// The one seed set a dimension list shares: same (entity, seed3,
/// seed4) with consecutive varIds in list order.
pub fn shared_seed_set(seeds: &[HdrSeeds]) -> Result<HdrSeeds, SeedSetMismatch> {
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

/// Whether two groups draw identical uniforms: same (entity, seed3, seed4)
/// with overlapping var_id ranges `[var_id, var_id + dims)`.
pub fn seed_sets_overlap(a: &HdrSeeds, a_dims: usize, b: &HdrSeeds, b_dims: usize) -> bool {
    if a.entity == b.entity && a.seed3 == b.seed3 && a.seed4 == b.seed4 {
        var_ranges_overlap(a.var_id, a_dims as u64, b.var_id, b_dims as u64)
    } else {
        false
    }
}

/// Whether `[a_start, a_start + a_len)` and `[b_start, b_start + b_len)` share a value.
/// Empty ranges share no value.
///
/// Plain scalars so Anneal's default MIR profile admits it (the struct/reference
/// signature of [`seed_sets_overlap`] needs the experimental one); the spec in
/// `anneal/var_ranges_overlap/` is machine-checked against this function. The end
/// points are computed in `u64` and are exact while `start + len < 2^64`.
#[inline]
pub fn var_ranges_overlap(a_start: u32, a_len: u64, b_start: u32, b_len: u64) -> bool {
    let a0 = a_start as u64;
    let a1 = a0 + a_len;
    let b0 = b_start as u64;
    let b1 = b0 + b_len;
    // Keep both guards evaluated before combining them so every short-circuit
    // path has the same live locals, which the Anneal proof requires.
    let nonempty = a0 < a1 && b0 < b1;
    let overlap = a0 < b1 && b0 < a1;
    nonempty && overlap
}
