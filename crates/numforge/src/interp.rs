//! One-dimensional interpolation: linear/nearest/previous lookup, cubic splines
//! (natural, clamped, not-a-knot) and monotone PCHIP.
//!
//! ```
//! use numforge::interp::CubicSpline;
//!
//! let x = [0.0, 1.0, 2.0, 3.0, 4.0];
//! let y = [0.0, 1.0, 8.0, 27.0, 64.0]; // x^3
//! let s = CubicSpline::not_a_knot(&x, &y)?;
//! // A not-a-knot spline reproduces a cubic exactly.
//! for &xi in &[0.5, 1.7, 2.25, 3.9] {
//!     assert!((s.eval(xi)? - xi.powi(3)).abs() < 1e-10);
//! }
//! # Ok::<(), numforge::Error>(())
//! ```

use crate::util::{non_empty, same_len};
use crate::{Error, Result};

/// How [`Interp1d`] treats points between samples.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InterpKind {
    /// Piecewise linear.
    Linear,
    /// Nearest sample (ties round up).
    Nearest,
    /// Last sample at or before the query (step function, "previous").
    Previous,
}

/// Validated sample pairs: strictly increasing `x`, matching `y`.
fn validate(x: &[f64], y: &[f64]) -> Result<()> {
    non_empty(x, "x")?;
    same_len(x, y, "x", "y")?;
    for &v in x {
        if !v.is_finite() {
            return Err(Error::NonFinite { what: "x" });
        }
    }
    for &v in y {
        if !v.is_finite() {
            return Err(Error::NonFinite { what: "y" });
        }
    }
    for w in x.windows(2) {
        if w[1] <= w[0] {
            return Err(Error::Domain {
                what: "x (must be strictly increasing)",
                value: w[1],
            });
        }
    }
    Ok(())
}

/// Index of the interval containing `q`, assuming `x` is increasing.
fn locate(x: &[f64], q: f64) -> usize {
    // `partition_point` returns the first index whose value is > q.
    let idx = x.partition_point(|&v| v <= q);
    idx.saturating_sub(1).min(x.len() - 2)
}

/// Piecewise linear / nearest / previous interpolation.
#[derive(Clone, Debug)]
pub struct Interp1d {
    x: Vec<f64>,
    y: Vec<f64>,
    kind: InterpKind,
}

impl Interp1d {
    /// Build an interpolator. `x` must be strictly increasing.
    ///
    /// # Errors
    ///
    /// Empty or mismatched inputs, non-finite values, or a non-increasing `x`.
    pub fn new(x: &[f64], y: &[f64], kind: InterpKind) -> Result<Self> {
        validate(x, y)?;
        Ok(Self {
            x: x.to_vec(),
            y: y.to_vec(),
            kind,
        })
    }

    /// Sample abscissae.
    #[must_use]
    pub fn x(&self) -> &[f64] {
        &self.x
    }

    /// Sample ordinates.
    #[must_use]
    pub fn y(&self) -> &[f64] {
        &self.y
    }

    /// Interpolate at `q`.
    ///
    /// # Errors
    ///
    /// [`Error::Domain`] when `q` lies outside `[x[0], x[n-1]]` (no silent
    /// extrapolation), or is `NaN`.
    pub fn eval(&self, q: f64) -> Result<f64> {
        if q.is_nan() {
            return Err(Error::NonFinite { what: "q" });
        }
        let first = self.x[0];
        let last = self.x[self.x.len() - 1];
        if q < first || q > last {
            return Err(Error::Domain {
                what: "q (outside the sample range)",
                value: q,
            });
        }
        if self.x.len() == 1 || q == last {
            return Ok(self.y[self.x.len() - 1]);
        }
        let i = locate(&self.x, q);
        Ok(match self.kind {
            InterpKind::Linear => {
                let (x0, x1) = (self.x[i], self.x[i + 1]);
                let (y0, y1) = (self.y[i], self.y[i + 1]);
                y0 + (y1 - y0) * (q - x0) / (x1 - x0)
            }
            InterpKind::Nearest => {
                let (x0, x1) = (self.x[i], self.x[i + 1]);
                if q - x0 < x1 - q {
                    self.y[i]
                } else {
                    self.y[i + 1]
                }
            }
            InterpKind::Previous => self.y[i],
        })
    }

    /// Interpolate many points, stopping at the first error.
    ///
    /// # Errors
    ///
    /// As [`Self::eval`].
    pub fn eval_many(&self, qs: &[f64]) -> Result<Vec<f64>> {
        let mut out = Vec::with_capacity(qs.len());
        for &q in qs {
            out.push(self.eval(q)?);
        }
        Ok(out)
    }
}

/// Boundary condition for [`CubicSpline`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SplineBoundary {
    /// Zero second derivative at both ends (`y'' = 0`).
    Natural,
    /// Prescribed first derivative at both ends.
    Clamped {
        /// Derivative at the first sample.
        start: f64,
        /// Derivative at the last sample.
        end: f64,
    },
    /// Third derivative continuous at the second and second-to-last nodes.
    NotAKnot,
}

/// Thomas algorithm for a tridiagonal system.
///
/// `lower[0]` and `upper[n-1]` are ignored.
fn thomas(lower: &[f64], diag: &[f64], upper: &[f64], rhs: &[f64]) -> Option<Vec<f64>> {
    let n = diag.len();
    if n == 0 {
        return Some(Vec::new());
    }
    let mut c = vec![0.0; n];
    let mut d = vec![0.0; n];
    let mut b = diag[0];
    if b.abs() < 1e-300 {
        return None;
    }
    c[0] = upper[0] / b;
    d[0] = rhs[0] / b;
    for i in 1..n {
        b = diag[i] - lower[i] * c[i - 1];
        if b.abs() < 1e-300 {
            return None;
        }
        c[i] = if i + 1 < n { upper[i] / b } else { 0.0 };
        d[i] = (rhs[i] - lower[i] * d[i - 1]) / b;
    }
    let mut x = vec![0.0; n];
    x[n - 1] = d[n - 1];
    for i in (0..n - 1).rev() {
        x[i] = d[i] - c[i] * x[i + 1];
    }
    Some(x)
}

/// Value on one spline interval, with the interval passed by value so the
/// vectorised path can keep it in registers between queries.
#[inline]
fn interpolate(x0: f64, x1: f64, y0: f64, y1: f64, m0: f64, m1: f64, q: f64) -> f64 {
    let h = x1 - x0;
    let a = (x1 - q) / h;
    let b = (q - x0) / h;
    y0 * a + y1 * b + ((a * a * a - a) * m0 + (b * b * b - b) * m1) * h * h / 6.0
}

/// Cubic spline interpolant in second-derivative (`M`) form.
#[derive(Clone, Debug)]
pub struct CubicSpline {
    x: Vec<f64>,
    y: Vec<f64>,
    m: Vec<f64>,
    boundary: SplineBoundary,
}

impl CubicSpline {
    /// Build a spline with the given boundary condition.
    ///
    /// # Errors
    ///
    /// Fewer than three points, non-increasing `x`, or a singular system.
    /// [`SplineBoundary::NotAKnot`] needs at least four points.
    pub fn new(x: &[f64], y: &[f64], boundary: SplineBoundary) -> Result<Self> {
        validate(x, y)?;
        let n = x.len();
        if n < 3 {
            return Err(Error::Dimension {
                what: "a cubic spline needs at least 3 points",
            });
        }
        if boundary == SplineBoundary::NotAKnot && n < 4 {
            return Err(Error::Dimension {
                what: "not-a-knot needs at least 4 points",
            });
        }
        let h: Vec<f64> = x.windows(2).map(|w| w[1] - w[0]).collect();
        // Right-hand side of the interior equations.
        let d: Vec<f64> = (1..n - 1)
            .map(|i| 6.0 * ((y[i + 1] - y[i]) / h[i] - (y[i] - y[i - 1]) / h[i - 1]))
            .collect();

        let m: Vec<f64> = match boundary {
            SplineBoundary::Natural => {
                // Unknowns M1..M_{n-2}, with M0 = M_{n-1} = 0.
                let k = n - 2;
                let mut lower = vec![0.0; k];
                let mut diag = vec![0.0; k];
                let mut upper = vec![0.0; k];
                let mut rhs = vec![0.0; k];
                for i in 0..k {
                    // Interior node index i + 1.
                    lower[i] = if i > 0 { h[i] } else { 0.0 };
                    diag[i] = 2.0 * (h[i] + h[i + 1]);
                    // The last unknown is M_{n-2}; its upper neighbour is the
                    // natural boundary M_{n-1} = 0, so the coefficient drops.
                    upper[i] = if i + 2 < n - 1 { h[i + 1] } else { 0.0 };
                    rhs[i] = d[i];
                }
                let inner = thomas(&lower, &diag, &upper, &rhs).ok_or(Error::Singular)?;
                let mut full = vec![0.0; n];
                full[1..n - 1].copy_from_slice(&inner);
                full
            }
            SplineBoundary::Clamped { start, end } => {
                let mut lower = vec![0.0; n];
                let mut diag = vec![0.0; n];
                let mut upper = vec![0.0; n];
                let mut rhs = vec![0.0; n];
                diag[0] = 2.0;
                upper[0] = 1.0;
                rhs[0] = 6.0 / h[0] * ((y[1] - y[0]) / h[0] - start);
                for i in 1..n - 1 {
                    lower[i] = h[i - 1];
                    diag[i] = 2.0 * (h[i - 1] + h[i]);
                    upper[i] = h[i];
                    rhs[i] = d[i - 1];
                }
                lower[n - 1] = 1.0;
                diag[n - 1] = 2.0;
                rhs[n - 1] = 6.0 / h[n - 2] * (end - (y[n - 1] - y[n - 2]) / h[n - 2]);
                thomas(&lower, &diag, &upper, &rhs).ok_or(Error::Singular)?
            }
            SplineBoundary::NotAKnot => {
                // Unknowns M1..M_{n-2}; M0 and M_{n-1} are eliminated with the
                // third-derivative continuity equations at nodes 1 and n-2.
                let k = n - 2;
                let mut lower = vec![0.0; k];
                let mut diag = vec![0.0; k];
                let mut upper = vec![0.0; k];
                let mut rhs = vec![0.0; k];
                // Row for M1, after substituting M0.
                diag[0] = h[0] * (h[0] + h[1]) / h[1] + 2.0 * (h[0] + h[1]);
                upper[0] = h[1] - h[0] * h[0] / h[1];
                rhs[0] = d[0];
                for i in 1..k - 1 {
                    // Node i + 1.
                    lower[i] = h[i];
                    diag[i] = 2.0 * (h[i] + h[i + 1]);
                    upper[i] = h[i + 1];
                    rhs[i] = d[i];
                }
                // Row for M_{n-2}: the elimination collapses to a diagonal row.
                let last = k - 1;
                diag[last] = 3.0 * (h[n - 2] + h[n - 3]);
                upper[last] = 0.0;
                lower[last] = 0.0;
                rhs[last] = d[n - 3];
                let inner = thomas(&lower, &diag, &upper, &rhs).ok_or(Error::Singular)?;
                let mut full = vec![0.0; n];
                full[1..n - 1].copy_from_slice(&inner);
                // Recover the eliminated end second-derivatives.
                full[0] = ((h[0] + h[1]) * full[1] - h[0] * full[2]) / h[1];
                full[n - 1] =
                    ((h[n - 2] + h[n - 3]) * full[n - 2] - h[n - 3] * full[n - 3]) / h[n - 2];
                full
            }
        };
        Ok(Self {
            x: x.to_vec(),
            y: y.to_vec(),
            m,
            boundary,
        })
    }

    /// Natural spline (`y'' = 0` at both ends).
    ///
    /// # Errors
    ///
    /// As [`Self::new`].
    pub fn natural(x: &[f64], y: &[f64]) -> Result<Self> {
        Self::new(x, y, SplineBoundary::Natural)
    }

    /// Clamped spline with prescribed end derivatives.
    ///
    /// # Errors
    ///
    /// As [`Self::new`].
    pub fn clamped(x: &[f64], y: &[f64], start: f64, end: f64) -> Result<Self> {
        Self::new(x, y, SplineBoundary::Clamped { start, end })
    }

    /// Not-a-knot spline: the usual default when no end information is known.
    ///
    /// # Errors
    ///
    /// As [`Self::new`].
    pub fn not_a_knot(x: &[f64], y: &[f64]) -> Result<Self> {
        Self::new(x, y, SplineBoundary::NotAKnot)
    }

    /// The boundary condition in force.
    #[must_use]
    pub fn boundary(&self) -> SplineBoundary {
        self.boundary
    }

    /// Evaluate the spline at `q`.
    ///
    /// # Errors
    ///
    /// [`Error::Domain`] outside the sample range.
    pub fn eval(&self, q: f64) -> Result<f64> {
        Ok(self.value(self.index(q)?, q))
    }

    /// Evaluate the spline at many points in one pass.
    ///
    /// This is the path to use for plotting, resampling or any vector of
    /// queries: every query is validated up front, then the values are computed
    /// without a `Result` per point. Non-decreasing queries are walked with a
    /// forward cursor, so the usual case (a sorted grid) costs one interval
    /// lookup per point rather than a binary search.
    ///
    /// # Errors
    ///
    /// [`Error::NonFinite`] if any query is `NaN`, or [`Error::Domain`] if any
    /// lies outside `[x[0], x[n-1]]`. Nothing is written to the output in that
    /// case; the whole call fails before any evaluation.
    pub fn eval_many(&self, qs: &[f64]) -> Result<Vec<f64>> {
        let first = self.x[0];
        let last = self.x[self.x.len() - 1];
        for &q in qs {
            if q.is_nan() {
                return Err(Error::NonFinite { what: "q" });
            }
            if q < first || q > last {
                return Err(Error::Domain {
                    what: "q (outside the sample range)",
                    value: q,
                });
            }
        }
        let mut out = Vec::with_capacity(qs.len());
        let n = self.x.len();
        if qs.windows(2).all(|w| w[0] <= w[1]) {
            // Hoist the interval into locals: the queries in a non-decreasing
            // run mostly stay in one interval, so the loop body is then pure
            // arithmetic with no slice indexing and no bounds checks.
            let mut i = 0usize;
            let (mut x0, mut x1) = (self.x[0], self.x[1]);
            let (mut y0, mut y1) = (self.y[0], self.y[1]);
            let (mut m0, mut m1) = (self.m[0], self.m[1]);
            for &q in qs {
                while i + 2 < n && x1 <= q {
                    i += 1;
                    (x0, x1) = (x1, self.x[i + 1]);
                    (y0, y1) = (y1, self.y[i + 1]);
                    (m0, m1) = (m1, self.m[i + 1]);
                }
                out.push(interpolate(x0, x1, y0, y1, m0, m1, q));
            }
        } else {
            for &q in qs {
                out.push(self.value(locate(&self.x, q), q));
            }
        }
        Ok(out)
    }

    /// Value on interval `i`, assuming `q` lies in `[x[i], x[i + 1]]`.
    fn value(&self, i: usize, q: f64) -> f64 {
        interpolate(
            self.x[i],
            self.x[i + 1],
            self.y[i],
            self.y[i + 1],
            self.m[i],
            self.m[i + 1],
            q,
        )
    }

    /// First derivative at `q`.
    ///
    /// # Errors
    ///
    /// [`Error::Domain`] outside the sample range.
    pub fn derivative(&self, q: f64) -> Result<f64> {
        let i = self.index(q)?;
        let h = self.x[i + 1] - self.x[i];
        let a = (self.x[i + 1] - q) / h;
        let b = (q - self.x[i]) / h;
        Ok(
            (self.y[i + 1] - self.y[i]) / h - (3.0 * a * a - 1.0) / 6.0 * h * self.m[i]
                + (3.0 * b * b - 1.0) / 6.0 * h * self.m[i + 1],
        )
    }

    /// Second derivative at `q`.
    ///
    /// # Errors
    ///
    /// [`Error::Domain`] outside the sample range.
    pub fn second_derivative(&self, q: f64) -> Result<f64> {
        let i = self.index(q)?;
        let h = self.x[i + 1] - self.x[i];
        let a = (self.x[i + 1] - q) / h;
        let b = (q - self.x[i]) / h;
        Ok(a * self.m[i] + b * self.m[i + 1])
    }

    /// Locate the interval for `q`, rejecting out-of-range queries.
    fn index(&self, q: f64) -> Result<usize> {
        if q.is_nan() {
            return Err(Error::NonFinite { what: "q" });
        }
        let first = self.x[0];
        let last = self.x[self.x.len() - 1];
        if q < first || q > last {
            return Err(Error::Domain {
                what: "q (outside the sample range)",
                value: q,
            });
        }
        Ok(locate(&self.x, q))
    }
}

/// Monotone piecewise-cubic Hermite interpolant (Fritsch–Carlson).
///
/// Preserves the monotonicity of the data: no overshoot between samples, which
/// is what makes PCHIP preferable to a spline for noisy or step-like series.
#[derive(Clone, Debug)]
pub struct Pchip {
    x: Vec<f64>,
    y: Vec<f64>,
    h: Vec<f64>,
    d: Vec<f64>,
}

impl Pchip {
    /// Build a monotone interpolant.
    ///
    /// # Errors
    ///
    /// Fewer than two points, non-increasing `x`, or non-finite data.
    pub fn new(x: &[f64], y: &[f64]) -> Result<Self> {
        validate(x, y)?;
        let n = x.len();
        if n < 2 {
            return Err(Error::Dimension {
                what: "PCHIP needs at least 2 points",
            });
        }
        let h: Vec<f64> = x.windows(2).map(|w| w[1] - w[0]).collect();
        let delta: Vec<f64> = (0..n - 1).map(|i| (y[i + 1] - y[i]) / h[i]).collect();
        let mut d = vec![0.0; n];
        if n == 2 {
            d[0] = delta[0];
            d[1] = delta[0];
        } else {
            for i in 1..n - 1 {
                if delta[i - 1] * delta[i] <= 0.0 {
                    d[i] = 0.0;
                } else {
                    let w1 = 2.0 * h[i] + h[i - 1];
                    let w2 = h[i] + 2.0 * h[i - 1];
                    d[i] = (w1 + w2) / (w1 / delta[i - 1] + w2 / delta[i]);
                }
            }
            // One-sided three-point end slopes, limited for monotonicity.
            let mut d0 = ((2.0 * h[0] + h[1]) * delta[0] - h[0] * delta[1]) / (h[0] + h[1]);
            if d0.signum() != delta[0].signum() {
                d0 = 0.0;
            } else if delta[0].signum() != delta[1].signum() && d0.abs() > 3.0 * delta[0].abs() {
                d0 = 3.0 * delta[0];
            }
            let mut dn = ((2.0 * h[n - 2] + h[n - 3]) * delta[n - 2] - h[n - 2] * delta[n - 3])
                / (h[n - 2] + h[n - 3]);
            if dn.signum() != delta[n - 2].signum() {
                dn = 0.0;
            } else if delta[n - 2].signum() != delta[n - 3].signum()
                && dn.abs() > 3.0 * delta[n - 2].abs()
            {
                dn = 3.0 * delta[n - 2];
            }
            d[0] = d0;
            d[n - 1] = dn;
        }
        Ok(Self {
            x: x.to_vec(),
            y: y.to_vec(),
            h,
            d,
        })
    }

    /// Evaluate at `q`.
    ///
    /// # Errors
    ///
    /// [`Error::Domain`] outside the sample range.
    pub fn eval(&self, q: f64) -> Result<f64> {
        let i = self.index(q)?;
        let s = (q - self.x[i]) / self.h[i];
        let s2 = s * s;
        let s3 = s2 * s;
        Ok((2.0 * s3 - 3.0 * s2 + 1.0) * self.y[i]
            + (s3 - 2.0 * s2 + s) * self.h[i] * self.d[i]
            + (-2.0 * s3 + 3.0 * s2) * self.y[i + 1]
            + (s3 - s2) * self.h[i] * self.d[i + 1])
    }

    /// First derivative at `q`.
    ///
    /// # Errors
    ///
    /// [`Error::Domain`] outside the sample range.
    pub fn derivative(&self, q: f64) -> Result<f64> {
        let i = self.index(q)?;
        let s = (q - self.x[i]) / self.h[i];
        let s2 = s * s;
        Ok(((6.0 * s2 - 6.0 * s) * self.y[i]
            + (3.0 * s2 - 4.0 * s + 1.0) * self.h[i] * self.d[i]
            + (-6.0 * s2 + 6.0 * s) * self.y[i + 1]
            + (3.0 * s2 - 2.0 * s) * self.h[i] * self.d[i + 1])
            / self.h[i])
    }

    fn index(&self, q: f64) -> Result<usize> {
        if q.is_nan() {
            return Err(Error::NonFinite { what: "q" });
        }
        let first = self.x[0];
        let last = self.x[self.x.len() - 1];
        if q < first || q > last {
            return Err(Error::Domain {
                what: "q (outside the sample range)",
                value: q,
            });
        }
        Ok(locate(&self.x, q))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn linear_is_exact() {
        let x = [0.0, 1.0, 2.0];
        let y = [0.0, 2.0, 4.0];
        let f = Interp1d::new(&x, &y, InterpKind::Linear).unwrap();
        assert!((f.eval(0.5).unwrap() - 1.0).abs() < 1e-15);
        assert!((f.eval(1.75).unwrap() - 3.5).abs() < 1e-15);
    }

    #[test]
    fn nearest_and_previous() {
        let x = [0.0, 1.0, 2.0];
        let y = [10.0, 20.0, 30.0];
        let near = Interp1d::new(&x, &y, InterpKind::Nearest).unwrap();
        assert_eq!(near.eval(0.4).unwrap(), 10.0);
        assert_eq!(near.eval(0.6).unwrap(), 20.0);
        let prev = Interp1d::new(&x, &y, InterpKind::Previous).unwrap();
        assert_eq!(prev.eval(1.9).unwrap(), 20.0);
    }

    #[test]
    fn rejects_bad_input() {
        assert!(Interp1d::new(&[], &[], InterpKind::Linear).is_err());
        assert!(Interp1d::new(&[0.0, 0.0], &[1.0, 2.0], InterpKind::Linear).is_err());
        assert!(Interp1d::new(&[0.0, 1.0], &[1.0], InterpKind::Linear).is_err());
        let f = Interp1d::new(&[0.0, 1.0], &[1.0, 2.0], InterpKind::Linear).unwrap();
        assert!(f.eval(-0.1).is_err());
        assert!(f.eval(1.1).is_err());
    }

    #[test]
    fn natural_spline_reproduces_linear_data() {
        // A natural spline forces zero curvature at the ends, so it reproduces
        // linear data exactly but *not* quadratics (that is what `clamped` and
        // `not_a_knot` are for).
        let x = [-1.0, 0.0, 1.0, 2.0, 3.0];
        let y: Vec<f64> = x.iter().map(|v| 2.0 * v + 1.0).collect();
        let s = CubicSpline::natural(&x, &y).unwrap();
        for q in [-0.9, -0.25, 0.3, 1.5, 2.75] {
            assert!(
                (s.eval(q).unwrap() - (2.0 * q + 1.0)).abs() < 1e-12,
                "at {q}"
            );
            assert!(s.second_derivative(q).unwrap().abs() < 1e-10);
        }
    }

    #[test]
    fn not_a_knot_reproduces_cubic() {
        let x: [f64; 6] = [0.0, 1.0, 2.0, 3.0, 4.0, 5.0];
        let y: Vec<f64> = x.iter().map(|v| v.powi(3) - 2.0 * v).collect();
        let s = CubicSpline::not_a_knot(&x, &y).unwrap();
        for q in [0.5f64, 1.25, 2.5, 4.75] {
            let truth = q.powi(3) - 2.0 * q;
            assert!((s.eval(q).unwrap() - truth).abs() < 1e-10, "at {q}");
            let dtruth = 3.0 * q * q - 2.0;
            assert!((s.derivative(q).unwrap() - dtruth).abs() < 1e-9, "d at {q}");
        }
    }

    #[test]
    fn clamped_uses_end_derivatives() {
        let x = [0.0, 1.0, 2.0, 3.0];
        let y = [0.0, 1.0, 4.0, 9.0];
        let s = CubicSpline::clamped(&x, &y, 0.0, 6.0).unwrap();
        assert!((s.derivative(0.0).unwrap() - 0.0).abs() < 1e-12);
        assert!((s.derivative(3.0).unwrap() - 6.0).abs() < 1e-12);
        // x^2 is reproduced exactly with exact end slopes.
        for q in [0.5, 1.5, 2.5] {
            assert!((s.eval(q).unwrap() - q * q).abs() < 1e-10);
        }
    }

    #[test]
    fn pchip_is_monotone() {
        let x = [0.0, 1.0, 2.0, 3.0, 4.0, 5.0];
        let y = [0.0, 0.0, 1.0, 1.0, 1.0, 2.0];
        let p = Pchip::new(&x, &y).unwrap();
        let mut prev = p.eval(0.0).unwrap();
        let mut q = 0.0;
        while q <= 5.0 {
            let v = p.eval(q).unwrap();
            assert!(v >= prev - 1e-12, "not monotone at {q}: {v} < {prev}");
            assert!((0.0..=2.0).contains(&v), "overshoot at {q}: {v}");
            prev = v;
            q += 0.01;
        }
    }

    #[test]
    fn eval_many_matches_eval() {
        let x: Vec<f64> = (0..100).map(|i| f64::from(i) * 0.1).collect();
        let y: Vec<f64> = x.iter().map(|v| v.sin()).collect();
        let s = CubicSpline::not_a_knot(&x, &y).unwrap();
        let sorted: Vec<f64> = (0..500).map(|i| f64::from(i) * 0.0198).collect();
        let direct: Vec<f64> = sorted.iter().map(|&q| s.eval(q).unwrap()).collect();
        assert_eq!(s.eval_many(&sorted).unwrap(), direct, "sorted path");

        // Reversed order exercises the binary-search path; results must be bit-
        // identical, not merely close.
        let mut backwards = sorted.clone();
        backwards.reverse();
        let head = s.eval_many(&backwards).unwrap();
        let mut expected = direct.clone();
        expected.reverse();
        assert_eq!(head, expected, "unsorted path");

        // Boundaries and duplicates are in range.
        let edges = [0.0, 0.0, 9.9, 9.9, 5.0];
        let got = s.eval_many(&edges).unwrap();
        for (i, &q) in edges.iter().enumerate() {
            assert_eq!(got[i], s.eval(q).unwrap());
        }

        assert_eq!(s.eval_many(&[]).unwrap(), Vec::<f64>::new());
    }

    #[test]
    fn eval_many_rejects_bad_queries() {
        let x = [0.0, 1.0, 2.0, 3.0];
        let y = [0.0, 1.0, 4.0, 9.0];
        let s = CubicSpline::not_a_knot(&x, &y).unwrap();
        // A single bad query anywhere fails the whole call.
        assert!(s.eval_many(&[0.5, 1.5, 3.1]).is_err());
        assert!(s.eval_many(&[-0.1, 0.5]).is_err());
        assert!(s.eval_many(&[0.5, f64::NAN]).is_err());
        // The error names the query that failed, not the first one.
        match s.eval_many(&[0.5, 7.0]) {
            Err(Error::Domain { value, .. }) => assert_eq!(value, 7.0),
            other => panic!("expected Domain, got {other:?}"),
        }
    }

    #[test]
    fn cubic_needs_enough_points() {
        assert!(CubicSpline::natural(&[0.0, 1.0], &[0.0, 1.0]).is_err());
        assert!(CubicSpline::not_a_knot(&[0.0, 1.0, 2.0], &[0.0, 1.0, 2.0]).is_err());
        assert!(Pchip::new(&[0.0], &[1.0]).is_err());
    }
}
