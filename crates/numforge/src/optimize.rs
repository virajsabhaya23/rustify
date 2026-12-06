//! Nonlinear optimisation: Nelder–Mead (derivative-free), BFGS (quasi-Newton)
//! and Levenberg–Marquardt for nonlinear least squares.
//!
//! ```
//! use numforge::optimize::{self, OptOptions};
//!
//! // Rosenbrock: minimum 0 at (1, 1).
//! let r = optimize::nelder_mead(
//!     |v: &[f64]| (1.0 - v[0]).powi(2) + 100.0 * (v[1] - v[0] * v[0]).powi(2),
//!     &[-1.2, 1.0],
//!     &OptOptions::default(),
//! )?;
//! assert!((r.x[0] - 1.0).abs() < 1e-4 && (r.x[1] - 1.0).abs() < 1e-4);
//! # Ok::<(), numforge::Error>(())
//! ```

use crate::{Error, Result};
use nalgebra::{DMatrix, DVector};

// The contract exposes the scalar root finders from both `roots` and
// `optimize`, since minimisation and root finding are used together.
pub use crate::roots::{bisect, brentq, newton};

/// Tuning knobs shared by the optimisers.
#[derive(Clone, Copy, Debug)]
pub struct OptOptions {
    /// Maximum iterations (or simplex restarts).
    pub max_iter: usize,
    /// Convergence tolerance on the parameter vector.
    pub x_tol: f64,
    /// Convergence tolerance on the objective.
    pub f_tol: f64,
    /// Convergence tolerance on the gradient sup-norm.
    pub g_tol: f64,
}

impl Default for OptOptions {
    fn default() -> Self {
        Self {
            max_iter: 10_000,
            x_tol: 1e-10,
            f_tol: 1e-14,
            g_tol: 1e-8,
        }
    }
}

/// Outcome of an optimisation.
#[derive(Clone, Debug)]
pub struct OptResult {
    /// Best parameter vector found.
    pub x: Vec<f64>,
    /// Objective at [`Self::x`].
    pub fx: f64,
    /// Iterations performed.
    pub iterations: usize,
    /// Objective evaluations.
    pub evals: usize,
    /// `true` when a convergence criterion was met.
    pub converged: bool,
}

fn check_start(x0: &[f64], what: &'static str) -> Result<()> {
    if x0.is_empty() {
        return Err(Error::EmptyInput { what });
    }
    if x0.iter().any(|v| !v.is_finite()) {
        return Err(Error::NonFinite { what });
    }
    Ok(())
}

/// Nelder–Mead simplex method (derivative-free).
///
/// Robust on non-smooth objectives; slower than BFGS on smooth ones. Uses the
/// standard coefficients `α = 1`, `γ = 2`, `ρ = σ = 1/2` and `SciPy`'s initial
/// simplex construction.
///
/// # Errors
///
/// [`Error::EmptyInput`] / [`Error::NonFinite`] for a bad start, and
/// [`Error::NotConverged`] when the budget is exhausted.
///
/// ```
/// use numforge::optimize::{self, OptOptions};
/// let r = optimize::nelder_mead(|v: &[f64]| (v[0] - 3.0).powi(2), &[0.0], &OptOptions::default())?;
/// assert!((r.x[0] - 3.0).abs() < 1e-6);
/// # Ok::<(), numforge::Error>(())
/// ```
pub fn nelder_mead<F>(f: F, x0: &[f64], opts: &OptOptions) -> Result<OptResult>
where
    F: Fn(&[f64]) -> f64,
{
    check_start(x0, "x0")?;
    let n = x0.len();
    let mut evals = 0usize;
    let mut eval = |x: &[f64]| {
        evals += 1;
        f(x)
    };
    // Initial simplex: 5% of each coordinate, 0.00025 at zero (SciPy's rule).
    let mut simplex: Vec<Vec<f64>> = Vec::with_capacity(n + 1);
    simplex.push(x0.to_vec());
    for i in 0..n {
        let mut p = x0.to_vec();
        p[i] += if p[i] == 0.0 { 0.00025 } else { 0.05 * p[i] };
        simplex.push(p);
    }
    let mut fs: Vec<f64> = simplex.iter().map(|p| eval(p)).collect();
    if fs.iter().any(|v| !v.is_finite()) {
        return Err(Error::NonFinite { what: "f(x0)" });
    }
    let mut iterations = 0;
    let mut converged = false;
    for it in 0..opts.max_iter {
        iterations = it + 1;
        // Sort by objective.
        let mut order: Vec<usize> = (0..=n).collect();
        order.sort_by(|&i, &j| fs[i].total_cmp(&fs[j]));
        let sorted_simplex: Vec<Vec<f64>> = order.iter().map(|&i| simplex[i].clone()).collect();
        let sorted_fs: Vec<f64> = order.iter().map(|&i| fs[i]).collect();
        simplex = sorted_simplex;
        fs = sorted_fs;

        let spread = fs[n] - fs[0];
        let size = simplex
            .iter()
            .map(|p| {
                p.iter()
                    .zip(&simplex[0])
                    .map(|(a, b)| (a - b).abs())
                    .fold(0.0f64, f64::max)
            })
            .fold(0.0f64, f64::max);
        if spread <= opts.f_tol && size <= opts.x_tol {
            converged = true;
            break;
        }
        // Centroid of the best n vertices.
        let mut centroid = vec![0.0; n];
        for p in simplex.iter().take(n) {
            for (c, v) in centroid.iter_mut().zip(p) {
                *c += v / n as f64;
            }
        }
        let worst = simplex[n].clone();
        let reflect: Vec<f64> = (0..n)
            .map(|i| centroid[i] + (centroid[i] - worst[i]))
            .collect();
        let fr = eval(&reflect);
        if fr < fs[0] {
            // Expand.
            let expand: Vec<f64> = (0..n)
                .map(|i| centroid[i] + 2.0 * (reflect[i] - centroid[i]))
                .collect();
            let fe = eval(&expand);
            if fe < fr {
                simplex[n] = expand;
                fs[n] = fe;
            } else {
                simplex[n] = reflect;
                fs[n] = fr;
            }
        } else if fr < fs[n - 1] {
            simplex[n] = reflect;
            fs[n] = fr;
        } else {
            // Contract.
            let (point, fp) = if fr < fs[n] {
                let outside: Vec<f64> = (0..n)
                    .map(|i| centroid[i] + 0.5 * (reflect[i] - centroid[i]))
                    .collect();
                let fo = eval(&outside);
                (outside, fo)
            } else {
                let inside: Vec<f64> = (0..n)
                    .map(|i| centroid[i] + 0.5 * (worst[i] - centroid[i]))
                    .collect();
                let fi = eval(&inside);
                (inside, fi)
            };
            if fp < fs[n].min(fr) {
                simplex[n] = point;
                fs[n] = fp;
            } else {
                // Shrink towards the best vertex.
                for i in 1..=n {
                    for j in 0..n {
                        simplex[i][j] = simplex[0][j] + 0.5 * (simplex[i][j] - simplex[0][j]);
                    }
                    fs[i] = eval(&simplex[i]);
                }
            }
        }
    }
    let mut best = 0;
    for i in 1..=n {
        if fs[i] < fs[best] {
            best = i;
        }
    }
    if !converged && iterations >= opts.max_iter {
        return Err(Error::NotConverged {
            what: "nelder_mead",
            iterations,
        });
    }
    Ok(OptResult {
        x: simplex[best].clone(),
        fx: fs[best],
        iterations,
        evals,
        converged: true,
    })
}

/// Objective and gradient, either analytic or by central differences.
fn numerical_gradient<F: Fn(&[f64]) -> f64>(f: &F, x: &[f64]) -> Vec<f64> {
    let mut g = vec![0.0; x.len()];
    // Optimal central-difference step for f64 is about eps^(1/3).
    let h_base = f64::EPSILON.cbrt();
    for i in 0..x.len() {
        let h = h_base * (1.0 + x[i].abs());
        let mut xp = x.to_vec();
        let mut xm = x.to_vec();
        xp[i] += h;
        xm[i] -= h;
        g[i] = (f(&xp) - f(&xm)) / (2.0 * h);
    }
    g
}

fn bfgs_impl<F, G>(f: F, grad: G, x0: &[f64], opts: &OptOptions) -> Result<OptResult>
where
    F: Fn(&[f64]) -> f64,
    G: Fn(&[f64]) -> Vec<f64>,
{
    check_start(x0, "x0")?;
    let n = x0.len();
    let mut x = x0.to_vec();
    let mut fx = f(&x);
    if !fx.is_finite() {
        return Err(Error::NonFinite { what: "f(x0)" });
    }
    let mut evals = 1usize;
    let mut g = grad(&x);
    if g.len() != n {
        return Err(Error::Dimension {
            what: "gradient length must match x",
        });
    }
    if g.iter().any(|v| !v.is_finite()) {
        return Err(Error::NonFinite { what: "gradient" });
    }
    let mut h = DMatrix::<f64>::identity(n, n);
    let mut iterations = 0;
    for it in 0..opts.max_iter {
        iterations = it + 1;
        let gvec = DVector::from_row_slice(&g);
        if gvec.amax() < opts.g_tol {
            return Ok(OptResult {
                x,
                fx,
                iterations,
                evals,
                converged: true,
            });
        }
        let mut p = -(&h * &gvec);
        let mut slope = p.dot(&gvec);
        if slope >= 0.0 || !slope.is_finite() {
            // Not a descent direction: reset to steepest descent.
            p = -&gvec;
            slope = p.dot(&gvec);
            h = DMatrix::identity(n, n);
        }
        // Armijo backtracking.
        let mut alpha = 1.0;
        let mut accepted = false;
        let mut x_new = x.clone();
        let mut f_new = fx;
        for _ in 0..60 {
            x_new = x
                .iter()
                .zip(p.iter())
                .map(|(xi, pi)| xi + alpha * pi)
                .collect();
            f_new = f(&x_new);
            evals += 1;
            if f_new.is_finite() && f_new <= fx + 1e-4 * alpha * slope {
                accepted = true;
                break;
            }
            alpha *= 0.5;
        }
        if !accepted {
            return Err(Error::NotConverged {
                what: "bfgs (line search failed)",
                iterations,
            });
        }
        let g_new = grad(&x_new);
        if g_new.len() != n || g_new.iter().any(|v| !v.is_finite()) {
            return Err(Error::NonFinite { what: "gradient" });
        }
        let s = DVector::from_row_slice(&(0..n).map(|i| x_new[i] - x[i]).collect::<Vec<_>>());
        let y = DVector::from_row_slice(&(0..n).map(|i| g_new[i] - g[i]).collect::<Vec<_>>());
        let sy = s.dot(&y);
        let step_norm = s.amax();
        let f_change = (fx - f_new).abs();
        x = x_new;
        fx = f_new;
        g = g_new;
        if sy > 1e-12 * s.norm() * y.norm() {
            let rho = 1.0 / sy;
            let identity = DMatrix::<f64>::identity(n, n);
            let sy_mat = &s * y.transpose();
            let ys_mat = &y * s.transpose();
            let left = &identity - rho * &sy_mat;
            let right = &identity - rho * &ys_mat;
            h = &left * &h * &right + rho * (&s * s.transpose());
        }
        if step_norm <= opts.x_tol * (1.0 + x.iter().fold(0.0f64, |m, v| m.max(v.abs())))
            || f_change <= opts.f_tol
        {
            return Ok(OptResult {
                x,
                fx,
                iterations,
                evals,
                converged: true,
            });
        }
    }
    Err(Error::NotConverged {
        what: "bfgs",
        iterations,
    })
}

/// BFGS with a central-difference gradient.
///
/// # Errors
///
/// As [`nelder_mead`], plus [`Error::NotConverged`] when the line search cannot
/// find a decrease.
///
/// ```
/// use numforge::optimize::{self, OptOptions};
/// let r = optimize::bfgs(|v: &[f64]| (v[0] - 2.0).powi(2) + (v[1] + 1.0).powi(2), &[0.0, 0.0], &OptOptions::default())?;
/// assert!((r.x[0] - 2.0).abs() < 1e-6 && (r.x[1] + 1.0).abs() < 1e-6);
/// # Ok::<(), numforge::Error>(())
/// ```
pub fn bfgs<F>(f: F, x0: &[f64], opts: &OptOptions) -> Result<OptResult>
where
    F: Fn(&[f64]) -> f64,
{
    // Borrow `f` from both closures instead of moving it into one of them.
    let f_ref = &f;
    bfgs_impl(
        move |x: &[f64]| f_ref(x),
        move |x: &[f64]| numerical_gradient(f_ref, x),
        x0,
        opts,
    )
}

/// BFGS with an analytic gradient.
///
/// # Errors
///
/// As [`bfgs`], plus [`Error::Dimension`] if the gradient length is wrong.
///
/// ```
/// use numforge::optimize::{self, OptOptions};
/// let f = |v: &[f64]| v[0] * v[0] + 4.0 * v[1] * v[1];
/// let g = |v: &[f64]| vec![2.0 * v[0], 8.0 * v[1]];
/// let r = optimize::bfgs_with_grad(f, g, &[1.0, 1.0], &OptOptions::default())?;
/// assert!(r.fx < 1e-12);
/// # Ok::<(), numforge::Error>(())
/// ```
pub fn bfgs_with_grad<F, G>(f: F, grad: G, x0: &[f64], opts: &OptOptions) -> Result<OptResult>
where
    F: Fn(&[f64]) -> f64,
    G: Fn(&[f64]) -> Vec<f64>,
{
    bfgs_impl(f, grad, x0, opts)
}

/// Central-difference Jacobian of a residual vector.
fn jacobian<F: Fn(&[f64]) -> Vec<f64>>(r: &F, x: &[f64], r0: &[f64]) -> Vec<Vec<f64>> {
    let m = r0.len();
    let n = x.len();
    let mut j = vec![vec![0.0; n]; m];
    let h_base = f64::EPSILON.cbrt();
    for k in 0..n {
        let h = h_base * (1.0 + x[k].abs());
        let mut xp = x.to_vec();
        let mut xm = x.to_vec();
        xp[k] += h;
        xm[k] -= h;
        let rp = r(&xp);
        let rm = r(&xm);
        for i in 0..m {
            j[i][k] = (rp[i] - rm[i]) / (2.0 * h);
        }
    }
    j
}

/// Levenberg–Marquardt for nonlinear least squares `min ½‖r(x)‖²`.
///
/// The Jacobian is computed by central differences. The damping parameter is
/// adapted by a factor of 3/10 per accepted/rejected step.
///
/// # Errors
///
/// [`Error::EmptyInput`] for an empty residual or start, [`Error::Dimension`]
/// when the residual length changes between calls, and
/// [`Error::NotConverged`] when the budget is exhausted.
///
/// ```
/// use numforge::optimize::{self, OptOptions};
/// // Recover a = 2, b = 0.5 from exact samples of y = a·exp(b·x).
/// let xs = [0.0, 1.0, 2.0, 3.0];
/// let residual = |p: &[f64]| {
///     xs.iter()
///         .map(|&x| p[0] * (p[1] * x).exp() - 2.0 * (0.5 * x).exp())
///         .collect::<Vec<_>>()
/// };
/// let r = optimize::least_squares_lm(residual, &[1.0, 0.1], &OptOptions::default())?;
/// assert!((r.x[0] - 2.0).abs() < 1e-4);
/// assert!((r.x[1] - 0.5).abs() < 1e-4);
/// # Ok::<(), numforge::Error>(())
/// ```
pub fn least_squares_lm<F>(residual: F, x0: &[f64], opts: &OptOptions) -> Result<OptResult>
where
    F: Fn(&[f64]) -> Vec<f64>,
{
    check_start(x0, "x0")?;
    let n = x0.len();
    let mut x = x0.to_vec();
    let mut r = residual(&x);
    if r.is_empty() {
        return Err(Error::EmptyInput { what: "residual" });
    }
    if r.len() < n {
        return Err(Error::Dimension {
            what: "fewer residuals than parameters",
        });
    }
    if r.iter().any(|v| !v.is_finite()) {
        return Err(Error::NonFinite { what: "residual" });
    }
    let mut evals = 1usize;
    let mut cost = 0.5 * r.iter().map(|v| v * v).sum::<f64>();
    let mut lambda = 1e-3;
    let mut iterations = 0;
    for it in 0..opts.max_iter {
        iterations = it + 1;
        let j = jacobian(&residual, &x, &r);
        evals += 2 * n;
        // Normal equations: (JᵀJ + λ diag(JᵀJ)) δ = -Jᵀ r
        let mut jtj = DMatrix::<f64>::zeros(n, n);
        let mut jtr = DVector::<f64>::zeros(n);
        for i in 0..r.len() {
            for a in 0..n {
                jtr[a] += j[i][a] * r[i];
                for b in 0..n {
                    jtj[(a, b)] += j[i][a] * j[i][b];
                }
            }
        }
        if jtr.amax() < opts.g_tol {
            return Ok(OptResult {
                x,
                fx: cost,
                iterations,
                evals,
                converged: true,
            });
        }
        let mut improved = false;
        for _ in 0..12 {
            let mut a = jtj.clone();
            for d in 0..n {
                a[(d, d)] += lambda * jtj[(d, d)].max(1e-12);
            }
            let rhs = -&jtr;
            let Some(delta) = a.lu().solve(&rhs) else {
                lambda *= 10.0;
                continue;
            };
            let x_new: Vec<f64> = x.iter().zip(delta.iter()).map(|(a, b)| a + b).collect();
            let r_new = residual(&x_new);
            evals += 1;
            if r_new.len() != r.len() {
                return Err(Error::Dimension {
                    what: "residual length changed between iterations",
                });
            }
            if r_new.iter().any(|v| !v.is_finite()) {
                lambda *= 10.0;
                continue;
            }
            let cost_new = 0.5 * r_new.iter().map(|v| v * v).sum::<f64>();
            if cost_new < cost {
                let step = delta.amax();
                let gain = cost - cost_new;
                x = x_new;
                r = r_new;
                cost = cost_new;
                lambda = (lambda / 3.0).max(1e-12);
                improved = true;
                if step <= opts.x_tol * (1.0 + x.iter().fold(0.0f64, |m, v| m.max(v.abs())))
                    || gain <= opts.f_tol * cost.max(1.0)
                {
                    return Ok(OptResult {
                        x,
                        fx: cost,
                        iterations,
                        evals,
                        converged: true,
                    });
                }
                break;
            }
            lambda *= 10.0;
        }
        if !improved {
            return Err(Error::NotConverged {
                what: "least_squares_lm (no decrease)",
                iterations,
            });
        }
    }
    Err(Error::NotConverged {
        what: "least_squares_lm",
        iterations,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nelder_mead_quadratic() {
        let r = nelder_mead(
            |v: &[f64]| (v[0] - 3.0).powi(2) + (v[1] + 1.0).powi(2),
            &[0.0, 0.0],
            &OptOptions::default(),
        )
        .unwrap();
        assert!((r.x[0] - 3.0).abs() < 1e-5);
        assert!((r.x[1] + 1.0).abs() < 1e-5);
        assert!(r.converged);
    }

    #[test]
    fn nelder_mead_rosenbrock() {
        let r = nelder_mead(
            |v: &[f64]| (1.0 - v[0]).powi(2) + 100.0 * (v[1] - v[0] * v[0]).powi(2),
            &[-1.2, 1.0],
            &OptOptions {
                max_iter: 50_000,
                ..OptOptions::default()
            },
        )
        .unwrap();
        assert!((r.x[0] - 1.0).abs() < 1e-4, "x = {:?}", r.x);
        assert!((r.x[1] - 1.0).abs() < 1e-4);
    }

    #[test]
    fn bfgs_quadratic_converges_fast() {
        let r = bfgs(
            |v: &[f64]| v[0] * v[0] + 4.0 * v[1] * v[1],
            &[1.0, 1.0],
            &OptOptions::default(),
        )
        .unwrap();
        assert!(r.fx < 1e-10);
        assert!(r.iterations < 30);
    }

    #[test]
    fn bfgs_with_analytic_gradient() {
        let f = |v: &[f64]| (v[0] - 1.0).powi(2) + (v[2] - 3.0).powi(2);
        let g = |v: &[f64]| vec![2.0 * (v[0] - 1.0), 0.0, 2.0 * (v[2] - 3.0)];
        let r = bfgs_with_grad(f, g, &[0.0, 5.0, 0.0], &OptOptions::default()).unwrap();
        assert!((r.x[0] - 1.0).abs() < 1e-8);
        assert!((r.x[2] - 3.0).abs() < 1e-8);
    }

    #[test]
    fn lm_fits_exponential() {
        let xs = [0.0, 0.5, 1.0, 1.5, 2.0, 2.5, 3.0];
        let truth = |x: f64| 2.5 * (0.7 * x).exp();
        let residual = |p: &[f64]| {
            xs.iter()
                .map(|&x| p[0] * (p[1] * x).exp() - truth(x))
                .collect::<Vec<_>>()
        };
        let r = least_squares_lm(residual, &[1.0, 0.1], &OptOptions::default()).unwrap();
        assert!((r.x[0] - 2.5).abs() < 1e-4, "{:?}", r.x);
        assert!((r.x[1] - 0.7).abs() < 1e-4);
    }

    #[test]
    fn validation() {
        assert!(nelder_mead(|_: &[f64]| 0.0, &[], &OptOptions::default()).is_err());
        assert!(bfgs(|_: &[f64]| 0.0, &[f64::NAN], &OptOptions::default()).is_err());
        assert!(least_squares_lm(|_: &[f64]| vec![], &[1.0], &OptOptions::default()).is_err());
    }
}
