//! Probability distributions built on this crate's special functions.
//!
//! Every distribution exposes `pdf`/`cdf`/`sf`/`ppf` (continuous) or
//! `pmf`/`cdf` (discrete), plus seeded sampling through any [`rand::Rng`].
//!
//! `sf` is the survival function `P(X > x)`. It is a trait method with a
//! `1 - cdf` default, and the continuous distributions override it with a
//! direct upper tail. A p-value is a survival probability, and `1 - cdf`
//! cancels most of its significant digits once the tail is small.
//!
//! ```
//! use numforge::dist::{Continuous, Normal};
//! use rand::SeedableRng;
//!
//! let n = Normal::new(0.0, 1.0)?;
//! assert!((n.cdf(1.96) - 0.975_002_104_851_779_5).abs() < 1e-12);
//! assert!((n.ppf(0.975)? - 1.959_963_984_540_054).abs() < 1e-10);
//!
//! let mut rng = rand::rngs::StdRng::seed_from_u64(7);
//! let sample = n.sample(&mut rng);
//! assert!(sample.is_finite());
//! # Ok::<(), numforge::Error>(())
//! ```

use crate::special::{
    beta_branch_point, betainc, betainc_q, erfc, gammainc_p, gammainc_q, ln_beta, ln_gamma,
};
use crate::{Error, Result};
use rand::{Rng, RngExt};

const PI: f64 = core::f64::consts::PI;
const SQRT_2: f64 = core::f64::consts::SQRT_2;
const FRAC_1_SQRT_2PI: f64 = 0.398_942_280_401_432_7;

/// Continuous distributions: density, distribution function, quantile and
/// sampling.
pub trait Continuous {
    /// Probability density at `x` (0 outside the support).
    fn pdf(&self, x: f64) -> f64;
    /// Cumulative distribution function.
    fn cdf(&self, x: f64) -> f64;
    /// Survival function `P(X > x)`.
    ///
    /// The default is `1 - cdf(x)`. Distributions override it when the upper
    /// tail has a direct continued-fraction or series form, so a small
    /// p-value keeps its relative accuracy instead of being the difference of
    /// two nearly equal numbers.
    fn sf(&self, x: f64) -> f64 {
        1.0 - self.cdf(x)
    }
    /// Quantile function; `p = 0` / `p = 1` map to the ends of the support.
    ///
    /// # Errors
    ///
    /// [`Error::Domain`] when `p` is outside `[0, 1]`.
    fn ppf(&self, p: f64) -> Result<f64>;
    /// Mean.
    fn mean(&self) -> f64;
    /// Variance.
    fn variance(&self) -> f64;
    /// Draw one sample.
    fn sample<R: Rng + ?Sized>(&self, rng: &mut R) -> f64;
}

/// Discrete distributions.
pub trait Discrete {
    /// Probability mass at integer `k`.
    fn pmf(&self, k: u64) -> f64;
    /// Cumulative distribution `P(X ≤ k)`.
    fn cdf(&self, k: u64) -> f64;
    /// Mean.
    fn mean(&self) -> f64;
    /// Variance.
    fn variance(&self) -> f64;
    /// Draw one sample.
    fn sample<R: Rng + ?Sized>(&self, rng: &mut R) -> u64;
}

/// Standard-normal sample via the Box–Muller transform.
fn standard_normal<R: Rng + ?Sized>(rng: &mut R) -> f64 {
    // 1 - u keeps u away from 0 so ln() stays finite.
    let u1 = 1.0 - rng.random::<f64>();
    let u2 = rng.random::<f64>();
    (-2.0 * u1.ln()).sqrt() * (2.0 * PI * u2).cos()
}

/// Safeguarded bisection on a monotone CDF, with bracket expansion.
fn ppf_bisect<F: Fn(f64) -> f64>(cdf: &F, p: f64, mut lo: f64, mut hi: f64) -> Result<f64> {
    if p.is_nan() || !(0.0..=1.0).contains(&p) {
        return Err(Error::Domain {
            what: "p (must lie in [0, 1])",
            value: p,
        });
    }
    let mut flo = cdf(lo);
    let mut fhi = cdf(hi);
    let mut guard = 0;
    while flo > p && guard < 200 {
        let width = (hi - lo).abs().max(1.0);
        hi = lo;
        fhi = flo;
        lo -= 2.0 * width;
        flo = cdf(lo);
        guard += 1;
    }
    while fhi < p && guard < 400 {
        let width = (hi - lo).abs().max(1.0);
        lo = hi;
        flo = fhi;
        hi += 2.0 * width;
        fhi = cdf(hi);
        guard += 1;
    }
    if !(flo <= p && p <= fhi) {
        return Err(Error::NotConverged {
            what: "ppf (could not bracket)",
            iterations: guard,
        });
    }
    for _ in 0..200 {
        let mid = f64::midpoint(lo, hi);
        if cdf(mid) < p {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    Ok(0.5 * (lo + hi))
}

// ---------------------------------------------------------------------------
// Normal
// ---------------------------------------------------------------------------

/// Gaussian distribution with mean `mu` and standard deviation `sigma`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Normal {
    /// Mean.
    pub mu: f64,
    /// Standard deviation (> 0).
    pub sigma: f64,
}

impl Normal {
    /// Standard normal.
    #[must_use]
    pub fn standard() -> Self {
        Self {
            mu: 0.0,
            sigma: 1.0,
        }
    }

    /// Build a normal distribution.
    ///
    /// # Errors
    ///
    /// [`Error::Domain`] unless `sigma > 0`; [`Error::NonFinite`] for NaN/inf.
    pub fn new(mu: f64, sigma: f64) -> Result<Self> {
        if !mu.is_finite() || !sigma.is_finite() {
            return Err(Error::NonFinite {
                what: "Normal::new",
            });
        }
        if sigma <= 0.0 {
            return Err(Error::Domain {
                what: "Normal::sigma",
                value: sigma,
            });
        }
        Ok(Self { mu, sigma })
    }
}

impl Continuous for Normal {
    fn pdf(&self, x: f64) -> f64 {
        let z = (x - self.mu) / self.sigma;
        FRAC_1_SQRT_2PI / self.sigma * (-0.5 * z * z).exp()
    }

    fn cdf(&self, x: f64) -> f64 {
        if x.is_nan() {
            return f64::NAN;
        }
        if x.is_infinite() {
            return if x > 0.0 { 1.0 } else { 0.0 };
        }
        let z = (x - self.mu) / (self.sigma * SQRT_2);
        0.5 * erfc(-z).unwrap_or(if z > 0.0 { 0.0 } else { 2.0 })
    }

    fn sf(&self, x: f64) -> f64 {
        if x.is_nan() {
            return f64::NAN;
        }
        if x.is_infinite() {
            return if x > 0.0 { 0.0 } else { 1.0 };
        }
        let z = (x - self.mu) / (self.sigma * SQRT_2);
        0.5 * erfc(z).unwrap_or(if z > 0.0 { 0.0 } else { 2.0 })
    }

    fn ppf(&self, p: f64) -> Result<f64> {
        if p.is_nan() || !(0.0..=1.0).contains(&p) {
            return Err(Error::Domain {
                what: "Normal::ppf",
                value: p,
            });
        }
        if p == 0.0 {
            return Ok(f64::NEG_INFINITY);
        }
        if p == 1.0 {
            return Ok(f64::INFINITY);
        }
        let z = inverse_normal_cdf(p);
        Ok(self.mu + self.sigma * z)
    }

    fn mean(&self) -> f64 {
        self.mu
    }

    fn variance(&self) -> f64 {
        self.sigma * self.sigma
    }

    fn sample<R: Rng + ?Sized>(&self, rng: &mut R) -> f64 {
        self.mu + self.sigma * standard_normal(rng)
    }
}

/// Acklam's inverse normal CDF with one Halley refinement.
fn inverse_normal_cdf(p: f64) -> f64 {
    const A: [f64; 6] = [
        -3.969_683_028_665_376e1,
        2.209_460_984_245_205e2,
        -2.759_285_104_469_687e2,
        1.383_577_518_672_69e2,
        -3.066_479_806_614_716e1,
        2.506_628_277_459_239,
    ];
    const B: [f64; 5] = [
        -5.447_609_879_822_406e1,
        1.615_858_368_580_409e2,
        -1.556_989_798_598_866e2,
        6.680_131_188_771_972e1,
        -1.328_068_155_288_572e1,
    ];
    const C: [f64; 6] = [
        -7.784_894_002_430_293e-3,
        -3.223_964_580_411_365e-1,
        -2.400_758_277_161_838,
        -2.549_732_539_343_734,
        4.374_664_141_464_968,
        2.938_163_982_698_783,
    ];
    const D: [f64; 4] = [
        7.784_695_709_041_462e-3,
        3.224_671_290_700_398e-1,
        2.445_134_137_142_996,
        3.754_408_661_907_416,
    ];
    const P_LOW: f64 = 0.024_25;
    let x = if p < P_LOW {
        let q = (-2.0 * p.ln()).sqrt();
        (((((C[0] * q + C[1]) * q + C[2]) * q + C[3]) * q + C[4]) * q + C[5])
            / ((((D[0] * q + D[1]) * q + D[2]) * q + D[3]) * q + 1.0)
    } else if p <= 1.0 - P_LOW {
        let q = p - 0.5;
        let r = q * q;
        (((((A[0] * r + A[1]) * r + A[2]) * r + A[3]) * r + A[4]) * r + A[5]) * q
            / (((((B[0] * r + B[1]) * r + B[2]) * r + B[3]) * r + B[4]) * r + 1.0)
    } else {
        let q = (-2.0 * (1.0 - p).ln()).sqrt();
        -(((((C[0] * q + C[1]) * q + C[2]) * q + C[3]) * q + C[4]) * q + C[5])
            / ((((D[0] * q + D[1]) * q + D[2]) * q + D[3]) * q + 1.0)
    };
    // Halley refinement against the exact CDF.
    let e = 0.5 * erfc(-x / SQRT_2).unwrap_or(0.0) - p;
    let u = e * (2.0 * PI).sqrt() * (0.5 * x * x).exp();
    x - u / (1.0 + 0.5 * x * u)
}

// ---------------------------------------------------------------------------
// Student's t
// ---------------------------------------------------------------------------

/// Student's t distribution with `df` degrees of freedom.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StudentT {
    /// Degrees of freedom (> 0).
    pub df: f64,
}

impl StudentT {
    /// Build a t distribution.
    ///
    /// # Errors
    ///
    /// [`Error::Domain`] unless `df > 0`.
    pub fn new(df: f64) -> Result<Self> {
        if !df.is_finite() {
            return Err(Error::NonFinite {
                what: "StudentT::new",
            });
        }
        if df <= 0.0 {
            return Err(Error::Domain {
                what: "StudentT::df",
                value: df,
            });
        }
        Ok(Self { df })
    }
}

impl StudentT {
    /// One tail of the t distribution, choosing the stable incomplete-beta
    /// argument.
    ///
    /// The upper tail is `½ I_{v/(v+x²)}(v/2, ½)`. When `x` is small the first
    /// argument is close to 1, and forming it as `v/(v+x²)` makes the
    /// continued fraction's `1 - x` lose about ten digits at one million
    /// degrees of freedom. There the complement `½(1 - I_{x²/(v+x²)}(½, v/2))`
    /// keeps the small argument exact; for a far tail the direct form is used,
    /// where the subtraction would cancel instead.
    fn tail(self, x: f64) -> f64 {
        if x.is_nan() {
            return f64::NAN;
        }
        if !x.is_finite() {
            return 0.0;
        }
        let v = self.df;
        let a = 0.5 * v;
        // `x²/(v+x²)` is formed directly; `1 - v/(v+x²)` would lose about ten
        // digits at a million degrees of freedom. The incomplete beta is then
        // evaluated on whichever side keeps its argument small.
        let small = x * x / (v + x * x);
        let scaled = v / (v + x * x);
        let lower = if scaled < beta_branch_point(a, 0.5) {
            betainc(a, 0.5, scaled).unwrap_or(0.0)
        } else {
            1.0 - betainc(0.5, a, small).unwrap_or(0.0)
        };
        0.5 * lower
    }
}

impl Continuous for StudentT {
    fn pdf(&self, x: f64) -> f64 {
        let v = self.df;
        let lg = ln_gamma(0.5 * (v + 1.0)).unwrap_or(f64::NEG_INFINITY)
            - ln_gamma(0.5 * v).unwrap_or(f64::NEG_INFINITY);
        (lg - 0.5 * (v * PI).ln()).exp() * (1.0 + x * x / v).powf(-0.5 * (v + 1.0))
    }

    fn cdf(&self, x: f64) -> f64 {
        let tail = self.tail(x);
        if x <= 0.0 { tail } else { 1.0 - tail }
    }

    fn sf(&self, x: f64) -> f64 {
        let tail = self.tail(x);
        if x >= 0.0 { tail } else { 1.0 - tail }
    }

    fn ppf(&self, p: f64) -> Result<f64> {
        if p.is_nan() || !(0.0..=1.0).contains(&p) {
            return Err(Error::Domain {
                what: "StudentT::ppf",
                value: p,
            });
        }
        if p == 0.0 {
            return Ok(f64::NEG_INFINITY);
        }
        if p == 1.0 {
            return Ok(f64::INFINITY);
        }
        if (p - 0.5).abs() < 1e-16 {
            return Ok(0.0);
        }
        // The CDF is increasing on the whole line, so a plain safeguarded
        // bisection works for both tails; the bracket expands as needed.
        ppf_bisect(&|x| self.cdf(x), p, -100.0, 100.0)
    }

    fn mean(&self) -> f64 {
        if self.df > 1.0 { 0.0 } else { f64::NAN }
    }

    fn variance(&self) -> f64 {
        if self.df > 2.0 {
            self.df / (self.df - 2.0)
        } else if self.df > 1.0 {
            f64::INFINITY
        } else {
            f64::NAN
        }
    }

    fn sample<R: Rng + ?Sized>(&self, rng: &mut R) -> f64 {
        let z = standard_normal(rng);
        let g = Gamma {
            shape: 0.5 * self.df,
            rate: 0.5,
        };
        z / (g.sample(rng) / self.df).sqrt()
    }
}

// ---------------------------------------------------------------------------
// Chi-squared
// ---------------------------------------------------------------------------

/// Chi-squared distribution with `k` degrees of freedom.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ChiSquared {
    /// Degrees of freedom (> 0).
    pub k: f64,
}

impl ChiSquared {
    /// Build a chi-squared distribution.
    ///
    /// # Errors
    ///
    /// [`Error::Domain`] unless `k > 0`.
    pub fn new(k: f64) -> Result<Self> {
        if !k.is_finite() {
            return Err(Error::NonFinite {
                what: "ChiSquared::new",
            });
        }
        if k <= 0.0 {
            return Err(Error::Domain {
                what: "ChiSquared::k",
                value: k,
            });
        }
        Ok(Self { k })
    }
}

impl Continuous for ChiSquared {
    fn pdf(&self, x: f64) -> f64 {
        if x < 0.0 {
            return 0.0;
        }
        let half = 0.5 * self.k;
        if x == 0.0 {
            return if half < 1.0 {
                f64::INFINITY
            } else if (half - 1.0).abs() < 1e-15 {
                0.5
            } else {
                0.0
            };
        }
        let lg = ln_gamma(half).unwrap_or(f64::INFINITY);
        (-0.5 * x + (half - 1.0) * x.ln() - half * 2.0f64.ln() - lg).exp()
    }

    fn cdf(&self, x: f64) -> f64 {
        if x.is_nan() {
            return f64::NAN;
        }
        if x <= 0.0 {
            return 0.0;
        }
        if x.is_infinite() {
            return 1.0;
        }
        gammainc_p(0.5 * self.k, 0.5 * x).unwrap_or(0.0)
    }

    fn sf(&self, x: f64) -> f64 {
        if x.is_nan() {
            return f64::NAN;
        }
        if x <= 0.0 {
            return 1.0;
        }
        if x.is_infinite() {
            return 0.0;
        }
        gammainc_q(0.5 * self.k, 0.5 * x).unwrap_or(0.0)
    }

    fn ppf(&self, p: f64) -> Result<f64> {
        if p == 0.0 {
            return Ok(0.0);
        }
        if p == 1.0 {
            return Ok(f64::INFINITY);
        }
        ppf_bisect(&|x| self.cdf(x), p, 0.0, 10.0 + 10.0 * self.k)
    }

    fn mean(&self) -> f64 {
        self.k
    }

    fn variance(&self) -> f64 {
        2.0 * self.k
    }

    fn sample<R: Rng + ?Sized>(&self, rng: &mut R) -> f64 {
        let g = Gamma {
            shape: 0.5 * self.k,
            rate: 0.5,
        };
        g.sample(rng)
    }
}

// ---------------------------------------------------------------------------
// F
// ---------------------------------------------------------------------------

/// Snedecor's F distribution with `d1` (numerator) and `d2` (denominator)
/// degrees of freedom.
///
/// The distribution of `(U / d1) / (V / d2)` for independent chi-squared `U`
/// and `V`. Its upper tail is the p-value of an F statistic, which is why
/// [`sf`](Continuous::sf) evaluates the incomplete beta function directly
/// instead of subtracting from 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FisherF {
    /// Numerator degrees of freedom (> 0).
    pub d1: f64,
    /// Denominator degrees of freedom (> 0).
    pub d2: f64,
}

impl FisherF {
    /// Build an F distribution.
    ///
    /// # Errors
    ///
    /// [`Error::Domain`] unless both degrees of freedom are positive;
    /// [`Error::NonFinite`] for NaN/inf.
    pub fn new(d1: f64, d2: f64) -> Result<Self> {
        if !d1.is_finite() || !d2.is_finite() {
            return Err(Error::NonFinite {
                what: "FisherF::new",
            });
        }
        if d1 <= 0.0 || d2 <= 0.0 {
            return Err(Error::Domain {
                what: "FisherF degrees of freedom",
                value: if d1 <= 0.0 { d1 } else { d2 },
            });
        }
        Ok(Self { d1, d2 })
    }
}

impl Continuous for FisherF {
    fn pdf(&self, x: f64) -> f64 {
        if x.is_nan() {
            return f64::NAN;
        }
        if x < 0.0 || x.is_infinite() {
            return 0.0;
        }
        let (a, b) = (0.5 * self.d1, 0.5 * self.d2);
        if x == 0.0 {
            return if self.d1 < 2.0 {
                f64::INFINITY
            } else if self.d1 == 2.0 {
                1.0
            } else {
                0.0
            };
        }
        let lb = ln_beta(a, b).unwrap_or(f64::INFINITY);
        let log = a * (self.d1 / self.d2).ln() + (a - 1.0) * x.ln()
            - lb
            - (a + b) * (1.0 + self.d1 * x / self.d2).ln();
        log.exp()
    }

    fn cdf(&self, x: f64) -> f64 {
        if x.is_nan() {
            return f64::NAN;
        }
        if x <= 0.0 {
            return 0.0;
        }
        if x.is_infinite() {
            return 1.0;
        }
        let a = 0.5 * self.d1;
        let b = 0.5 * self.d2;
        // `d1 * x` can overflow for a finite but huge statistic; the limit is 1.
        let scaled = if (self.d1 * x).is_finite() {
            let z = self.d1 * x;
            z / (z + self.d2)
        } else {
            1.0
        };
        betainc(a, b, scaled).unwrap_or(0.0)
    }

    fn sf(&self, x: f64) -> f64 {
        if x.is_nan() {
            return f64::NAN;
        }
        if x <= 0.0 {
            return 1.0;
        }
        if x.is_infinite() {
            return 0.0;
        }
        let a = 0.5 * self.d1;
        let b = 0.5 * self.d2;
        // 1 - I_y(a, b) = I_{1-y}(b, a), with y = d1 x / (d1 x + d2).
        let denominator = self.d2 + self.d1 * x;
        let complement = if denominator.is_finite() {
            self.d2 / denominator
        } else {
            0.0
        };
        betainc(b, a, complement).unwrap_or(0.0)
    }

    fn ppf(&self, p: f64) -> Result<f64> {
        if p.is_nan() || !(0.0..=1.0).contains(&p) {
            return Err(Error::Domain {
                what: "FisherF::ppf",
                value: p,
            });
        }
        if p == 0.0 {
            return Ok(0.0);
        }
        if p == 1.0 {
            return Ok(f64::INFINITY);
        }
        ppf_bisect(&|x| self.cdf(x), p, 0.0, 10.0)
    }

    fn mean(&self) -> f64 {
        if self.d2 > 2.0 {
            self.d2 / (self.d2 - 2.0)
        } else {
            f64::INFINITY
        }
    }

    fn variance(&self) -> f64 {
        if self.d2 > 4.0 {
            let numerator = 2.0 * self.d2 * self.d2 * (self.d1 + self.d2 - 2.0);
            let denominator = self.d1 * (self.d2 - 2.0).powi(2) * (self.d2 - 4.0);
            numerator / denominator
        } else {
            f64::INFINITY
        }
    }

    fn sample<R: Rng + ?Sized>(&self, rng: &mut R) -> f64 {
        let numerator = ChiSquared { k: self.d1 }.sample(rng) / self.d1;
        let denominator = ChiSquared { k: self.d2 }.sample(rng) / self.d2;
        numerator / denominator
    }
}

// ---------------------------------------------------------------------------
// Gamma
// ---------------------------------------------------------------------------

/// Gamma distribution with shape `a` and rate `b` (scale `1/b`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gamma {
    /// Shape parameter (> 0).
    pub shape: f64,
    /// Rate parameter (> 0).
    pub rate: f64,
}

impl Gamma {
    /// Build a gamma distribution.
    ///
    /// # Errors
    ///
    /// [`Error::Domain`] unless both parameters are positive.
    pub fn new(shape: f64, rate: f64) -> Result<Self> {
        if !shape.is_finite() || !rate.is_finite() {
            return Err(Error::NonFinite { what: "Gamma::new" });
        }
        if shape <= 0.0 || rate <= 0.0 {
            return Err(Error::Domain {
                what: "Gamma parameters",
                value: if shape <= 0.0 { shape } else { rate },
            });
        }
        Ok(Self { shape, rate })
    }
}

impl Continuous for Gamma {
    fn pdf(&self, x: f64) -> f64 {
        if x < 0.0 {
            return 0.0;
        }
        if x == 0.0 {
            return if self.shape < 1.0 {
                f64::INFINITY
            } else if (self.shape - 1.0).abs() < 1e-15 {
                self.rate
            } else {
                0.0
            };
        }
        let lg = ln_gamma(self.shape).unwrap_or(f64::INFINITY);
        (self.shape * self.rate.ln() + (self.shape - 1.0) * x.ln() - self.rate * x - lg).exp()
    }

    fn cdf(&self, x: f64) -> f64 {
        if x.is_nan() {
            return f64::NAN;
        }
        if x <= 0.0 {
            return 0.0;
        }
        if x.is_infinite() {
            return 1.0;
        }
        gammainc_p(self.shape, self.rate * x).unwrap_or(0.0)
    }

    fn sf(&self, x: f64) -> f64 {
        if x.is_nan() {
            return f64::NAN;
        }
        if x <= 0.0 {
            return 1.0;
        }
        if x.is_infinite() {
            return 0.0;
        }
        gammainc_q(self.shape, self.rate * x).unwrap_or(0.0)
    }

    fn ppf(&self, p: f64) -> Result<f64> {
        if p == 0.0 {
            return Ok(0.0);
        }
        if p == 1.0 {
            return Ok(f64::INFINITY);
        }
        let hi = (self.shape / self.rate) * 10.0 + 1.0 / self.rate;
        ppf_bisect(&|x| self.cdf(x), p, 0.0, hi)
    }

    fn mean(&self) -> f64 {
        self.shape / self.rate
    }

    fn variance(&self) -> f64 {
        self.shape / (self.rate * self.rate)
    }

    fn sample<R: Rng + ?Sized>(&self, rng: &mut R) -> f64 {
        // Marsaglia–Tsang.
        let mut shape = self.shape;
        let mut boost = 1.0;
        if shape < 1.0 {
            shape += 1.0;
            boost = (1.0 - rng.random::<f64>()).powf(1.0 / self.shape);
        }
        let d = shape - 1.0 / 3.0;
        let c = 1.0 / (9.0 * d).sqrt();
        loop {
            let x = standard_normal(rng);
            let v = (1.0 + c * x).powi(3);
            if v <= 0.0 {
                continue;
            }
            let u: f64 = rng.random();
            if u < 1.0 - 0.033_1 * x.powi(4) {
                return d * v * boost / self.rate;
            }
            if u.ln() < 0.5 * x * x + d * (1.0 - v + v.ln()) {
                return d * v * boost / self.rate;
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Beta
// ---------------------------------------------------------------------------

/// Beta distribution on `(0, 1)` with shape parameters `a`, `b`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Beta {
    /// First shape parameter (> 0).
    pub a: f64,
    /// Second shape parameter (> 0).
    pub b: f64,
}

impl Beta {
    /// Build a beta distribution.
    ///
    /// # Errors
    ///
    /// [`Error::Domain`] unless both shapes are positive.
    pub fn new(a: f64, b: f64) -> Result<Self> {
        if !a.is_finite() || !b.is_finite() {
            return Err(Error::NonFinite { what: "Beta::new" });
        }
        if a <= 0.0 || b <= 0.0 {
            return Err(Error::Domain {
                what: "Beta parameters",
                value: if a <= 0.0 { a } else { b },
            });
        }
        Ok(Self { a, b })
    }
}

impl Continuous for Beta {
    fn pdf(&self, x: f64) -> f64 {
        if !(0.0..=1.0).contains(&x) {
            return 0.0;
        }
        let lb = ln_beta(self.a, self.b).unwrap_or(f64::INFINITY);
        let log = (self.a - 1.0) * x.ln() + (self.b - 1.0) * (1.0 - x).ln() - lb;
        if log.is_finite() { log.exp() } else { 0.0 }
    }

    fn cdf(&self, x: f64) -> f64 {
        if x.is_nan() {
            return f64::NAN;
        }
        if x <= 0.0 {
            return 0.0;
        }
        if x >= 1.0 {
            return 1.0;
        }
        betainc(self.a, self.b, x).unwrap_or(0.0)
    }

    fn sf(&self, x: f64) -> f64 {
        if x.is_nan() {
            return f64::NAN;
        }
        if x <= 0.0 {
            return 1.0;
        }
        if x >= 1.0 {
            return 0.0;
        }
        betainc_q(self.a, self.b, x).unwrap_or(0.0)
    }

    fn ppf(&self, p: f64) -> Result<f64> {
        if p == 0.0 {
            return Ok(0.0);
        }
        if p == 1.0 {
            return Ok(1.0);
        }
        ppf_bisect(&|x| self.cdf(x), p, 0.0, 1.0)
    }

    fn mean(&self) -> f64 {
        self.a / (self.a + self.b)
    }

    fn variance(&self) -> f64 {
        let s = self.a + self.b;
        self.a * self.b / (s * s * (s + 1.0))
    }

    fn sample<R: Rng + ?Sized>(&self, rng: &mut R) -> f64 {
        let ga = Gamma {
            shape: self.a,
            rate: 1.0,
        };
        let gb = Gamma {
            shape: self.b,
            rate: 1.0,
        };
        let (x, y) = (ga.sample(rng), gb.sample(rng));
        x / (x + y)
    }
}

// ---------------------------------------------------------------------------
// Uniform
// ---------------------------------------------------------------------------

/// Continuous uniform distribution on `[a, b]`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Uniform {
    /// Lower bound.
    pub a: f64,
    /// Upper bound (> `a`).
    pub b: f64,
}

impl Uniform {
    /// Build a uniform distribution.
    ///
    /// # Errors
    ///
    /// [`Error::InvalidBounds`] unless `a < b`.
    pub fn new(a: f64, b: f64) -> Result<Self> {
        if !a.is_finite() || !b.is_finite() {
            return Err(Error::NonFinite {
                what: "Uniform::new",
            });
        }
        if a >= b {
            return Err(Error::InvalidBounds { a, b });
        }
        Ok(Self { a, b })
    }
}

impl Continuous for Uniform {
    fn pdf(&self, x: f64) -> f64 {
        if x < self.a || x > self.b {
            0.0
        } else {
            1.0 / (self.b - self.a)
        }
    }

    fn cdf(&self, x: f64) -> f64 {
        if x <= self.a {
            0.0
        } else if x >= self.b {
            1.0
        } else {
            (x - self.a) / (self.b - self.a)
        }
    }

    fn ppf(&self, p: f64) -> Result<f64> {
        if p.is_nan() || !(0.0..=1.0).contains(&p) {
            return Err(Error::Domain {
                what: "Uniform::ppf",
                value: p,
            });
        }
        Ok(self.a + p * (self.b - self.a))
    }

    fn mean(&self) -> f64 {
        0.5 * (self.a + self.b)
    }

    fn variance(&self) -> f64 {
        (self.b - self.a).powi(2) / 12.0
    }

    fn sample<R: Rng + ?Sized>(&self, rng: &mut R) -> f64 {
        self.a + (self.b - self.a) * rng.random::<f64>()
    }
}

// ---------------------------------------------------------------------------
// Poisson
// ---------------------------------------------------------------------------

/// Poisson distribution with rate `lambda`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Poisson {
    /// Rate (> 0).
    pub lambda: f64,
}

impl Poisson {
    /// Build a Poisson distribution.
    ///
    /// # Errors
    ///
    /// [`Error::Domain`] unless `lambda > 0`.
    pub fn new(lambda: f64) -> Result<Self> {
        if !lambda.is_finite() {
            return Err(Error::NonFinite {
                what: "Poisson::new",
            });
        }
        if lambda <= 0.0 {
            return Err(Error::Domain {
                what: "Poisson::lambda",
                value: lambda,
            });
        }
        Ok(Self { lambda })
    }
}

impl Discrete for Poisson {
    fn pmf(&self, k: u64) -> f64 {
        let lg = ln_gamma(k as f64 + 1.0).unwrap_or(f64::INFINITY);
        (-self.lambda + k as f64 * self.lambda.ln() - lg).exp()
    }

    fn cdf(&self, k: u64) -> f64 {
        // P(X ≤ k) = Q(k+1, λ)
        gammainc_q(k as f64 + 1.0, self.lambda).unwrap_or(0.0)
    }

    fn mean(&self) -> f64 {
        self.lambda
    }

    fn variance(&self) -> f64 {
        self.lambda
    }

    /// Sampling uses Knuth's product method for `λ < 30` and a normal
    /// approximation (rounded, non-negative) above that. Documented
    /// approximation; exact inversion is a 0.2 item.
    fn sample<R: Rng + ?Sized>(&self, rng: &mut R) -> u64 {
        if self.lambda < 30.0 {
            let l = (-self.lambda).exp();
            let mut k = 0u64;
            let mut p = 1.0;
            loop {
                p *= rng.random::<f64>();
                if p <= l {
                    return k;
                }
                k += 1;
                if k > 10_000 {
                    return k;
                }
            }
        }
        // The loop above diverges, so this line is only reached for large λ.
        let z = standard_normal(rng);
        (self.lambda + self.lambda.sqrt() * z).round().max(0.0) as u64
    }
}

// ---------------------------------------------------------------------------
// Binomial
// ---------------------------------------------------------------------------

/// Binomial distribution with `n` trials and success probability `p`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Binomial {
    /// Number of trials.
    pub n: u64,
    /// Success probability in `[0, 1]`.
    pub p: f64,
}

impl Binomial {
    /// Build a binomial distribution.
    ///
    /// # Errors
    ///
    /// [`Error::Domain`] unless `n > 0` and `p ∈ [0, 1]`.
    pub fn new(n: u64, p: f64) -> Result<Self> {
        if !p.is_finite() {
            return Err(Error::NonFinite {
                what: "Binomial::new",
            });
        }
        if n == 0 || !(0.0..=1.0).contains(&p) {
            return Err(Error::Domain {
                what: "Binomial parameters",
                value: p,
            });
        }
        Ok(Self { n, p })
    }
}

impl Discrete for Binomial {
    fn pmf(&self, k: u64) -> f64 {
        if k > self.n {
            return 0.0;
        }
        if self.p == 0.0 {
            return if k == 0 { 1.0 } else { 0.0 };
        }
        if self.p == 1.0 {
            return if k == self.n { 1.0 } else { 0.0 };
        }
        let lg = |v: f64| ln_gamma(v).unwrap_or(f64::INFINITY);
        let log = lg(self.n as f64 + 1.0) - lg(k as f64 + 1.0) - lg((self.n - k) as f64 + 1.0)
            + k as f64 * self.p.ln()
            + (self.n - k) as f64 * (1.0 - self.p).ln();
        log.exp()
    }

    fn cdf(&self, k: u64) -> f64 {
        if k >= self.n {
            return 1.0;
        }
        if self.p == 0.0 {
            return 1.0;
        }
        if self.p == 1.0 {
            return 0.0;
        }
        // P(X ≤ k) = I_{1-p}(n-k, k+1)
        betainc((self.n - k) as f64, k as f64 + 1.0, 1.0 - self.p).unwrap_or(0.0)
    }

    fn mean(&self) -> f64 {
        self.n as f64 * self.p
    }

    fn variance(&self) -> f64 {
        self.n as f64 * self.p * (1.0 - self.p)
    }

    /// Exact Bernoulli summation for `n ≤ 2000`, normal approximation above.
    fn sample<R: Rng + ?Sized>(&self, rng: &mut R) -> u64 {
        if self.n <= 2000 {
            (0..self.n).filter(|_| rng.random::<f64>() < self.p).count() as u64
        } else {
            let mu = self.mean();
            let sd = self.variance().sqrt();
            let z = standard_normal(rng);
            (mu + sd * z).round().clamp(0.0, self.n as f64) as u64
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rand::SeedableRng;

    fn close(a: f64, b: f64, tol: f64) -> bool {
        (a - b).abs() <= tol * b.abs().max(1.0)
    }

    fn close_rel(a: f64, b: f64, tol: f64) -> bool {
        (a - b).abs() <= tol * b.abs()
    }

    #[test]
    fn normal_reference_values() {
        let n = Normal::standard();
        assert!(close(n.cdf(0.0), 0.5, 1e-15));
        assert!(close(n.cdf(1.96), 0.975_002_104_851_779_5, 1e-14));
        assert!(close(n.cdf(-1.0), 0.158_655_253_931_457_05, 1e-14));
        assert!(close(n.pdf(0.0), FRAC_1_SQRT_2PI, 1e-15));
        assert!(close(n.ppf(0.975).unwrap(), 1.959_963_984_540_054, 1e-11));
        assert!(close(n.ppf(0.5).unwrap(), 0.0, 1e-12));
        assert!(close(
            n.ppf(0.001).unwrap(),
            -3.090_232_306_167_813_6,
            1e-10
        ));
    }

    #[test]
    fn normal_ppf_cdf_roundtrip() {
        let n = Normal::new(2.0, 0.5).unwrap();
        for p in [0.001, 0.05, 0.3, 0.5, 0.7, 0.95, 0.999] {
            let x = n.ppf(p).unwrap();
            assert!(close(n.cdf(x), p, 1e-11), "p = {p}, x = {x}");
        }
    }

    #[test]
    fn student_t_reference_values() {
        let t = StudentT::new(10.0).unwrap();
        assert!(close(t.ppf(0.975).unwrap(), 2.228_138_851_986_274_4, 1e-7));
        assert!(close(t.cdf(2.228_138_851_986_274_4), 0.975, 1e-10));
        assert!(close(t.cdf(0.0), 0.5, 1e-15));
        assert!(close(t.pdf(0.0), 0.389_108_383_966_031_04, 1e-12));
        let t1 = StudentT::new(1.0).unwrap(); // Cauchy
        assert!(close(t1.cdf(1.0), 0.75, 1e-12));
    }

    #[test]
    fn chi_squared_reference_values() {
        let c = ChiSquared::new(3.0).unwrap();
        assert!(close(c.cdf(7.814_727_903_251_179), 0.95, 1e-10));
        assert!(close(c.ppf(0.95).unwrap(), 7.814_727_903_251_179, 1e-6));
        assert!(close(c.cdf(0.0), 0.0, 1e-15));
        assert!(close(c.mean(), 3.0, 1e-15));
    }

    #[test]
    fn f_reference_values() {
        let f = FisherF::new(3.0, 10.0).unwrap();
        assert!(close(f.cdf(3.708), 0.949_991_218_395_457_7, 1e-12));
        assert!(close(f.sf(3.708), 0.050_008_781_604_542_42, 1e-12));
        assert!(close(FisherF::new(1.0, 1.0).unwrap().sf(1.0), 0.5, 1e-14));
        assert!(close(FisherF::new(2.0, 10.0).unwrap().pdf(0.0), 1.0, 1e-15));
        assert!(close(
            FisherF::new(10.0, 5.0).unwrap().ppf(0.95).unwrap(),
            4.735_063_069_693_42,
            1e-7
        ));
        assert!(close(FisherF::new(3.0, 10.0).unwrap().mean(), 1.25, 1e-15));
        assert_eq!(FisherF::new(3.0, 2.0).unwrap().mean(), f64::INFINITY);
        assert_eq!(FisherF::new(3.0, 4.0).unwrap().variance(), f64::INFINITY);
    }

    #[test]
    fn survival_functions_are_complements_in_the_body() {
        let cases = [
            (
                Normal::new(1.0, 2.0).unwrap().cdf(0.5),
                Normal::new(1.0, 2.0).unwrap().sf(0.5),
            ),
            (
                StudentT::new(10.0).unwrap().cdf(2.0),
                StudentT::new(10.0).unwrap().sf(2.0),
            ),
            (
                ChiSquared::new(3.0).unwrap().cdf(4.0),
                ChiSquared::new(3.0).unwrap().sf(4.0),
            ),
            (
                Gamma::new(2.0, 1.5).unwrap().cdf(1.0),
                Gamma::new(2.0, 1.5).unwrap().sf(1.0),
            ),
            (
                Beta::new(2.0, 3.0).unwrap().cdf(0.4),
                Beta::new(2.0, 3.0).unwrap().sf(0.4),
            ),
            (
                FisherF::new(3.0, 10.0).unwrap().cdf(2.0),
                FisherF::new(3.0, 10.0).unwrap().sf(2.0),
            ),
        ];
        for (cdf, sf) in cases {
            assert!((cdf + sf - 1.0).abs() < 1e-14, "cdf {cdf} + sf {sf}");
        }
    }

    #[test]
    fn survival_functions_keep_small_tails_positive() {
        // `1 - cdf` would round each of these to zero or flood them with
        // cancellation error; the direct tails stay relative-accurate.
        assert!(close_rel(
            Normal::standard().sf(10.0),
            7.619_853_024_160_474e-24,
            1e-12
        ));
        assert!(close_rel(
            ChiSquared::new(2.0).unwrap().sf(100.0),
            1.928_749_847_963_918_3e-22,
            1e-12
        ));
        assert!(close_rel(
            FisherF::new(3.0, 10.0).unwrap().sf(100.0),
            9.327_525_286_716_792e-8,
            1e-12
        ));
        assert!(StudentT::new(10.0).unwrap().sf(10.0) > 0.0);
        assert!(Gamma::new(2.0, 1.0).unwrap().sf(100.0) > 0.0);
        assert!(Beta::new(2.0, 3.0).unwrap().sf(0.999_999) > 0.0);
    }

    #[test]
    fn non_finite_inputs_are_nan_and_infinite_limits_are_correct() {
        let normal = Normal::standard();
        assert!(normal.cdf(f64::NAN).is_nan());
        assert!(normal.sf(f64::NAN).is_nan());
        assert_eq!(normal.cdf(f64::INFINITY), 1.0);
        assert_eq!(normal.cdf(f64::NEG_INFINITY), 0.0);
        assert_eq!(normal.sf(f64::INFINITY), 0.0);
        assert_eq!(normal.sf(f64::NEG_INFINITY), 1.0);

        let chi = ChiSquared::new(3.0).unwrap();
        assert!(chi.cdf(f64::NAN).is_nan());
        assert!(chi.sf(f64::NAN).is_nan());
        assert_eq!(chi.cdf(f64::INFINITY), 1.0);
        assert_eq!(chi.sf(f64::INFINITY), 0.0);

        let gamma = Gamma::new(2.0, 1.0).unwrap();
        assert!(gamma.cdf(f64::NAN).is_nan());
        assert!(gamma.sf(f64::NAN).is_nan());
        assert_eq!(gamma.cdf(f64::INFINITY), 1.0);
        assert_eq!(gamma.sf(f64::INFINITY), 0.0);

        let beta = Beta::new(2.0, 3.0).unwrap();
        assert!(beta.cdf(f64::NAN).is_nan());
        assert!(beta.sf(f64::NAN).is_nan());
        assert_eq!(beta.cdf(f64::INFINITY), 1.0);
        assert_eq!(beta.sf(f64::NEG_INFINITY), 1.0);

        let f = FisherF::new(3.0, 10.0).unwrap();
        assert!(f.pdf(f64::NAN).is_nan());
        assert!(f.cdf(f64::NAN).is_nan());
        assert!(f.sf(f64::NAN).is_nan());
        assert_eq!(f.cdf(f64::NEG_INFINITY), 0.0);
        assert_eq!(f.sf(f64::NEG_INFINITY), 1.0);
        assert_eq!(f.cdf(f64::INFINITY), 1.0);
        assert_eq!(f.sf(f64::INFINITY), 0.0);
        assert_eq!(f.cdf(1.0e308), 1.0);
        assert_eq!(f.sf(1.0e308), 0.0);

        let t = StudentT::new(10.0).unwrap();
        assert!(t.cdf(f64::NAN).is_nan());
        assert!(t.sf(f64::NAN).is_nan());
        assert_eq!(t.cdf(f64::INFINITY), 1.0);
        assert_eq!(t.sf(f64::INFINITY), 0.0);
    }

    #[test]
    fn gamma_reference_values() {
        let g = Gamma::new(2.0, 1.0).unwrap();
        assert!(close(g.cdf(3.0), 0.800_851_726_528_544_2, 1e-13));
        assert!(close(g.pdf(1.0), 0.367_879_441_171_442_33, 1e-13));
        assert!(close(g.mean(), 2.0, 1e-15));
        let g2 = Gamma::new(0.5, 2.0).unwrap();
        assert!(close(g2.ppf(0.5).unwrap(), 0.113_734_105_779_893_2, 1e-8));
    }

    #[test]
    fn beta_reference_values() {
        let b = Beta::new(2.0, 3.0).unwrap();
        assert!(close(b.cdf(0.5), 0.6875, 1e-14));
        assert!(close(b.pdf(0.5), 1.5, 1e-13));
        assert!(close(b.ppf(0.6875).unwrap(), 0.5, 1e-10));
        assert!(close(b.mean(), 0.4, 1e-15));
    }

    #[test]
    fn uniform_closed_form() {
        let u = Uniform::new(0.0, 2.0).unwrap();
        assert!(close(u.cdf(1.0), 0.5, 1e-15));
        assert!(close(u.ppf(0.25).unwrap(), 0.5, 1e-15));
        assert!(close(u.pdf(3.0), 0.0, 1e-15));
        assert!(Uniform::new(2.0, 2.0).is_err());
    }

    #[test]
    fn poisson_reference_values() {
        let p = Poisson::new(3.0).unwrap();
        assert!(close(p.pmf(0), 0.049_787_068_367_863_944, 1e-14));
        assert!(close(p.cdf(2), 0.423_190_081_126_843_5, 1e-12));
        assert!(close(p.mean(), 3.0, 1e-15));
    }

    #[test]
    fn binomial_reference_values() {
        let b = Binomial::new(10, 0.3).unwrap();
        assert!(close(b.pmf(3), 0.266_827_932, 1e-12));
        assert!(close(b.cdf(3), 0.649_610_718_4, 1e-11));
        assert!(close(b.mean(), 3.0, 1e-15));
        assert!(close(b.cdf(10), 1.0, 1e-15));
    }

    #[test]
    fn sampling_is_seeded_and_in_support() {
        let mut rng = rand::rngs::StdRng::seed_from_u64(42);
        let n = Normal::new(0.0, 1.0).unwrap();
        let a: f64 = n.sample(&mut rng);
        let mut rng = rand::rngs::StdRng::seed_from_u64(42);
        let b: f64 = n.sample(&mut rng);
        assert_eq!(a, b, "sampling must be reproducible for a fixed seed");

        let mut rng = rand::rngs::StdRng::seed_from_u64(1);
        let u = Uniform::new(-2.0, 5.0).unwrap();
        for _ in 0..1000 {
            let v = u.sample(&mut rng);
            assert!((-2.0..=5.0).contains(&v));
        }
        let g = Gamma::new(0.4, 2.0).unwrap();
        for _ in 0..1000 {
            assert!(g.sample(&mut rng) > 0.0);
        }
        let be = Beta::new(0.5, 3.0).unwrap();
        for _ in 0..1000 {
            let v = be.sample(&mut rng);
            assert!((0.0..=1.0).contains(&v));
        }
        let po = Poisson::new(4.0).unwrap();
        for _ in 0..200 {
            assert!(po.sample(&mut rng) < 100);
        }
        let bi = Binomial::new(20, 0.25).unwrap();
        for _ in 0..200 {
            assert!(bi.sample(&mut rng) <= 20);
        }
    }

    #[test]
    fn moments_match_documented_values() {
        let t = StudentT::new(5.0).unwrap();
        assert!(close(t.variance(), 5.0 / 3.0, 1e-15));
        let c = ChiSquared::new(4.0).unwrap();
        assert!(close(c.variance(), 8.0, 1e-15));
        let g = Gamma::new(3.0, 2.0).unwrap();
        assert!(close(g.variance(), 0.75, 1e-15));
    }

    #[test]
    fn invalid_parameters_are_errors() {
        assert!(Normal::new(0.0, 0.0).is_err());
        assert!(Normal::new(f64::NAN, 1.0).is_err());
        assert!(StudentT::new(0.0).is_err());
        assert!(ChiSquared::new(-1.0).is_err());
        assert!(Gamma::new(1.0, -1.0).is_err());
        assert!(Beta::new(0.0, 1.0).is_err());
        assert!(Poisson::new(0.0).is_err());
        assert!(Binomial::new(0, 0.5).is_err());
        assert!(Binomial::new(5, 1.5).is_err());
        assert!(FisherF::new(0.0, 1.0).is_err());
        assert!(FisherF::new(1.0, f64::INFINITY).is_err());
        assert!(Normal::standard().ppf(1.5).is_err());
    }
}
