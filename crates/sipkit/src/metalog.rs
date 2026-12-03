//! Keelin (2016) metalog quantile functions with unbounded, semi-bounded and bounded variants.

use std::fmt;

/// Minimum number of metalog terms.
pub const MIN_TERMS: usize = 2;
/// Maximum number of metalog terms.
pub const MAX_TERMS: usize = 16;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum MetalogBounds {
    Unbounded,
    Lower(f64),
    Upper(f64),
    Bounded { lower: f64, upper: f64 },
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum MetalogError {
    /// Coefficient count outside `[MIN_TERMS, MAX_TERMS]`.
    TermCount(usize),
    NonFiniteCoefficient {
        index: usize,
        value: f64,
    },
    NonFiniteBound(f64),
    /// Bounded variant requires `lower < upper`.
    EmptyBounds {
        lower: f64,
        upper: f64,
    },
}

impl fmt::Display for MetalogError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TermCount(k) => write!(
                f,
                "metalog needs {MIN_TERMS} to {MAX_TERMS} coefficients, got {k}"
            ),
            Self::NonFiniteCoefficient { index, value } => {
                write!(f, "metalog coefficient a[{index}] = {value} is not finite")
            }
            Self::NonFiniteBound(b) => write!(f, "metalog bound {b} is not finite"),
            Self::EmptyBounds { lower, upper } => {
                write!(
                    f,
                    "metalog lower bound {lower} must be below upper bound {upper}"
                )
            }
        }
    }
}

impl std::error::Error for MetalogError {}

/// Validated metalog: `MIN_TERMS <= k <= MAX_TERMS` finite coefficients, finite bounds with
/// `lower < upper` when bounded.
#[derive(Debug, Clone, PartialEq)]
pub struct Metalog {
    a: Vec<f64>,
    bounds: MetalogBounds,
}

fn finite_bound(b: f64) -> Result<f64, MetalogError> {
    if b.is_finite() {
        Ok(b)
    } else {
        Err(MetalogError::NonFiniteBound(b))
    }
}

impl Metalog {
    pub fn new(coefficients: Vec<f64>, bounds: MetalogBounds) -> Result<Self, MetalogError> {
        let k = coefficients.len();
        if !(MIN_TERMS..=MAX_TERMS).contains(&k) {
            return Err(MetalogError::TermCount(k));
        }
        if let Some((index, &value)) = coefficients
            .iter()
            .enumerate()
            .find(|(_, a)| !a.is_finite())
        {
            return Err(MetalogError::NonFiniteCoefficient { index, value });
        }
        match bounds {
            MetalogBounds::Unbounded => {}
            MetalogBounds::Lower(b) | MetalogBounds::Upper(b) => {
                finite_bound(b)?;
            }
            MetalogBounds::Bounded { lower, upper } => {
                finite_bound(lower)?;
                finite_bound(upper)?;
                if lower >= upper {
                    return Err(MetalogError::EmptyBounds { lower, upper });
                }
            }
        }
        Ok(Self {
            a: coefficients,
            bounds,
        })
    }

    pub fn coefficients(&self) -> &[f64] {
        &self.a
    }

    pub fn bounds(&self) -> &MetalogBounds {
        &self.bounds
    }

    /// Quantile at probability `y`; NaN unless `0 < y < 1`.
    pub fn quantile(&self, y: f64) -> f64 {
        if !(y > 0.0 && y < 1.0) {
            return f64::NAN;
        }
        let m = self.basis_sum(y);
        match self.bounds {
            MetalogBounds::Unbounded => m,
            MetalogBounds::Lower(lower) => lower + m.exp(),
            MetalogBounds::Upper(upper) => upper - (-m).exp(),
            MetalogBounds::Bounded { lower, upper } => lower + (upper - lower) / (1.0 + (-m).exp()),
        }
    }

    /// `M(y) = Σ a_j g_j(y)` with powers of `d = y − ½` built incrementally.
    #[inline]
    fn basis_sum(&self, y: f64) -> f64 {
        let mut g = [0.0; MAX_TERMS];
        basis_row(y, &mut g[..self.a.len()]);
        self.a.iter().zip(g.iter()).map(|(a, g)| a * g).sum()
    }
}

/// Keelin metalog basis functions `g_j(y)` for `j = 1..=out.len()`, the same
/// basis [`Metalog::quantile`] is linear in:
///
/// `g_1 = 1`, `g_2 = logit(y)`, `g_3 = (y−½)·logit(y)`, `g_4 = y−½`,
/// then alternating powers and power-times-logit terms:
/// `g_5 = (y−½)²`, `g_6 = (y−½)²·logit(y)`, `g_7 = (y−½)³`,
/// `g_8 = (y−½)³·logit(y)`, …
///
/// Fills `out[0..k]`; `out` may be longer than needed. No validation of `y`
/// is done here — callers fitting or evaluating quantiles validate `0 < y < 1`.
pub fn basis_row(y: f64, out: &mut [f64]) {
    let logit = y.ln() - (-y).ln_1p();
    let d = y - 0.5;
    if out.is_empty() {
        return;
    }
    out[0] = 1.0;
    if out.len() > 1 {
        out[1] = logit;
    }
    if out.len() > 2 {
        out[2] = d * logit;
    }
    if out.len() > 3 {
        out[3] = d;
    }
    let mut power = d;
    let mut j = 4;
    while j < out.len() {
        power *= d;
        out[j] = power;
        if j + 1 < out.len() {
            out[j + 1] = power * logit;
        }
        j += 2;
    }
}
