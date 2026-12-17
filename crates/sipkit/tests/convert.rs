//! Acceptance tests for issue #23 (stored-array Slurp to virtual
//! Slurp as a new version, with before/after comparison).

use sipkit::convert::{
    ConversionError, ConversionOptions, LOSSY_NOTE, bump_version, convert_to_virtual,
};
use sipkit::copula::GaussianCopula;
use sipkit::hdr::HdrSeeds;
use sipkit::metalog::{Metalog, MetalogBounds};
use sipkit::rank::RankError;
use sipkit::sip::{CoherenceId, Sip};
use sipkit::slurp::{Provenance, Slurp, SlurpError, SlurpGroup, StoredSip};
use std::path::Path;

fn prov() -> Provenance {
    Provenance {
        source: "test".to_string(),
        retrieved: "2026-12-07".to_string(),
        method: "unit test".to_string(),
    }
}

fn seeds(var_id: u32) -> HdrSeeds {
    HdrSeeds {
        entity: 1956,
        var_id,
        seed3: 0,
        seed4: 0,
    }
}

/// Lower(0) metalog in the treemap's shape: positive counts, three
/// terms.
fn count_metalog(a0: f64) -> Metalog {
    Metalog::new(vec![a0, 0.2, 0.05], MetalogBounds::Lower(0.0)).unwrap()
}

/// Two stored SIPs drawn from a known Gaussian copula (rho 0.5, one
/// seed set, 10k trials), sharing one freshly minted stored id — the
/// stored-array shape a conversion starts from.
fn stored_pair() -> Vec<StoredSip> {
    let copula = GaussianCopula::new(
        vec![vec![1.0, 0.5], vec![0.5, 1.0]],
        vec![count_metalog(3.4), count_metalog(10.8)],
    )
    .unwrap();
    let id = CoherenceId::fresh_stored().unwrap();
    ["need", "deaths"]
        .iter()
        .enumerate()
        .map(|(dim, name)| {
            let sip = Sip::draw_copula(&copula, dim, &seeds(1), 1, 10_000).unwrap();
            StoredSip::new(name.to_string(), sip.trials().to_vec(), id).unwrap()
        })
        .collect()
}

fn stored_slurp(stored: Vec<StoredSip>) -> Slurp {
    Slurp::new(
        "test-bundle".to_string(),
        "1".to_string(),
        prov(),
        10_000,
        1,
        vec![],
        stored,
    )
    .unwrap()
}

fn options() -> ConversionOptions {
    ConversionOptions {
        seeds: seeds(10),
        terms: 3,
        bounds: MetalogBounds::Lower(0.0),
        group_name: "converted".to_string(),
    }
}

fn rel_diff(a: f64, b: f64) -> f64 {
    (a - b).abs() / b.abs()
}

#[test]
fn stored_pair_converts_to_virtual_with_comparison() {
    let source = stored_slurp(stored_pair());
    let conversion = convert_to_virtual(&source, options()).unwrap();
    let converted = &conversion.slurp;

    // New version, same name; the original is untouched (checked in
    // the next test too, here the version strings).
    assert_eq!(converted.name, "test-bundle");
    assert_eq!(converted.version, "2");
    assert_eq!(source.version, "1");

    // Fully virtual now: no stored SIPs, one new copula group.
    assert!(converted.stored.is_empty());
    assert_eq!(converted.groups.len(), 1);
    let group = &converted.groups[0];
    assert_eq!(group.name, "converted");
    assert_eq!(group.marginals.len(), 2);
    assert!(group.correlation.is_some());
    assert_eq!(converted.trials, 10_000);

    // The comparison: fitted P10/P50/P90 close to the stored ones
    // (the fit smooths; 5% relative is far outside the sampling
    // noise at n = 10,000 and far inside any modelling signal).
    assert_eq!(conversion.report.per_sip.len(), 2);
    for row in &conversion.report.per_sip {
        for (stored, virt) in [
            (row.stored_p10, row.virtual_p10),
            (row.stored_p50, row.virtual_p50),
            (row.stored_p90, row.virtual_p90),
        ] {
            assert!(
                rel_diff(stored, virt) <= 0.05,
                "{}: stored {stored} vs virtual {virt}",
                row.name
            );
        }
        assert!(
            row.virtual_p10 < row.virtual_p50 && row.virtual_p50 < row.virtual_p90,
            "{}: virtual quantiles out of order",
            row.name
        );
    }

    // Rank correlation before and after: both near the implied
    // 0.4826 for rho 0.5, and near each other (tolerance ±0.05 is
    // ~5 SE at n = 10,000).
    let before = conversion.report.spearman_before[0][1];
    let after = conversion.report.spearman_after[0][1];
    assert!((before - 0.4826).abs() <= 0.05, "Spearman before {before}");
    assert!((after - 0.4826).abs() <= 0.05, "Spearman after {after}");
    assert!(
        (after - before).abs() <= 0.05,
        "Spearman moved {before} -> {after}"
    );

    // The lossiness statement is data in the report, and the
    // report's Display leads with it.
    assert_eq!(conversion.report.lossiness, LOSSY_NOTE);
    assert!(conversion.report.lossiness.contains("Lossy"));
    assert!(conversion.report.lossiness.contains("non-Gaussian"));
    let printed = conversion.report.to_string();
    assert!(
        printed.starts_with(LOSSY_NOTE),
        "Display must lead with the lossiness note"
    );
    assert!(printed.contains("need"));
    assert!(printed.contains("deaths"));
}

#[test]
fn original_is_untouched() {
    let source = stored_slurp(stored_pair());
    let before = source.to_json().unwrap();
    let _ = convert_to_virtual(&source, options()).unwrap();
    assert_eq!(source.to_json().unwrap(), before);
    assert_eq!(source.version, "1");
    assert_eq!(source.stored.len(), 2);
}

#[test]
fn converted_bundle_round_trips_and_draws_deterministically() {
    let source = stored_slurp(stored_pair());
    let conversion = convert_to_virtual(&source, options()).unwrap();
    let json = conversion.slurp.to_json().unwrap();
    let reloaded = Slurp::from_json(&json).unwrap();
    assert_eq!(reloaded, conversion.slurp);
    let a = conversion.slurp.draw().unwrap();
    let b = reloaded.draw().unwrap();
    assert_eq!(a.len(), b.len());
    for (x, y) in a.iter().zip(b.iter()) {
        assert_eq!(x.name, y.name);
        assert_eq!(x.sip.trials().len(), 10_000);
        for (t, u) in x.sip.trials().iter().zip(y.sip.trials().iter()) {
            assert_eq!(t.to_bits(), u.to_bits());
        }
    }
}

#[test]
fn single_stored_sip_becomes_direct_group() {
    // One logistic (unbounded) SIP: no copula to calibrate.
    let copula = GaussianCopula::new(
        vec![vec![1.0]],
        vec![Metalog::new(vec![0.0, 1.0], MetalogBounds::Unbounded).unwrap()],
    )
    .unwrap();
    let sip = Sip::draw_copula(&copula, 0, &seeds(1), 1, 10_000).unwrap();
    let stored = StoredSip::new(
        "solo".to_string(),
        sip.trials().to_vec(),
        CoherenceId::fresh_stored().unwrap(),
    )
    .unwrap();
    let source = stored_slurp(vec![stored]);
    let conversion = convert_to_virtual(
        &source,
        ConversionOptions {
            bounds: MetalogBounds::Unbounded,
            ..options()
        },
    )
    .unwrap();
    assert_eq!(conversion.slurp.groups.len(), 1);
    assert!(conversion.slurp.groups[0].correlation.is_none());
    assert_eq!(conversion.report.spearman_before, vec![vec![1.0]]);
    assert_eq!(conversion.report.spearman_after, vec![vec![1.0]]);
}

#[test]
fn existing_groups_are_carried_over() {
    let base = stored_slurp(stored_pair());
    let group = SlurpGroup::new(
        "existing".to_string(),
        seeds(20),
        None,
        vec![sipkit::slurp::NamedMetalog {
            name: "existing_sip".to_string(),
            metalog: count_metalog(3.0),
        }],
    )
    .unwrap();
    // Rebuild the source with the group added (Slurp has no mutator).
    let source = Slurp::new(
        base.name.clone(),
        base.version.clone(),
        base.provenance.clone(),
        base.trials,
        base.first_counter,
        vec![group],
        base.stored.clone(),
    )
    .unwrap();
    let conversion = convert_to_virtual(&source, options()).unwrap();
    assert_eq!(conversion.slurp.groups.len(), 2);
    assert_eq!(conversion.slurp.groups[0].name, "existing");
    assert_eq!(conversion.slurp.groups[1].name, "converted");
    assert!(conversion.slurp.stored.is_empty());
}

#[test]
fn colliding_seeds_are_refused() {
    let base = stored_slurp(stored_pair());
    let group = SlurpGroup::new(
        "existing".to_string(),
        seeds(10),
        None,
        vec![sipkit::slurp::NamedMetalog {
            name: "existing_sip".to_string(),
            metalog: count_metalog(3.0),
        }],
    )
    .unwrap();
    let source = Slurp::new(
        base.name.clone(),
        base.version.clone(),
        base.provenance.clone(),
        base.trials,
        base.first_counter,
        vec![group],
        base.stored.clone(),
    )
    .unwrap();
    // The conversion's seeds (var_id 10) collide with "existing".
    let err = convert_to_virtual(&source, options()).unwrap_err();
    assert!(
        matches!(
            err,
            ConversionError::Slurp(SlurpError::DuplicateSeedSet { .. })
        ),
        "unexpected error: {err}"
    );
}

#[test]
fn no_stored_sips_is_an_error() {
    let source = Slurp::new(
        "empty".to_string(),
        "1".to_string(),
        prov(),
        10,
        1,
        vec![
            SlurpGroup::new(
                "g".to_string(),
                seeds(1),
                None,
                vec![sipkit::slurp::NamedMetalog {
                    name: "g_sip".to_string(),
                    metalog: count_metalog(3.0),
                }],
            )
            .unwrap(),
        ],
        vec![],
    )
    .unwrap();
    assert!(matches!(
        convert_to_virtual(&source, options()).unwrap_err(),
        ConversionError::NoStoredSips
    ));
}

#[test]
fn unequal_stored_lengths_are_an_error() {
    let id = CoherenceId::fresh_stored().unwrap();
    let stored = vec![
        StoredSip::new("a".to_string(), vec![1.0, 2.0, 3.0, 4.0, 5.0], id).unwrap(),
        StoredSip::new("b".to_string(), vec![1.0, 2.0, 3.0, 4.0], id).unwrap(),
    ];
    let source = stored_slurp(stored);
    assert!(matches!(
        convert_to_virtual(&source, options()).unwrap_err(),
        ConversionError::UnequalStoredLengths {
            expected: 5,
            got: 4
        }
    ));
}

#[test]
fn constant_stored_sips_are_an_error() {
    // Rank correlation is undefined for a constant input, so the
    // conversion fails with a typed error rather than dropping the
    // rank-correlation half of the comparison silently.
    let id = CoherenceId::fresh_stored().unwrap();
    let stored = vec![
        StoredSip::new("a".to_string(), vec![2.0; 5], id).unwrap(),
        StoredSip::new("b".to_string(), vec![1.0, 2.0, 3.0, 4.0, 5.0], id).unwrap(),
    ];
    let source = stored_slurp(stored);
    assert!(matches!(
        convert_to_virtual(&source, options()).unwrap_err(),
        ConversionError::Rank(RankError::Constant)
    ));
}

#[test]
fn version_bump_cases() {
    assert_eq!(bump_version("1"), "2");
    assert_eq!(bump_version("v2"), "v3");
    assert_eq!(bump_version("draft"), "draft-v2");
}

/// The Lean-generated fixture (`fixtures/conversion-empirical-quantiles.json`,
/// from `lean/ConversionFixture.lean`): the nearest-rank empirical
/// quantiles of a small trial list, computed by Lean's
/// `empiricalQuantile`. The Rust percentile must agree exactly.
#[test]
fn lean_fixture_empirical_quantiles() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures")
        .join("conversion-empirical-quantiles.json");
    let json: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let trials: Vec<f64> = json["trials"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_f64().unwrap())
        .collect();
    let sip = Sip::new(trials, CoherenceId::fresh_stored().unwrap()).unwrap();
    for case in json["cases"].as_array().unwrap() {
        let y = case["y"].as_f64().unwrap();
        let want = case["q"].as_f64().unwrap();
        let got = sip.percentile(y).unwrap();
        assert_eq!(got, want, "empirical quantile at y={y}");
    }
}
