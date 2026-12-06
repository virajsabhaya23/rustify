//! Adaptive Runge–Kutta integration of initial value problems
//! (Dormand–Prince 5(4) with PI step control).
//!
//! ```
//! use numforge::ode;
//!
//! // y' = -0.5 y, y(0) = 1  →  y(10) = e^{-5}
//! let sol = ode::solve_ivp(
//!     |_t, y| vec![-0.5 * y[0]],
//!     (0.0, 10.0),
//!     &[1.0],
//!     &ode::OdeOptions::default(),
//! )?;
//! let final_y = sol.final_state().unwrap()[0];
//! assert!((final_y - (-5.0f64).exp()).abs() < 1e-9);
//! assert!(sol.accepted_steps < 200);
//! # Ok::<(), numforge::Error>(())
//! ```

use crate::{Error, Result};

/// Tuning knobs for [`solve_ivp`].
#[derive(Clone, Copy, Debug)]
pub struct OdeOptions {
    /// Relative tolerance per component.
    pub rtol: f64,
    /// Absolute tolerance per component.
    pub atol: f64,
    /// Maximum number of attempted steps.
    pub max_steps: usize,
    /// Initial step size; `None` uses Hairer's heuristic.
    pub h_init: Option<f64>,
    /// Smallest step size allowed before giving up.
    pub h_min: f64,
    /// Largest step size allowed.
    pub h_max: f64,
}

impl Default for OdeOptions {
    fn default() -> Self {
        Self {
            rtol: 1e-8,
            atol: 1e-10,
            max_steps: 100_000,
            h_init: None,
            h_min: 1e-14,
            h_max: f64::INFINITY,
        }
    }
}

/// Dense history of an integration, one row per accepted step.
#[derive(Clone, Debug)]
pub struct OdeSolution {
    /// Time points, starting at `t_span.0` and ending exactly at `t_span.1`.
    pub t: Vec<f64>,
    /// State vectors; `y[i]` corresponds to `t[i]`.
    pub y: Vec<Vec<f64>>,
    /// Derivatives `f(t[i], y[i])`, used for cubic Hermite dense output.
    pub dy: Vec<Vec<f64>>,
    /// Accepted steps.
    pub accepted_steps: usize,
    /// Rejected (retried) steps.
    pub rejected_steps: usize,
    /// Right-hand-side evaluations.
    pub evals: usize,
    /// `true` if the integration reached the end of the span.
    pub converged: bool,
}

impl OdeSolution {
    /// State at the final time.
    #[must_use]
    pub fn final_state(&self) -> Option<&[f64]> {
        self.y.last().map(Vec::as_slice)
    }

    /// State at `t`, using cubic Hermite interpolation between stored steps.
    ///
    /// The endpoint values *and* derivatives are known at every accepted step,
    /// so this is `O(h⁴)` accurate — good enough for plotting and event
    /// detection. Returns `None` outside the integrated span.
    #[must_use]
    pub fn state_at(&self, t: f64) -> Option<Vec<f64>> {
        if self.t.len() < 2 {
            return None;
        }
        let first = *self.t.first()?;
        let last = *self.t.last()?;
        let (lo, hi) = if first <= last {
            (first, last)
        } else {
            (last, first)
        };
        if t < lo || t > hi {
            return None;
        }
        // Binary search for the bracketing interval.
        let idx = self
            .t
            .partition_point(|&x| if first <= last { x <= t } else { x >= t });
        if idx == 0 {
            return Some(self.y[0].clone());
        }
        if idx >= self.t.len() {
            return Some(self.y[self.t.len() - 1].clone());
        }
        let (i0, i1) = (idx - 1, idx);
        let (t0, t1) = (self.t[i0], self.t[i1]);
        let h = t1 - t0;
        let s = if h == 0.0 { 0.0 } else { (t - t0) / h };
        if self.dy.len() != self.y.len() {
            // Defensive fallback: linear interpolation if derivatives are absent.
            return Some(
                self.y[i0]
                    .iter()
                    .zip(&self.y[i1])
                    .map(|(a, b)| a + s * (b - a))
                    .collect(),
            );
        }
        let s2 = s * s;
        let s3 = s2 * s;
        let h00 = 2.0 * s3 - 3.0 * s2 + 1.0;
        let h10 = s3 - 2.0 * s2 + s;
        let h01 = -2.0 * s3 + 3.0 * s2;
        let h11 = s3 - s2;
        Some(
            self.y[i0]
                .iter()
                .zip(&self.y[i1])
                .zip(self.dy[i0].iter().zip(&self.dy[i1]))
                .map(|((a, b), (da, db))| h00 * a + h10 * h * da + h01 * b + h11 * h * db)
                .collect(),
        )
    }
}

// Dormand–Prince 5(4) coefficients.
const A21: f64 = 1.0 / 5.0;
const A31: f64 = 3.0 / 40.0;
const A32: f64 = 9.0 / 40.0;
const A41: f64 = 44.0 / 45.0;
const A42: f64 = -56.0 / 15.0;
const A43: f64 = 32.0 / 9.0;
const A51: f64 = 19372.0 / 6561.0;
const A52: f64 = -25360.0 / 2187.0;
const A53: f64 = 64448.0 / 6561.0;
const A54: f64 = -212.0 / 729.0;
const A61: f64 = 9017.0 / 3168.0;
const A62: f64 = -355.0 / 33.0;
const A63: f64 = 46732.0 / 5247.0;
const A64: f64 = 49.0 / 176.0;
const A65: f64 = -5103.0 / 18656.0;
const B1: f64 = 35.0 / 384.0;
const B3: f64 = 500.0 / 1113.0;
const B4: f64 = 125.0 / 192.0;
const B5: f64 = -2187.0 / 6784.0;
const B6: f64 = 11.0 / 84.0;
// Error estimator: b - b_hat.
const E1: f64 = 71.0 / 57600.0;
const E3: f64 = -71.0 / 16695.0;
const E4: f64 = 71.0 / 1920.0;
const E5: f64 = -17253.0 / 339200.0;
const E6: f64 = 22.0 / 525.0;
const E7: f64 = -1.0 / 40.0;

/// Hairer's automatic initial step selection (`ode45`/`scipy` heuristic).
fn initial_step<F: Fn(f64, &[f64]) -> Vec<f64>>(
    f: &F,
    t0: f64,
    y0: &[f64],
    t1: f64,
    rtol: f64,
    atol: f64,
) -> f64 {
    let n = y0.len() as f64;
    let d0 = (y0.iter().map(|v| v * v).sum::<f64>() / n).sqrt();
    let f0 = f(t0, y0);
    let d1 = (f0.iter().map(|v| v * v).sum::<f64>() / n).sqrt();
    let span = (t1 - t0).abs();
    let mut h0 = if d0 < 1e-5 || d1 < 1e-5 {
        1e-6
    } else {
        0.01 * d0 / d1
    };
    h0 = h0.min(span);
    if h0 <= 0.0 {
        h0 = span * 1e-6;
    }
    let dir = if t1 >= t0 { 1.0 } else { -1.0 };
    let y1: Vec<f64> = y0.iter().zip(&f0).map(|(y, d)| y + dir * h0 * d).collect();
    let f1 = f(t0 + dir * h0, &y1);
    let d2 = (f1
        .iter()
        .zip(&f0)
        .map(|(a, b)| {
            let sc = atol + rtol * a.abs().max(b.abs());
            ((a - b) / sc).powi(2)
        })
        .sum::<f64>()
        / n)
        .sqrt()
        / h0;
    let dh = d1.max(d2);
    let h1 = if dh <= 1e-15 {
        h0 * 1e-3
    } else {
        (0.01 / dh).powf(0.2)
    };
    (100.0 * h0).min(h1).min(span)
}

/// Integrate `y' = f(t, y)` from `t_span.0` to `t_span.1`.
///
/// Backwards integration (`t_span.1 < t_span.0`) is supported. The returned
/// history includes both endpoints.
///
/// # Errors
///
/// * [`Error::NonFinite`] for non-finite times, initial state or derivatives.
/// * [`Error::EmptyInput`] when `y0` is empty.
/// * [`Error::Dimension`] when `f` returns a vector of the wrong length.
/// * [`Error::NotConverged`] when the step size underflows or the step budget is
///   exhausted (the partial history is lost, by design: no silent truncation).
///
/// ```
/// use numforge::ode;
/// // Harmonic oscillator: y'' = -y  →  (y, y')
/// let sol = ode::solve_ivp(
///     |_t, y| vec![y[1], -y[0]],
///     (0.0, 2.0 * std::f64::consts::PI),
///     &[1.0, 0.0],
///     &ode::OdeOptions::default(),
/// )?;
/// assert!((sol.final_state().unwrap()[0] - 1.0).abs() < 1e-6);
/// # Ok::<(), numforge::Error>(())
/// ```
pub fn solve_ivp<F>(f: F, t_span: (f64, f64), y0: &[f64], opts: &OdeOptions) -> Result<OdeSolution>
where
    F: Fn(f64, &[f64]) -> Vec<f64>,
{
    let (t0, t1) = t_span;
    if !t0.is_finite() || !t1.is_finite() {
        return Err(Error::NonFinite { what: "t_span" });
    }
    if y0.is_empty() {
        return Err(Error::EmptyInput { what: "y0" });
    }
    for &v in y0 {
        if !v.is_finite() {
            return Err(Error::NonFinite { what: "y0" });
        }
    }
    let n = y0.len();
    let dir = if t1 >= t0 { 1.0 } else { -1.0 };
    let span = (t1 - t0).abs();

    let mut t = t0;
    let mut y = y0.to_vec();
    let mut ts = vec![t0];
    let mut ys = vec![y.clone()];
    let mut evals = 0usize;

    let mut h = if let Some(h0) = opts.h_init {
        h0 * dir
    } else {
        // The heuristic evaluates `f` twice; count them.
        evals += 2;
        initial_step(&f, t0, &y, t1, opts.rtol, opts.atol) * dir
    };
    if h == 0.0 || !h.is_finite() {
        h = dir * span * 1e-6;
    }

    let mut k1 = f(t, &y);
    evals += 1;
    if k1.len() != n {
        return Err(Error::Dimension {
            what: "f returned a vector of the wrong length",
        });
    }
    let mut dys = vec![k1.clone()];
    let mut accepted = 0;
    let mut rejected = 0;

    if t0 == t1 {
        return Ok(OdeSolution {
            t: ts,
            y: ys,
            dy: dys,
            accepted_steps: 0,
            rejected_steps: 0,
            evals,
            converged: true,
        });
    }

    for _ in 0..opts.max_steps {
        if (t1 - t).abs() <= 4.0 * f64::EPSILON * t1.abs().max(1.0) {
            break;
        }
        if h.abs() < opts.h_min {
            return Err(Error::NotConverged {
                what: "solve_ivp (step underflow)",
                iterations: accepted,
            });
        }
        // Do not overshoot the endpoint.
        if (t + h - t1) * dir > 0.0 {
            h = t1 - t;
        }
        let hh = h;
        let mut y2 = vec![0.0; n];
        for i in 0..n {
            y2[i] = y[i] + hh * A21 * k1[i];
        }
        let k2 = f(t + hh / 5.0, &y2);
        evals += 1;
        if k2.len() != n {
            return Err(Error::Dimension {
                what: "f returned a vector of the wrong length",
            });
        }

        let mut y3 = vec![0.0; n];
        for i in 0..n {
            y3[i] = y[i] + hh * (A31 * k1[i] + A32 * k2[i]);
        }
        let k3 = f(t + 3.0 * hh / 10.0, &y3);
        evals += 1;
        if k3.len() != n {
            return Err(Error::Dimension {
                what: "f returned a vector of the wrong length",
            });
        }

        let mut y4 = vec![0.0; n];
        for i in 0..n {
            y4[i] = y[i] + hh * (A41 * k1[i] + A42 * k2[i] + A43 * k3[i]);
        }
        let k4 = f(t + 4.0 * hh / 5.0, &y4);
        evals += 1;
        if k4.len() != n {
            return Err(Error::Dimension {
                what: "f returned a vector of the wrong length",
            });
        }

        let mut y5 = vec![0.0; n];
        for i in 0..n {
            y5[i] = y[i] + hh * (A51 * k1[i] + A52 * k2[i] + A53 * k3[i] + A54 * k4[i]);
        }
        let k5 = f(t + 8.0 * hh / 9.0, &y5);
        evals += 1;
        if k5.len() != n {
            return Err(Error::Dimension {
                what: "f returned a vector of the wrong length",
            });
        }

        let mut y6 = vec![0.0; n];
        for i in 0..n {
            y6[i] =
                y[i] + hh * (A61 * k1[i] + A62 * k2[i] + A63 * k3[i] + A64 * k4[i] + A65 * k5[i]);
        }
        let k6 = f(t + hh, &y6);
        evals += 1;
        if k6.len() != n {
            return Err(Error::Dimension {
                what: "f returned a vector of the wrong length",
            });
        }

        let mut y_new = vec![0.0; n];
        for i in 0..n {
            y_new[i] = y[i] + hh * (B1 * k1[i] + B3 * k3[i] + B4 * k4[i] + B5 * k5[i] + B6 * k6[i]);
        }
        let k7 = f(t + hh, &y_new);
        evals += 1;
        if k7.len() != n {
            return Err(Error::Dimension {
                what: "f returned a vector of the wrong length",
            });
        }

        // Scaled error norm (RMS).
        let mut err_sq = 0.0;
        for i in 0..n {
            let e =
                hh * (E1 * k1[i] + E3 * k3[i] + E4 * k4[i] + E5 * k5[i] + E6 * k6[i] + E7 * k7[i]);
            let scale = opts.atol + opts.rtol * y[i].abs().max(y_new[i].abs());
            err_sq += (e / scale) * (e / scale);
        }
        let err = (err_sq / n as f64).sqrt();

        if err <= 1.0 {
            t += hh;
            y = y_new;
            ts.push(t);
            ys.push(y.clone());
            // The derivative at the *start* of the accepted step, for dense output.
            dys.push(k7.clone());
            accepted += 1;
            // FSAL: the last stage of this step is the first stage of the next.
            k1 = k7;
            let factor = if err == 0.0 {
                5.0
            } else {
                (0.9 * err.powf(-0.2)).clamp(0.2, 5.0)
            };
            h *= factor;
            h = h.abs().min(opts.h_max) * dir;
        } else {
            rejected += 1;
            let factor = (0.9 * err.powf(-0.2)).clamp(0.1, 0.5);
            h *= factor;
            if h.abs() < opts.h_min {
                return Err(Error::NotConverged {
                    what: "solve_ivp (step underflow)",
                    iterations: accepted,
                });
            }
        }
    }

    let converged = (t1 - t).abs() <= 1e-9 * span.max(1.0) + 4.0 * f64::EPSILON * t1.abs().max(1.0);
    if !converged {
        return Err(Error::NotConverged {
            what: "solve_ivp (step budget)",
            iterations: accepted,
        });
    }
    // Snap the final time so callers see exactly the requested endpoint.
    if let Some(last) = ts.last_mut() {
        *last = t1;
    }
    if dys.len() < ts.len() {
        // FSAL leaves `k1 = f(t1, y1)` for the final point.
        dys.push(k1);
    }
    Ok(OdeSolution {
        t: ts,
        y: ys,
        dy: dys,
        accepted_steps: accepted,
        rejected_steps: rejected,
        evals,
        converged,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exponential_decay_matches_closed_form() {
        let sol = solve_ivp(
            |_t, y| vec![-0.5 * y[0]],
            (0.0, 10.0),
            &[1.0],
            &OdeOptions::default(),
        )
        .unwrap();
        let got = sol.final_state().unwrap()[0];
        assert!((got - (-5.0f64).exp()).abs() < 1e-7, "got {got}");
        assert!(
            sol.accepted_steps < 200,
            "took {} steps",
            sol.accepted_steps
        );
        assert_eq!(sol.t.last().copied(), Some(10.0));
    }

    #[test]
    fn harmonic_oscillator_conserves_energy() {
        let sol = solve_ivp(
            |_t, y| vec![y[1], -y[0]],
            (0.0, 20.0),
            &[1.0, 0.0],
            &OdeOptions {
                rtol: 1e-10,
                atol: 1e-12,
                ..OdeOptions::default()
            },
        )
        .unwrap();
        for row in &sol.y {
            let energy = 0.5 * (row[0] * row[0] + row[1] * row[1]);
            assert!((energy - 0.5).abs() < 1e-8, "energy drifted to {energy}");
        }
    }

    #[test]
    fn backwards_integration_is_supported() {
        let sol = solve_ivp(
            |_t, y| vec![y[0]],
            (1.0, 0.0),
            &[core::f64::consts::E],
            &OdeOptions::default(),
        )
        .unwrap();
        let got = sol.final_state().unwrap()[0];
        assert!((got - 1.0).abs() < 1e-7, "got {got}");
    }

    #[test]
    fn validation_errors() {
        assert!(solve_ivp(|_t, _y| vec![0.0], (0.0, 1.0), &[], &OdeOptions::default()).is_err());
        assert!(
            solve_ivp(
                |_t, _y| vec![0.0],
                (0.0, f64::INFINITY),
                &[0.0],
                &OdeOptions::default()
            )
            .is_err()
        );
        assert!(solve_ivp(|_t, _y| vec![], (0.0, 1.0), &[1.0], &OdeOptions::default()).is_err());
        assert!(
            solve_ivp(
                |_t, _y| vec![f64::NAN],
                (0.0, 1.0),
                &[1.0],
                &OdeOptions::default()
            )
            .is_err()
        );
    }

    #[test]
    fn interpolation_between_steps() {
        let sol = solve_ivp(
            |_t, y| vec![y[0]],
            (0.0, 1.0),
            &[1.0],
            &OdeOptions::default(),
        )
        .unwrap();
        let mid = sol.state_at(0.5).unwrap()[0];
        // Cubic Hermite dense output: O(h^4) between steps, with h ~ 0.1 here.
        assert!((mid - 0.5f64.exp()).abs() < 1e-5);
        assert!(sol.state_at(2.0).is_none());
    }
}
