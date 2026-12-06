//! Acceptance tests for issue #14 (Slurp bundle).
//!
//! Fixtures are vendored in `tests/fixtures/`:
//! - `lib09.SIPmath` — canonical library #9, downloaded from
//!   https://www.probabilitymanagement.org/s/Lib_09_Input_Param_and_Environment_Specific_2021_09_07.SIPmath
//! - `multi-lib-schema-2021-08-19.json` — the published SIPmath JSON
//!   Schema (draft-07) from
//!   https://www.probabilitymanagement.org/s/multi-lib-schema-2021-08-19.json

use sipkit::hdr::HdrSeeds;
use sipkit::metalog::{Metalog, MetalogBounds};
use sipkit::sip::CoherenceId;
use sipkit::slurp::{DrawnSip, NamedMetalog, Provenance, Slurp, SlurpError, SlurpGroup, StoredSip};
use std::collections::HashMap;

fn prov() -> Provenance {
    Provenance {
        source: "test".to_string(),
        retrieved: "2026-12-04".to_string(),
        method: "unit test".to_string(),
    }
}

fn metalog(coeffs: &[f64]) -> Metalog {
    Metalog::new(coeffs.to_vec(), MetalogBounds::Lower(0.0)).unwrap()
}

/// A two-crisis bundle in the shape of the treemap v2 use case: one
/// copula group (need + deaths, rho 0.5, one seed set), one independent
/// direct group, and one stored SIP.
fn test_slurp() -> Slurp {
    let sudan = SlurpGroup::new(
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
                metalog: metalog(&[3.4, 0.2, 0.05]),
            },
            NamedMetalog {
                name: "deaths".to_string(),
                metalog: metalog(&[10.8, 0.3, 0.05]),
            },
        ],
    )
    .unwrap();
    // Same (entity, seed3, seed4) as sudan but var_id 5: no overlap
    // with sudan's [1, 2], so independence holds and this is allowed.
    let yemen = SlurpGroup::new(
        "yemen".to_string(),
        HdrSeeds {
            entity: 1956,
            var_id: 5,
            seed3: 0,
            seed4: 0,
        },
        None,
        vec![NamedMetalog {
            name: "yemen_need".to_string(),
            metalog: metalog(&[3.0, 0.15, 0.03]),
        }],
    )
    .unwrap();
    let stored = StoredSip::new(
        "stored_need".to_string(),
        vec![1.0, 2.0, 3.0, 4.0, 5.0],
        CoherenceId::fresh_stored().unwrap(),
    )
    .unwrap();
    Slurp::new(
        "test-bundle".to_string(),
        "1".to_string(),
        prov(),
        10_000,
        1,
        vec![sudan, yemen],
        vec![stored],
    )
    .unwrap()
}

fn drawn_trials<'a>(drawn: &'a [DrawnSip], name: &str) -> &'a [f64] {
    drawn
        .iter()
        .find(|d| d.name == name)
        .unwrap_or_else(|| panic!("no drawn SIP named \"{name}\""))
        .sip
        .trials()
}

fn assert_bit_equal(a: &[f64], b: &[f64]) {
    assert_eq!(a.len(), b.len());
    for (x, y) in a.iter().zip(b.iter()) {
        assert_eq!(x.to_bits(), y.to_bits(), "{x} vs {y}");
    }
}

/// Average ranks (ties averaged); the trials are continuous, so ties
/// are not expected, but the average handles them if they occur.
fn ranks(xs: &[f64]) -> Vec<f64> {
    let mut idx: Vec<usize> = (0..xs.len()).collect();
    idx.sort_by(|&a, &b| xs[a].partial_cmp(&xs[b]).unwrap());
    let mut r = vec![0.0; xs.len()];
    let mut i = 0;
    while i < idx.len() {
        let mut j = i;
        while j + 1 < idx.len() && xs[idx[j + 1]] == xs[idx[i]] {
            j += 1;
        }
        let avg = (i + j) as f64 / 2.0 + 1.0;
        for k in i..=j {
            r[idx[k]] = avg;
        }
        i = j + 1;
    }
    r
}

fn pearson(a: &[f64], b: &[f64]) -> f64 {
    let n = a.len() as f64;
    let ma = a.iter().sum::<f64>() / n;
    let mb = b.iter().sum::<f64>() / n;
    let cov = a
        .iter()
        .zip(b.iter())
        .map(|(x, y)| (x - ma) * (y - mb))
        .sum::<f64>();
    let va = a.iter().map(|x| (x - ma).powi(2)).sum::<f64>();
    let vb = b.iter().map(|y| (y - mb).powi(2)).sum::<f64>();
    cov / (va * vb).sqrt()
}

#[test]
fn round_trip_draw_bit_for_bit() {
    let original = test_slurp();
    let json = original.to_json().unwrap();
    let reloaded = Slurp::from_json(&json).unwrap();
    // The whole bundle is equal after a save/load round-trip:
    // name, version, provenance, trials, groups, stored ids.
    assert_eq!(reloaded, original);

    let a = original.draw().unwrap();
    let b = reloaded.draw().unwrap();
    assert_eq!(a.len(), b.len());
    for d in &a {
        let other = drawn_trials(&b, &d.name);
        // Stored SIPs keep their stored trial count; drawn groups
        // draw exactly `trials` trials.
        if d.name != "stored_need" {
            assert_eq!(d.sip.trials().len(), 10_000, "{} drew wrong count", d.name);
        }
        assert_bit_equal(d.sip.trials(), other);
    }
    // The stored SIP survives as its stored trials, unchanged.
    assert_bit_equal(drawn_trials(&a, "stored_need"), &[1.0, 2.0, 3.0, 4.0, 5.0]);
}

#[test]
fn empirical_correlation_about_half() {
    // Tolerance: Spearman's rho has SE ~ 1/sqrt(n - 1) ~= 0.01 at
    // n = 10,000, so +-0.05 is ~5 SE — wide enough that a correct
    // rho = 0.5 copula essentially never fails it, narrow enough to
    // catch a missing or wrong coupling. Spearman (not Pearson) is
    // the principled measure here: the Gaussian copula fixes the rank
    // correlation at 0.5, while Pearson is attenuated by the skewed
    // Lower(0) marginals — so Pearson is checked only as > 0.
    // Measured on this seed set: Spearman 0.4763, Pearson 0.4195.
    let slurp = test_slurp();
    let drawn = slurp.draw_group("sudan", 10_000).unwrap();
    let need = drawn_trials(&drawn, "need");
    let deaths = drawn_trials(&drawn, "deaths");
    let spearman = pearson(&ranks(need), &ranks(deaths));
    assert!(
        (spearman - 0.5).abs() <= 0.05,
        "Spearman rho {spearman} outside 0.5 +- 0.05"
    );
    let pearson_value = pearson(need, deaths);
    assert!(pearson_value > 0.0, "Pearson {pearson_value} not > 0");
}

#[test]
fn malformed_and_unknown_version_are_typed_errors() {
    // Not JSON at all.
    assert!(matches!(
        Slurp::from_json("this is not json"),
        Err(SlurpError::Json(_))
    ));
    // Valid JSON, unknown sipkit format version.
    let unknown = r#"{
        "name": "x", "objectType": "sipModel",
        "sipkit": {"format": "sipkit-slurp/99", "provenance": {"source": "x", "retrieved": "2026-12-04", "method": "test"}, "firstCounter": 1, "groups": []},
        "U01": {"rng": []}, "sips": []
    }"#;
    assert!(matches!(
        Slurp::from_json(unknown),
        Err(SlurpError::UnknownFormat(f)) if f == "sipkit-slurp/99"
    ));
    // Missing objectType (required by the standard's prose).
    let no_object_type = r#"{
        "name": "x",
        "sipkit": {"format": "sipkit-slurp/1", "provenance": {"source": "x", "retrieved": "2026-12-04", "method": "test"}, "firstCounter": 1, "groups": []},
        "U01": {"rng": []}, "sips": []
    }"#;
    assert!(matches!(
        Slurp::from_json(no_object_type),
        Err(SlurpError::Malformed(_))
    ));
    // Duplicate seed sets at construction.
    let group = |name: &str, var_id: u32| {
        SlurpGroup::new(
            name.to_string(),
            HdrSeeds {
                entity: 7,
                var_id,
                seed3: 0,
                seed4: 0,
            },
            None,
            vec![NamedMetalog {
                name: format!("{name}_sip"),
                metalog: metalog(&[1.0, 0.1]),
            }],
        )
        .unwrap()
    };
    let dup = Slurp::new(
        "dup".to_string(),
        "1".to_string(),
        prov(),
        10,
        1,
        vec![group("a", 1), group("b", 1)],
        vec![],
    );
    assert!(matches!(dup, Err(SlurpError::DuplicateSeedSet { .. })));
    // Same (entity, seed3, seed4) with disjoint var_id ranges is fine.
    let ok = Slurp::new(
        "ok".to_string(),
        "1".to_string(),
        prov(),
        10,
        1,
        vec![group("a", 1), group("b", 3)],
        vec![],
    );
    assert!(ok.is_ok());
}

#[test]
fn lib09_import_reproduces_published_trials() {
    // Canonical library #9, published first three trials (from the
    // fixture's own comments; Seed3 = 1 for Variable2):
    //   Variable1:             2.894698, 0.865379, 1.8223
    //   Variable2_seed3_param: 11.091734, 12.036073, 7.760296
    //   StandardNormal:        -0.07923, -1.046566, 0.081651
    // Tolerance 1e-6: the published values are rounded to 6 decimals
    // (Analytica's QA cases use the same 1e-6 tolerance).
    let text = include_str!("fixtures/lib09.SIPmath");
    let params = HashMap::from([("User-entered Seed3".to_string(), 1u32)]);
    let (slurp, notes) = Slurp::from_sipmath_json(text, &params).unwrap();
    // The two environment-specific variants (PsiNormal, RiskNormal)
    // are skipped with notes; the three Metalog SIPs import.
    assert_eq!(notes.len(), 2, "notes: {notes:?}");
    assert!(notes.iter().all(|n| n.contains("environment-specific")));
    assert_eq!(slurp.groups.len(), 3);

    let published: [(&str, [f64; 3]); 3] = [
        ("Variable1", [2.894698, 0.865379, 1.8223]),
        ("Variable2_seed3_param", [11.091734, 12.036073, 7.760296]),
        ("StandardNormal", [-0.07923, -1.046566, 0.081651]),
    ];
    for (name, expected) in published {
        let drawn = slurp.draw_group(name, 3).unwrap();
        let trials = drawn_trials(&drawn, name);
        for (got, want) in trials.iter().zip(expected.iter()) {
            assert!(
                (got - want).abs() <= 1e-6,
                "{name}: got {got}, published {want}"
            );
        }
    }
}

#[test]
fn lib09_import_reexport_semantically_equal() {
    let text = include_str!("fixtures/lib09.SIPmath");
    let params = HashMap::from([("User-entered Seed3".to_string(), 1u32)]);
    let (slurp, _) = Slurp::from_sipmath_json(text, &params).unwrap();
    let exported = slurp.to_sipmath_json().unwrap();
    let (again, notes) = Slurp::from_sipmath_json(&exported, &params).unwrap();
    assert!(notes.is_empty(), "re-import notes: {notes:?}");

    // Same three Metalog SIPs, same seeds, same first-3 trials.
    assert_eq!(again.groups.len(), 3);
    for group in &slurp.groups {
        let other = again
            .groups
            .iter()
            .find(|g| g.name == group.name)
            .expect("group missing after re-export");
        assert_eq!(other.seeds, group.seeds);
        assert_eq!(other.marginals.len(), group.marginals.len());
        for (m, n) in group.marginals.iter().zip(other.marginals.iter()) {
            assert_eq!(m.name, n.name);
            assert_eq!(m.metalog.coefficients(), n.metalog.coefficients());
            assert_eq!(m.metalog.bounds(), n.metalog.bounds());
        }
        let a = slurp.draw_group(&group.name, 3).unwrap();
        let b = again.draw_group(&group.name, 3).unwrap();
        assert_bit_equal(drawn_trials(&a, &group.name), drawn_trials(&b, &group.name));
    }
}

#[test]
fn float_round_trip_is_bit_exact() {
    // Coefficients chosen to stress float formatting: a repeating
    // decimal, pi, a subnormal-adjacent magnitude, and a large value.
    let coeffs = vec![
        1.0 / 3.0,
        std::f64::consts::PI,
        2.2250738585072014e-308,
        123_456_789.123_456_79,
        0.1,
    ];
    let group = SlurpGroup::new(
        "floats".to_string(),
        HdrSeeds {
            entity: 1,
            var_id: 1,
            seed3: 0,
            seed4: 0,
        },
        None,
        vec![NamedMetalog {
            name: "x".to_string(),
            metalog: metalog(&coeffs),
        }],
    )
    .unwrap();
    let slurp = Slurp::new(
        "floats".to_string(),
        "1".to_string(),
        prov(),
        10,
        1,
        vec![group],
        vec![],
    )
    .unwrap();
    let json = slurp.to_json().unwrap();
    let reloaded = Slurp::from_json(&json).unwrap();
    let got = reloaded.groups[0].marginals[0].metalog.coefficients();
    assert_eq!(got.len(), coeffs.len());
    for (a, b) in got.iter().zip(coeffs.iter()) {
        assert_eq!(a.to_bits(), b.to_bits(), "{a} vs {b}");
    }
    // The JSON text itself round-trips through a generic parser with
    // identical numbers (serde_json's shortest-round-trip repr).
    let v1: serde_json::Value = serde_json::from_str(&json).unwrap();
    let v2: serde_json::Value = serde_json::from_str(&serde_json::to_string(&v1).unwrap()).unwrap();
    assert_eq!(v1, v2);
}

#[test]
fn coherence_ids_survive_save_load() {
    let original = test_slurp();
    // Virtual ids are deterministic from the seed set + copula
    // identity, so they are re-derived on load; stored ids are
    // persisted in the SIP metadata and restored, not re-minted.
    let need_before = original.group_marginal_id("sudan", "need").unwrap();
    let deaths_before = original.group_marginal_id("sudan", "deaths").unwrap();
    // Copula dims share one id — that shared id IS the coherence
    // (one set, one identity); the direct group has a different one.
    assert_eq!(need_before, deaths_before, "copula dims share one id");
    let yemen_before = original.group_marginal_id("yemen", "yemen_need").unwrap();
    let stored_before = original.stored[0].coherence;

    let json = original.to_json().unwrap();
    let reloaded = Slurp::from_json(&json).unwrap();
    assert_eq!(
        reloaded.group_marginal_id("sudan", "need").unwrap(),
        need_before
    );
    assert_eq!(
        reloaded.group_marginal_id("sudan", "deaths").unwrap(),
        deaths_before
    );
    assert_eq!(
        reloaded.group_marginal_id("yemen", "yemen_need").unwrap(),
        yemen_before
    );
    assert_eq!(reloaded.stored[0].coherence, stored_before);
    // And the id a draw carries matches the group's id.
    let drawn = reloaded.draw_group("sudan", 5).unwrap();
    let original_drawn = original.draw_group("sudan", 5).unwrap();
    for d in &drawn {
        assert_bit_equal(d.sip.trials(), drawn_trials(&original_drawn, &d.name));
        assert_eq!(
            d.sip.coherence(),
            reloaded.group_marginal_id("sudan", &d.name).unwrap()
        );
    }
}

#[test]
fn emitted_json_validates_against_published_schema() {
    // The published schema (multi-lib-schema-2021-08-19.json) only
    // requires "name" at the root — a weak bar — so this test also
    // asserts the prose-level requirements the schema does not
    // enforce: objectType == "sipModel", a well-formed U01 with HDR
    // rng entries, sips with Metalog functions and aCoefficients.
    let schema_text = include_str!("fixtures/multi-lib-schema-2021-08-19.json");
    let schema_json: serde_json::Value = serde_json::from_str(schema_text).unwrap();
    let validator = jsonschema::validator_for(&schema_json).unwrap();

    let slurp = test_slurp();
    let text = slurp.to_sipmath_json().unwrap();
    let value: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert!(
        validator.is_valid(&value),
        "emitted JSON fails the published schema"
    );
    assert_eq!(value["objectType"], "sipModel");
    assert_eq!(value["libraryType"], "SIPmath 3.1");
    assert_eq!(value["name"], "test-bundle");
    let rngs = value["U01"]["rng"].as_array().unwrap();
    assert!(!rngs.is_empty());
    // HDR_2_0 for drawn SIPs; "Index" for the stored SIP_Array's
    // PM_Index counter.
    assert!(
        rngs.iter()
            .all(|r| r["function"] == "HDR_2_0" || r["function"] == "Index")
    );
    assert!(rngs.iter().any(|r| r["function"] == "HDR_2_0"));
    let sips = value["sips"].as_array().unwrap();
    // 3 Metalog marginals + 1 stored SIP_Array.
    assert_eq!(sips.len(), 4);
    assert_eq!(
        sips.iter()
            .filter(|s| s["function"] == "Metalog_1_0")
            .count(),
        3
    );
    assert_eq!(
        sips.iter().filter(|s| s["function"] == "SIP_Array").count(),
        1
    );
    assert!(
        sips.iter()
            .filter(|s| s["function"] == "Metalog_1_0")
            .all(|s| s["arguments"]["aCoefficients"].is_array())
    );

    // The canonical lib 09 fixture itself validates too (sanity
    // check that the validator and the fixture agree).
    let lib09: serde_json::Value =
        serde_json::from_str(include_str!("fixtures/lib09.SIPmath")).unwrap();
    assert!(validator.is_valid(&lib09), "lib 09 fails its own schema");
}
