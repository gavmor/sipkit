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
        let a0 = a.var_id as u64;
        let a1 = a0 + a_dims as u64;
        let b0 = b.var_id as u64;
        let b1 = b0 + b_dims as u64;
        a0 < b1 && b0 < a1
    } else {
        false
    }
}
