//! Integer-only checks of the core crate. Expected HDR outputs are the raw 32-bit values
//! recovered from `fixtures/hdr-2.0-seed-standard.json` (`bits = u * 2^32 - 0.5`, exact).

use sipkit_core::bytes::{
    COHERENCE_DOMAIN, ContentHash, canonical_stored_bytes, canonical_virtual_prefix, hex_decode_32,
    hex_encode, push_str, push_u32, push_u64,
};
use sipkit_core::hdr::{
    HdrError, HdrSeeds, MAX_SEED, Offsets, bits_scalar, check_seeds, check_window, dim_seeds,
    hdr_bits,
};
use sipkit_core::seeds::{SeedSetMismatch, seed_sets_overlap, shared_seed_set, var_ranges_overlap};

const SEEDS: HdrSeeds = HdrSeeds {
    entity: 1,
    var_id: 2,
    seed3: 3,
    seed4: 4,
};

#[test]
fn bits_match_seed_standard_fixture() {
    for (counter, bits) in [
        (1, 3_119_511_895),
        (2, 2_691_994_432),
        (3, 3_821_809_889),
        (10_000, 2_388_807_364),
    ] {
        assert_eq!(hdr_bits(counter, &SEEDS), Ok(bits), "counter {counter}");
        assert_eq!(Offsets::new(&SEEDS).bits(u64::from(counter)), bits);
    }
}

#[test]
fn bits_validate_counter_then_seeds() {
    assert_eq!(
        hdr_bits(MAX_SEED + 1, &SEEDS),
        Err(HdrError::SeedOutOfRange {
            name: "counter",
            value: u64::from(MAX_SEED) + 1
        })
    );
    let bad = HdrSeeds {
        seed3: MAX_SEED + 1,
        ..SEEDS
    };
    assert_eq!(
        check_seeds(&bad),
        Err(HdrError::SeedOutOfRange {
            name: "seed3",
            value: u64::from(MAX_SEED) + 1
        })
    );
    assert_eq!(hdr_bits(1, &bad), check_seeds(&bad).map(|()| 0));
}

#[test]
fn window_checks_first_and_last_counter() {
    assert_eq!(check_window(&SEEDS, MAX_SEED, 1), Ok(()));
    assert_eq!(check_window(&SEEDS, MAX_SEED, 0), Ok(()));
    assert_eq!(check_window(&SEEDS, 1, 10), Ok(()));
    assert_eq!(
        check_window(&SEEDS, MAX_SEED, 2),
        Err(HdrError::SeedOutOfRange {
            name: "counter",
            value: u64::from(MAX_SEED) + 1
        })
    );
    assert_eq!(
        check_window(&SEEDS, MAX_SEED + 1, 0),
        Err(HdrError::SeedOutOfRange {
            name: "counter",
            value: u64::from(MAX_SEED) + 1
        })
    );
}

#[test]
fn dim_seeds_steps_var_id_and_checks_overflow() {
    assert_eq!(dim_seeds(&SEEDS, 5), Ok(HdrSeeds { var_id: 7, ..SEEDS }));
    let top = HdrSeeds {
        var_id: u32::MAX,
        ..SEEDS
    };
    assert_eq!(
        dim_seeds(&top, 1),
        Err(HdrError::SeedOutOfRange {
            name: "var_id",
            value: u64::from(u32::MAX) + 1
        })
    );
}

#[test]
fn shared_seed_set_cases() {
    let dim = |i: u32| HdrSeeds {
        var_id: 10 + i,
        ..SEEDS
    };
    assert!(matches!(
        shared_seed_set(&[dim(0), dim(1), dim(2)]),
        Ok(s) if s == dim(0)
    ));
    assert!(matches!(shared_seed_set(&[]), Err(SeedSetMismatch::Empty)));
    let other = HdrSeeds {
        entity: 9,
        ..dim(1)
    };
    assert!(matches!(
        shared_seed_set(&[dim(0), other]),
        Err(SeedSetMismatch::DifferentSet)
    ));
    assert!(matches!(
        shared_seed_set(&[dim(0), dim(2)]),
        Err(SeedSetMismatch::NonConsecutive {
            index: 1,
            got: 12,
            want: 11
        })
    ));
}

#[test]
fn seed_set_overlap_is_half_open_and_needs_equal_other_seeds() {
    let at = |var_id: u32| HdrSeeds { var_id, ..SEEDS };
    assert!(seed_sets_overlap(&at(0), 3, &at(2), 1));
    assert!(!seed_sets_overlap(&at(0), 3, &at(3), 1));
    assert!(!seed_sets_overlap(&at(3), 1, &at(0), 3));
    let other = HdrSeeds { seed4: 5, ..at(0) };
    assert!(!seed_sets_overlap(&at(0), 3, &other, 3));
}

#[test]
fn var_ranges_overlap_matches_the_spec_on_nonempty_ranges() {
    // `anneal/var_ranges_overlap/`: for non-empty ranges whose ends do not wrap, the answer
    // is "some value lies in both half-open ranges". Checked exhaustively on a small grid.
    for a0 in 0..6u32 {
        for al in 1..5u64 {
            for b0 in 0..6u32 {
                for bl in 1..5u64 {
                    let shared = (0..12u64).any(|v| {
                        (u64::from(a0)..u64::from(a0) + al).contains(&v)
                            && (u64::from(b0)..u64::from(b0) + bl).contains(&v)
                    });
                    assert_eq!(
                        var_ranges_overlap(a0, al, b0, bl),
                        shared,
                        "{a0}+{al} {b0}+{bl}"
                    );
                }
            }
        }
    }
}

#[test]
fn bits_scalar_is_the_offsets_step_and_stays_below_two_pow_32() {
    // Offsets for SEEDS = (entity 1, var_id 2, seed3 3, seed4 4).
    let o1 = 2 * 1_800_451 + 2_000_371 + 3 * 1_796_777 + 4 * 2_299_603;
    let o2 = 2 * 2_399_993 + 2_100_869 + 3 * 1_918_303 + 4 * 1_624_729;
    for counter in [1, 2, 3, 10_000, u64::from(MAX_SEED)] {
        let bits = Offsets::new(&SEEDS).bits(counter);
        assert_eq!(bits_scalar(o1, o2, counter), bits);
        assert!(bits < 1 << 32);
    }
}

#[test]
fn byte_builders_are_little_endian_and_length_prefixed() {
    let mut b = Vec::new();
    push_u32(&mut b, 0x0403_0201);
    push_u64(&mut b, 1);
    push_str(&mut b, "ab");
    assert_eq!(
        b,
        [
            1, 2, 3, 4, 1, 0, 0, 0, 0, 0, 0, 0, 2, 0, 0, 0, 0, 0, 0, 0, b'a', b'b'
        ]
    );
}

#[test]
fn canonical_prefixes_are_domain_tagged() {
    let v = canonical_virtual_prefix(&SEEDS, 7);
    let mut want = COHERENCE_DOMAIN.to_vec();
    want.extend_from_slice(b"virtual\0");
    for x in [1u32, 2, 3, 4, 7] {
        want.extend_from_slice(&x.to_le_bytes());
    }
    assert_eq!(v, want);

    let s = canonical_stored_bytes(&[9; 16]);
    let mut want = COHERENCE_DOMAIN.to_vec();
    want.extend_from_slice(b"stored\0");
    want.extend_from_slice(&[9; 16]);
    assert_eq!(s, want);
}

#[test]
fn hex_round_trips_and_rejects_bad_input() {
    let mut raw = [0u8; 32];
    for (i, b) in raw.iter_mut().enumerate() {
        *b = (i as u8).wrapping_mul(37).wrapping_add(11);
    }
    let hex = hex_encode(&raw);
    assert_eq!(hex.len(), 64);
    assert_eq!(hex_decode_32(&hex), Some(raw));
    assert_eq!(hex_decode_32(&hex.to_uppercase()), Some(raw));
    assert_eq!(hex_decode_32(&hex[..63]), None);
    assert_eq!(hex_decode_32(&format!("{}g", &hex[..63])), None);
    assert_eq!(ContentHash::from_bytes(raw).to_hex(), hex);
    assert_eq!(format!("{}", ContentHash::from_bytes(raw)), hex);
}
