//! Monte Carlo engine for the humanitarian treemap v2.
//!
//! Reads a JSON spec (file path in `argv[1]`, optional output path in
//! `argv[2]`, stdout otherwise), fits a `Lower(0)` Metalog to each crisis's
//! death and need quantiles, couples need/deaths per crisis with a Gaussian
//! copula, and emits P10/P50/P90 percentiles as JSON.
//!
//! Spec format:
//!
//! ```json
//! {"seed": 1956, "trials": 10000, "max_deaths": 78350, "rho": 0.5,
//!  "terms": 3,
//!  "crises": [
//!    {"name": "Sudan",
//!     "deaths_quantiles": [[0.05, 18447], [0.10, 20198], [0.50, 62775],
//!                          [0.90, 75174], [0.95, 75174]],
//!     "need_quantiles": [[0.10, 30.0], [0.50, 33.7], [0.90, 33.7]],
//!     "need_point": null}]}
//! ```
//!
//! Either `need_quantiles` (fit a Metalog) or `need_point` (a single figure,
//! treated as constant) — never both. Deaths always have quantiles (2+
//! points). `rho` is the Gaussian-copula correlation between need and deaths
//! within each crisis; 0.5 is a judgement call, not a measured value —
//! crises where more people are in need also tend to have higher death
//! tolls, but no source estimates the correlation. `terms` (default 3) caps
//! the Metalog term count per fit; the effective count is
//! `min(terms, points)`, so a 2-point fit uses 2 terms and a 5-point fit
//! with the default smooths by least squares instead of interpolating.
//! The default is 3, not 4 or 5, deliberately: on the Sudan deaths points
//! both the 4-term fit (dips around y≈0.84) and the 5-term interpolating
//! fit (dips at y≈0.02) are non-monotone, so neither is a valid quantile
//! function on the sampled range (pinned by kernel tests). The smoothing
//! cost at 3 terms is measured, not hidden: the fitted Sudan median is
//! 59,552 vs the stated 62,775 (−5.1%), and the fitted P10 sits above the
//! stated 20,198. Overriding `"terms"` upward on new data needs a
//! monotonicity check first — exact interpolation is not automatically
//! safe.
//!
//! Sampling: the kernel's HDR 2.0 PRNG, `entity = seed`, `var_id = 2c+1`
//! for need and `2c+2` for deaths of crisis `c` (0-based), counter =
//! trial + 1. Crises are independent of each other. Per trial,
//! `weighted = need * (1 + deaths / max_deaths)`; per-trial sums across
//! crises give the totals. Percentiles are nearest-rank on the sorted trial
//! values. Need / multiplier / weighted round to 2 decimals, deaths to 0.

use std::env;
use std::error::Error;
use std::fs;
use std::process;

use serde_json::{Value, json};
use sipkit::copula::GaussianCopula;
use sipkit::fit::fit_from_quantiles;
use sipkit::hdr::{HdrSeeds, MAX_SEED, hdr_uniform};
use sipkit::metalog::{Metalog, MetalogBounds};

/// One crisis's fitted model: deaths are always a Metalog, need is either
/// a Metalog or a constant.
struct CrisisModel {
    name: String,
    deaths: Metalog,
    /// `Some(x)` when need is a constant point figure; `None` when need is
    /// a fitted Metalog, which then lives in `copula`'s marginals.
    need_point: Option<f64>,
    /// HDR seeds for this crisis: need draws use `var_id`, deaths use
    /// `var_id + 1`, so the deaths stream is the same whether need is
    /// fitted (copula) or constant (direct draw).
    seeds: HdrSeeds,
    /// Gaussian copula coupling need and deaths; `None` when need is
    /// constant (there is nothing to couple).
    copula: Option<GaussianCopula>,
}

struct Spec {
    seed: u32,
    trials: usize,
    max_deaths: f64,
    rho: f64,
    terms: usize,
    crises: Vec<CrisisSpec>,
}

struct CrisisSpec {
    name: String,
    deaths_quantiles: Vec<(f64, f64)>,
    need: NeedSpec,
}

enum NeedSpec {
    Quantiles(Vec<(f64, f64)>),
    Point(f64),
}

fn as_u32(v: &Value, field: &str) -> Result<u32, Box<dyn Error>> {
    let n = v
        .as_u64()
        .ok_or_else(|| format!("{field} must be a non-negative integer"))?;
    u32::try_from(n).map_err(|_| format!("{field} exceeds u32").into())
}

fn as_f64(v: &Value, field: &str) -> Result<f64, Box<dyn Error>> {
    v.as_f64()
        .ok_or_else(|| format!("{field} must be a number").into())
}

fn parse_quantiles(v: &Value, field: &str) -> Result<Vec<(f64, f64)>, Box<dyn Error>> {
    let arr = v
        .as_array()
        .ok_or_else(|| format!("{field} must be an array of [probability, value] pairs"))?;
    let mut out = Vec::with_capacity(arr.len());
    for (i, pair) in arr.iter().enumerate() {
        let p = pair
            .as_array()
            .ok_or_else(|| format!("{field}[{i}] must be a [probability, value] pair"))?;
        if p.len() != 2 {
            return Err(format!("{field}[{i}] must have exactly 2 elements").into());
        }
        out.push((
            as_f64(&p[0], &format!("{field}[{i}][0]"))?,
            as_f64(&p[1], &format!("{field}[{i}][1]"))?,
        ));
    }
    Ok(out)
}

fn parse_spec(text: &str) -> Result<Spec, Box<dyn Error>> {
    let v: Value = serde_json::from_str(text)?;
    let seed = as_u32(&v["seed"], "seed")?;
    if seed > MAX_SEED {
        return Err(format!("seed {seed} exceeds MAX_SEED ({MAX_SEED})").into());
    }
    let trials = v["trials"]
        .as_u64()
        .ok_or("trials must be a non-negative integer")? as usize;
    if trials == 0 || trials > MAX_SEED as usize {
        return Err(format!("trials must be in 1..={MAX_SEED}").into());
    }
    let max_deaths = as_f64(&v["max_deaths"], "max_deaths")?;
    if max_deaths.is_nan() || max_deaths <= 0.0 {
        return Err("max_deaths must be positive".into());
    }
    let rho = as_f64(&v["rho"], "rho")?;
    if !(-1.0..=1.0).contains(&rho) {
        return Err(format!("rho must be in [-1, 1], got {rho}").into());
    }
    let terms = match v.get("terms") {
        Some(t) => as_u32(t, "terms")? as usize,
        None => 3,
    };
    if !(2..=16).contains(&terms) {
        return Err(format!("terms must be in 2..=16, got {terms}").into());
    }
    let crises_json = v["crises"].as_array().ok_or("crises must be an array")?;
    if crises_json.is_empty() {
        return Err("crises must not be empty".into());
    }
    let mut crises = Vec::with_capacity(crises_json.len());
    for (i, c) in crises_json.iter().enumerate() {
        let name = c["name"]
            .as_str()
            .ok_or_else(|| format!("crises[{i}].name must be a string"))?
            .to_string();
        let deaths_quantiles = parse_quantiles(
            &c["deaths_quantiles"],
            &format!("crises[{i}].deaths_quantiles"),
        )?;
        if deaths_quantiles.len() < 2 {
            return Err(
                format!("crises[{i}] ({name}): deaths_quantiles needs at least 2 points").into(),
            );
        }
        let has_q = !c["need_quantiles"].is_null();
        let has_p = !c["need_point"].is_null();
        let need = match (has_q, has_p) {
            (true, false) => NeedSpec::Quantiles(parse_quantiles(
                &c["need_quantiles"],
                &format!("crises[{i}].need_quantiles"),
            )?),
            (false, true) => NeedSpec::Point(as_f64(
                &c["need_point"],
                &format!("crises[{i}].need_point"),
            )?),
            _ => {
                return Err(format!(
                    "crises[{i}] ({name}): exactly one of need_quantiles / need_point is required"
                )
                .into());
            }
        };
        if let NeedSpec::Quantiles(q) = &need
            && q.len() < 2
        {
            return Err(
                format!("crises[{i}] ({name}): need_quantiles needs at least 2 points").into(),
            );
        }
        crises.push(CrisisSpec {
            name,
            deaths_quantiles,
            need,
        });
    }
    Ok(Spec {
        seed,
        trials,
        max_deaths,
        rho,
        terms,
        crises,
    })
}

fn build_model(spec: &Spec) -> Result<Vec<CrisisModel>, Box<dyn Error>> {
    let mut models = Vec::with_capacity(spec.crises.len());
    for (c, crisis) in spec.crises.iter().enumerate() {
        let k_deaths = spec.terms.min(crisis.deaths_quantiles.len());
        let deaths = fit_from_quantiles(
            &crisis.deaths_quantiles,
            k_deaths,
            MetalogBounds::Lower(0.0),
        )
        .map_err(|e| format!("{}: deaths fit failed: {e}", crisis.name))?;
        let seeds = HdrSeeds {
            entity: spec.seed,
            var_id: 2 * c as u32 + 1,
            seed3: 0,
            seed4: 0,
        };
        let (need_point, copula) = match &crisis.need {
            NeedSpec::Quantiles(q) => {
                let k_need = spec.terms.min(q.len());
                let m = fit_from_quantiles(q, k_need, MetalogBounds::Lower(0.0))
                    .map_err(|e| format!("{}: need fit failed: {e}", crisis.name))?;
                let copula = GaussianCopula::new(
                    vec![vec![1.0, spec.rho], vec![spec.rho, 1.0]],
                    vec![m, deaths.clone()],
                )
                .map_err(|e| format!("{}: copula failed: {e}", crisis.name))?;
                (None, Some(copula))
            }
            NeedSpec::Point(x) => {
                if x.is_nan() || *x <= 0.0 {
                    return Err(
                        format!("{}: need_point must be positive, got {x}", crisis.name).into(),
                    );
                }
                (Some(*x), None)
            }
        };
        models.push(CrisisModel {
            name: crisis.name.clone(),
            deaths,
            need_point,
            seeds,
            copula,
        });
    }
    Ok(models)
}

/// Nearest-rank percentile of a sorted slice.
fn percentile(sorted: &[f64], p: f64) -> f64 {
    let n = sorted.len();
    let rank = (p * n as f64).ceil() as usize;
    sorted[rank.saturating_sub(1).min(n - 1)]
}

fn pcts(sorted: &mut [f64]) -> Value {
    sorted.sort_by(|a, b| a.partial_cmp(b).expect("trial values are finite"));
    json!({
        "p10": percentile(sorted, 0.10),
        "p50": percentile(sorted, 0.50),
        "p90": percentile(sorted, 0.90),
    })
}

fn round_pcts(v: &Value, decimals: u32) -> Value {
    let f = 10f64.powi(decimals as i32);
    let r = |x: &Value| (x.as_f64().unwrap_or(0.0) * f).round() / f;
    json!({
        "p10": r(&v["p10"]),
        "p50": r(&v["p50"]),
        "p90": r(&v["p90"]),
    })
}

fn run() -> Result<String, Box<dyn Error>> {
    let args: Vec<String> = env::args().collect();
    if args.len() < 2 || args.len() > 3 {
        return Err("usage: treemap_v2 <spec.json> [output.json]".into());
    }
    let spec = parse_spec(&fs::read_to_string(&args[1])?)?;
    let models = build_model(&spec)?;
    let trials = spec.trials;

    let mut need_cols: Vec<Vec<f64>> = models.iter().map(|_| Vec::with_capacity(trials)).collect();
    let mut deaths_cols: Vec<Vec<f64>> =
        models.iter().map(|_| Vec::with_capacity(trials)).collect();
    let mut mult_cols: Vec<Vec<f64>> = models.iter().map(|_| Vec::with_capacity(trials)).collect();
    let mut weighted_cols: Vec<Vec<f64>> =
        models.iter().map(|_| Vec::with_capacity(trials)).collect();
    let mut total_need = vec![0.0; trials];
    let mut total_weighted = vec![0.0; trials];

    for t in 0..trials {
        let counter = (t + 1) as u32;
        for (c, m) in models.iter().enumerate() {
            let (need, deaths) = match &m.copula {
                Some(copula) => {
                    let s = copula.sample(counter, &m.seeds)?;
                    (s[0], s[1])
                }
                None => {
                    let u = hdr_uniform(
                        counter,
                        &HdrSeeds {
                            var_id: m.seeds.var_id + 1,
                            ..m.seeds
                        },
                    )?;
                    (
                        m.need_point.expect("constant need when no copula"),
                        m.deaths.quantile(u),
                    )
                }
            };
            let multiplier = 1.0 + deaths / spec.max_deaths;
            let weighted = need * multiplier;
            need_cols[c].push(need);
            deaths_cols[c].push(deaths);
            mult_cols[c].push(multiplier);
            weighted_cols[c].push(weighted);
            total_need[t] += need;
            total_weighted[t] += weighted;
        }
    }

    let mut crises_out = Vec::with_capacity(models.len());
    for c in 0..models.len() {
        crises_out.push(json!({
            "name": models[c].name,
            "need": round_pcts(&pcts(&mut need_cols[c]), 2),
            "deaths": round_pcts(&pcts(&mut deaths_cols[c]), 0),
            "multiplier": round_pcts(&pcts(&mut mult_cols[c]), 2),
            "weighted": round_pcts(&pcts(&mut weighted_cols[c]), 2),
        }));
    }
    let out = json!({
        "crises": crises_out,
        "totals": {
            "need": round_pcts(&pcts(&mut total_need), 2),
            "weighted": round_pcts(&pcts(&mut total_weighted), 2),
        },
        "trials": trials,
        "seed": spec.seed,
        "rho": spec.rho,
    });
    Ok(serde_json::to_string_pretty(&out)?)
}

fn main() {
    match run() {
        Ok(text) => {
            let args: Vec<String> = env::args().collect();
            if args.len() == 3 {
                if let Err(e) = fs::write(&args[2], &text) {
                    eprintln!("treemap_v2: cannot write {}: {e}", args[2]);
                    process::exit(1);
                }
            } else {
                println!("{text}");
            }
        }
        Err(e) => {
            eprintln!("treemap_v2: {e}");
            process::exit(1);
        }
    }
}
