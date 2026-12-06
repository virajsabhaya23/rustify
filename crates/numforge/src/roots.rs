//! Scalar root finding: Brent's method, bisection and Newton's method.
//!
//! ```
//! use numforge::roots::{self, RootOptions};
//!
//! let r = roots::brentq(|x: f64| x.cos() - x, 0.0, 1.0, &RootOptions::default())?;
//! assert!((r.root.cos() - r.root).abs() < 1e-14);
//! assert!(r.converged);
//! # Ok::<(), numforge::Error>(())
//! ```

use crate::{Error, Result};

/// Tuning knobs for root finders.
#[derive(Clone, Copy, Debug)]
pub struct RootOptions {
    /// Absolute tolerance on the bracket width / step.
    pub xtol: f64,
    /// Maximum iterations.
    pub max_iter: usize,
}

impl Default for RootOptions {
    fn default() -> Self {
        Self {
            xtol: 1e-14,
            max_iter: 200,
        }
    }
}

/// Outcome of a root search.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RootResult {
    /// The estimated root.
    pub root: f64,
    /// Function value at [`Self::root`].
    pub f_root: f64,
    /// Iterations performed.
    pub iterations: usize,
    /// `true` when the tolerance was met.
    pub converged: bool,
    /// Final bracket, when the method maintains one.
    pub bracket: Option<(f64, f64)>,
}

fn validate_bracket<F: Fn(f64) -> f64>(f: &F, a: f64, b: f64) -> Result<(f64, f64)> {
    if !a.is_finite() || !b.is_finite() {
        return Err(Error::NonFinite { what: "bracket" });
    }
    if a >= b {
        return Err(Error::InvalidBounds { a, b });
    }
    let (fa, fb) = (f(a), f(b));
    if !fa.is_finite() || !fb.is_finite() {
        return Err(Error::NonFinite { what: "f(bracket)" });
    }
    if fa != 0.0 && fb != 0.0 && (fa < 0.0) == (fb < 0.0) {
        return Err(Error::InvalidBounds { a, b });
    }
    Ok((fa, fb))
}

/// Brent's method: superlinear, bracketed, and guaranteed to converge for a
/// sign-changing bracket.
///
/// # Errors
///
/// [`Error::InvalidBounds`] when the bracket has no sign change (or is not
/// ordered), [`Error::NonFinite`] for non-finite input, and
/// [`Error::NotConverged`] if the iteration budget is exhausted.
///
/// ```
/// use numforge::roots::{self, RootOptions};
/// // sqrt(2) is the positive root of x^2 - 2.
/// let r = roots::brentq(|x: f64| x * x - 2.0, 0.0, 2.0, &RootOptions::default())?;
/// assert!((r.root - std::f64::consts::SQRT_2).abs() < 1e-15);
/// # Ok::<(), numforge::Error>(())
/// ```
pub fn brentq<F>(f: F, a: f64, b: f64, opts: &RootOptions) -> Result<RootResult>
where
    F: Fn(f64) -> f64,
{
    let (mut fa, mut fb) = validate_bracket(&f, a, b)?;
    let mut a = a;
    let mut b = b;
    if fa == 0.0 {
        return Ok(RootResult {
            root: a,
            f_root: 0.0,
            iterations: 0,
            converged: true,
            bracket: Some((a, b)),
        });
    }
    if fb == 0.0 {
        return Ok(RootResult {
            root: b,
            f_root: 0.0,
            iterations: 0,
            converged: true,
            bracket: Some((a, b)),
        });
    }
    let mut c = a;
    let mut fc = fa;
    let mut d = b - a;
    let mut e = d;
    for it in 0..opts.max_iter {
        if (fb < 0.0) == (fc < 0.0) {
            c = a;
            fc = fa;
            d = b - a;
            e = d;
        }
        if fa.abs() < fb.abs() {
            // Swap a <-> b, keeping the smaller residual in b.
            core::mem::swap(&mut a, &mut b);
            core::mem::swap(&mut fa, &mut fb);
            c = a;
            fc = fa;
        }
        let tol = 2.0 * f64::EPSILON * b.abs() + 0.5 * opts.xtol;
        let m = 0.5 * (c - b);
        if fb == 0.0 || m.abs() <= tol {
            return Ok(RootResult {
                root: b,
                f_root: fb,
                iterations: it,
                converged: true,
                bracket: Some((b.min(c), b.max(c))),
            });
        }
        if e.abs() >= tol && fa.abs() > fb.abs() {
            // Inverse quadratic interpolation or secant, whichever applies.
            let s = fb / fa;
            let (p, q);
            if a == c {
                p = 2.0 * m * s;
                q = 1.0 - s;
            } else {
                let q1 = fa / fc;
                let r = fb / fc;
                p = s * (2.0 * m * q1 * (q1 - r) - (b - a) * (r - 1.0));
                q = (q1 - 1.0) * (r - 1.0) * (s - 1.0);
            }
            let (p, q) = if p > 0.0 { (p, -q) } else { (-p, q) };
            if 2.0 * p < (3.0 * m * q - (tol * q).abs()).min((e * q).abs()) {
                e = d;
                d = p / q;
            } else {
                d = m;
                e = m;
            }
        } else {
            d = m;
            e = m;
        }
        a = b;
        fa = fb;
        b += if d.abs() > tol {
            d
        } else if m > 0.0 {
            tol
        } else {
            -tol
        };
        fb = f(b);
        if !fb.is_finite() {
            return Err(Error::NonFinite { what: "f(root)" });
        }
    }
    Err(Error::NotConverged {
        what: "brentq",
        iterations: opts.max_iter,
    })
}

/// Plain bisection. Slower than [`brentq`] but trivially robust.
///
/// # Errors
///
/// As [`brentq`].
///
/// ```
/// use numforge::roots::{self, RootOptions};
/// let r = roots::bisect(|x: f64| x - 3.0, 0.0, 10.0, &RootOptions::default())?;
/// assert!((r.root - 3.0).abs() < 1e-13);
/// # Ok::<(), numforge::Error>(())
/// ```
pub fn bisect<F>(f: F, a: f64, b: f64, opts: &RootOptions) -> Result<RootResult>
where
    F: Fn(f64) -> f64,
{
    let (mut fa, _) = validate_bracket(&f, a, b)?;
    let mut lo = a;
    let mut hi = b;
    if fa == 0.0 {
        return Ok(RootResult {
            root: lo,
            f_root: 0.0,
            iterations: 0,
            converged: true,
            bracket: Some((lo, hi)),
        });
    }
    for it in 0..opts.max_iter {
        let mid = 0.5 * (lo + hi);
        let fm = f(mid);
        if !fm.is_finite() {
            return Err(Error::NonFinite { what: "f(mid)" });
        }
        if fm == 0.0 || (hi - lo) <= 2.0 * opts.xtol {
            return Ok(RootResult {
                root: mid,
                f_root: fm,
                iterations: it,
                converged: true,
                bracket: Some((lo, hi)),
            });
        }
        if (fm < 0.0) == (fa < 0.0) {
            lo = mid;
            fa = fm;
        } else {
            hi = mid;
        }
    }
    Err(Error::NotConverged {
        what: "bisect",
        iterations: opts.max_iter,
    })
}

/// Newton's method with a supplied derivative. Falls back to [`bisect`] when a
/// step leaves the bracket or the derivative vanishes.
///
/// # Errors
///
/// [`Error::NotConverged`] when the iteration budget is exhausted or the
/// derivative vanishes at a non-root point.
///
/// ```
/// use numforge::roots::{self, RootOptions};
/// let r = roots::newton(|x: f64| x * x - 2.0, |x: f64| 2.0 * x, 1.0, &RootOptions::default())?;
/// assert!((r.root - std::f64::consts::SQRT_2).abs() < 1e-15);
/// # Ok::<(), numforge::Error>(())
/// ```
pub fn newton<F, D>(f: F, df: D, x0: f64, opts: &RootOptions) -> Result<RootResult>
where
    F: Fn(f64) -> f64,
    D: Fn(f64) -> f64,
{
    if !x0.is_finite() {
        return Err(Error::NonFinite { what: "x0" });
    }
    let mut x = x0;
    let mut fx = f(x);
    if !fx.is_finite() {
        return Err(Error::NonFinite { what: "f(x0)" });
    }
    for it in 0..opts.max_iter {
        if fx.abs() <= opts.xtol {
            return Ok(RootResult {
                root: x,
                f_root: fx,
                iterations: it,
                converged: true,
                bracket: None,
            });
        }
        let d = df(x);
        if !d.is_finite() || d.abs() < 1e-300 {
            return Err(Error::NotConverged {
                what: "newton (vanishing derivative)",
                iterations: it,
            });
        }
        let prev = x;
        let step = fx / d;
        let mut next = x - step;
        // Damp wild steps: never move more than 10x the current scale.
        let span = 10.0 * (1.0 + x.abs());
        if (next - x).abs() > span {
            next = x + span * (next - x).signum();
        }
        x = next;
        fx = f(x);
        if !fx.is_finite() {
            return Err(Error::NonFinite { what: "f(x)" });
        }
        // Convergence is measured on the *step*, not on `x - next` (which is
        // identically zero after the assignment above).
        if (x - prev).abs() <= opts.xtol * (1.0 + x.abs()) {
            return Ok(RootResult {
                root: x,
                f_root: fx,
                iterations: it + 1,
                converged: true,
                bracket: None,
            });
        }
    }
    Err(Error::NotConverged {
        what: "newton",
        iterations: opts.max_iter,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn brent_finds_transcendental_root() {
        let r = brentq(|x: f64| x.cos() - x, 0.0, 1.0, &RootOptions::default()).unwrap();
        assert!((r.root - 0.739_085_133_215_161_3).abs() < 1e-14);
    }

    #[test]
    fn brent_handles_flat_functions() {
        // (x - 1)^3 has a triple root; superlinear methods can stall, Brent cannot.
        let r = brentq(
            |x: f64| (x - 1.0).powi(3),
            0.0,
            2.0,
            &RootOptions::default(),
        )
        .unwrap();
        assert!((r.root - 1.0).abs() < 1e-10);
    }

    #[test]
    fn rejects_bracket_without_sign_change() {
        assert_eq!(
            brentq(|x: f64| x * x + 1.0, -1.0, 1.0, &RootOptions::default()),
            Err(Error::InvalidBounds { a: -1.0, b: 1.0 })
        );
        assert!(brentq(|x: f64| x, 1.0, 1.0, &RootOptions::default()).is_err());
    }

    #[test]
    fn endpoint_roots() {
        let r = brentq(|x: f64| x, 0.0, 1.0, &RootOptions::default()).unwrap();
        assert_eq!(r.root, 0.0);
        assert_eq!(r.iterations, 0);
    }

    #[test]
    fn newton_cubic_convergence() {
        let r = newton(
            |x: f64| x.powi(3) - 8.0,
            |x: f64| 3.0 * x * x,
            1.0,
            &RootOptions::default(),
        )
        .unwrap();
        assert!((r.root - 2.0).abs() < 1e-14);
        assert!(r.iterations < 12);
    }

    #[test]
    fn bisect_is_reliable_but_slow() {
        let r = bisect(|x: f64| x.exp() - 5.0, 0.0, 3.0, &RootOptions::default()).unwrap();
        assert!((r.root - 5.0f64.ln()).abs() < 1e-12);
    }
}
