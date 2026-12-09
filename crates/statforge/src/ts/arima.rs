//! ARIMA fitting.
//!
//! The estimator is **conditional sum of squares** (CSS): it conditions on the
//! first `max(p, q)` observations and minimises the residual sum of squares
//! with Nelder–Mead. That is the estimator `statsmodels` uses when
//! `method="css"`; it is consistent and fast, but it is not exact maximum
//! likelihood and it does not report parameter uncertainty. The exact-MLE
//! replacement lands in this module in the next unit.

use crate::error::{Error, Result};

/// A fitted ARIMA model (`p`, `d`, `q`).
#[derive(Debug, Clone)]
pub struct Arima {
    /// Autoregressive coefficients.
    pub ar: Vec<f64>,
    /// Moving-average coefficients.
    pub ma: Vec<f64>,
    /// Intercept of the differenced series.
    pub intercept: f64,
    /// Number of differences.
    pub d: usize,
    /// Residual variance estimate.
    pub sigma2: f64,
    /// Conditional Gaussian log-likelihood.
    pub loglik: f64,
    /// Akaike information criterion.
    pub aic: f64,
    /// Order `(p, d, q)`.
    pub order: (usize, usize, usize),
    /// Residuals on the differenced series (zero for the first `max(p, q)`).
    pub residuals: Vec<f64>,
    differenced: Vec<f64>,
    last_levels: Vec<f64>,
}

impl Arima {
    /// Fit an ARIMA model by conditional sum of squares.
    ///
    /// # Errors
    ///
    /// [`Error::InvalidValue`] for `d > 2`, a series too short for the requested
    /// order, or a constant series; [`Error::Convergence`] if the optimiser
    /// fails to produce a finite fit.
    pub fn fit(x: &[f64], p: usize, d: usize, q: usize) -> Result<Self> {
        if d > 2 {
            return Err(Error::InvalidValue(
                "only d = 0, 1 or 2 is supported".into(),
            ));
        }
        if x.len() < p + q + 4 {
            return Err(Error::InvalidValue(format!(
                "series of length {} is too short for ARIMA({p},{d},{q})",
                x.len()
            )));
        }
        if x.iter().any(|v| !v.is_finite()) {
            return Err(Error::InvalidValue(
                "series contains non-finite values".into(),
            ));
        }
        let mut series = x.to_vec();
        for _ in 0..d {
            series = (1..series.len())
                .map(|i| series[i] - series[i - 1])
                .collect();
        }
        let mean = series.iter().sum::<f64>() / series.len() as f64;
        let variance: f64 = series.iter().map(|v| (v - mean).powi(2)).sum();
        if variance <= 0.0 {
            return Err(Error::InvalidValue("differenced series is constant".into()));
        }

        let start = p.max(q);
        let problem = CssProblem {
            y: series.clone(),
            p,
            q,
            start,
        };
        let mut initial = vec![mean];
        initial.extend(std::iter::repeat_n(0.0, p));
        initial.extend(std::iter::repeat_n(0.0, q));
        let (params, sse) = nelder_mead(
            |candidate| problem.sse(candidate),
            &initial,
            0.1,
            2_000,
            1e-10,
        );
        if !sse.is_finite() {
            return Err(Error::Convergence { iterations: 2_000 });
        }
        let residuals = problem.residuals(&params);
        let effective = (series.len() - start) as f64;
        let sigma2 = sse / (effective - (p + q + 1) as f64).max(1.0);
        let loglik = if sse > 0.0 {
            -0.5 * effective * ((2.0 * std::f64::consts::PI * sse / effective).ln() + 1.0)
        } else {
            f64::INFINITY
        };
        let aic = -2.0 * loglik + 2.0 * (p + q + 2) as f64;

        let last_levels = if d == 0 {
            Vec::new()
        } else {
            x[x.len() - d..].to_vec()
        };
        Ok(Self {
            ar: params[1..=p].to_vec(),
            ma: params[1 + p..].to_vec(),
            intercept: params[0],
            d,
            sigma2,
            loglik,
            aic,
            order: (p, d, q),
            residuals,
            differenced: series,
            last_levels,
        })
    }

    /// Forecast `horizon` steps beyond the training sample.
    ///
    /// # Errors
    ///
    /// [`Error::InvalidValue`] for a zero horizon.
    pub fn forecast(&self, horizon: usize) -> Result<Vec<f64>> {
        if horizon == 0 {
            return Err(Error::InvalidValue("horizon must be at least 1".into()));
        }
        let p = self.ar.len();
        let q = self.ma.len();
        let mut levels = self.differenced.clone();
        let mut innovations = self.residuals.clone();
        innovations.resize(levels.len() + horizon, 0.0);
        let original_length = levels.len();
        for step in 0..horizon {
            let t = original_length + step;
            let mut prediction = self.intercept;
            for i in 0..p {
                prediction += self.ar[i] * levels[t - 1 - i];
            }
            for j in 0..q {
                prediction += self.ma[j] * innovations[t - 1 - j];
            }
            levels.push(prediction);
        }
        let differenced_forecast = levels[original_length..].to_vec();
        Ok(self.integrate(&differenced_forecast))
    }

    fn integrate(&self, differenced: &[f64]) -> Vec<f64> {
        match self.d {
            1 => {
                let mut last = *self.last_levels.last().unwrap_or(&0.0);
                differenced
                    .iter()
                    .map(|w| {
                        last += w;
                        last
                    })
                    .collect()
            }
            2 => {
                let mut previous = *self.last_levels.first().unwrap_or(&0.0);
                let mut last = *self.last_levels.last().unwrap_or(&0.0);
                differenced
                    .iter()
                    .map(|w| {
                        let next = w + 2.0 * last - previous;
                        previous = last;
                        last = next;
                        next
                    })
                    .collect()
            }
            _ => differenced.to_vec(),
        }
    }
}

struct CssProblem {
    y: Vec<f64>,
    p: usize,
    q: usize,
    start: usize,
}

impl CssProblem {
    fn residuals(&self, params: &[f64]) -> Vec<f64> {
        let mut innovations = vec![0.0; self.y.len()];
        for t in self.start..self.y.len() {
            let mut prediction = params[0];
            for i in 0..self.p {
                prediction += params[1 + i] * self.y[t - 1 - i];
            }
            for j in 0..self.q {
                prediction += params[1 + self.p + j] * innovations[t - 1 - j];
            }
            innovations[t] = self.y[t] - prediction;
        }
        innovations
    }

    fn sse(&self, params: &[f64]) -> f64 {
        if params.iter().any(|v| !v.is_finite()) {
            return f64::MAX;
        }
        let innovations = self.residuals(params);
        let sse: f64 = innovations[self.start..].iter().map(|e| e * e).sum();
        if sse.is_finite() { sse } else { f64::MAX }
    }
}

/// Nelder–Mead simplex minimiser.
///
/// A local derivative-free optimiser is enough for the 1–7 dimensional CSS
/// problems here, and keeps `statforge` free of an optimisation dependency.
fn nelder_mead<F>(
    objective: F,
    start: &[f64],
    step: f64,
    max_iter: usize,
    tolerance: f64,
) -> (Vec<f64>, f64)
where
    F: Fn(&[f64]) -> f64,
{
    let n = start.len();
    if n == 0 {
        return (Vec::new(), objective(&[]));
    }
    let mut simplex: Vec<(Vec<f64>, f64)> = Vec::with_capacity(n + 1);
    simplex.push((start.to_vec(), objective(start)));
    for i in 0..n {
        let mut point = start.to_vec();
        let delta = if point[i].abs() > 1e-8 {
            step * point[i].abs()
        } else {
            step
        };
        point[i] += delta;
        let value = objective(&point);
        simplex.push((point, value));
    }

    for _ in 0..max_iter {
        simplex.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal));
        let best = simplex[0].1;
        let worst = simplex[n].1;
        if (worst - best).abs() <= tolerance * (1.0 + best.abs()) {
            break;
        }
        let mut centroid = vec![0.0; n];
        for vertex in &simplex[..n] {
            for i in 0..n {
                centroid[i] += vertex.0[i] / n as f64;
            }
        }
        let worst_point = simplex[n].0.clone();
        let reflected: Vec<f64> = (0..n)
            .map(|i| centroid[i] + (centroid[i] - worst_point[i]))
            .collect();
        let reflected_value = objective(&reflected);
        if reflected_value < simplex[0].1 {
            let expanded: Vec<f64> = (0..n)
                .map(|i| centroid[i] + 2.0 * (centroid[i] - worst_point[i]))
                .collect();
            let expanded_value = objective(&expanded);
            simplex[n] = if expanded_value < reflected_value {
                (expanded, expanded_value)
            } else {
                (reflected, reflected_value)
            };
        } else if reflected_value < simplex[n - 1].1 {
            simplex[n] = (reflected, reflected_value);
        } else {
            let contracted: Vec<f64> = (0..n)
                .map(|i| centroid[i] + 0.5 * (worst_point[i] - centroid[i]))
                .collect();
            let contracted_value = objective(&contracted);
            if contracted_value < simplex[n].1 {
                simplex[n] = (contracted, contracted_value);
            } else {
                let best_point = simplex[0].0.clone();
                for vertex in simplex.iter_mut().skip(1) {
                    for i in 0..n {
                        vertex.0[i] = best_point[i] + 0.5 * (vertex.0[i] - best_point[i]);
                    }
                    vertex.1 = objective(&vertex.0);
                }
            }
        }
    }
    simplex.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal));
    (simplex[0].0.clone(), simplex[0].1)
}

#[cfg(test)]
mod tests {
    use super::Arima;

    /// Deterministic xorshift noise in `[-0.5, 0.5)`.
    fn noise(n: usize, mut state: u64) -> Vec<f64> {
        (0..n)
            .map(|_| {
                state ^= state << 13;
                state ^= state >> 7;
                state ^= state << 17;
                ((state >> 11) as f64) / ((1_u64 << 53) as f64) - 0.5
            })
            .collect()
    }

    fn ar1(n: usize, phi: f64, seed: u64) -> Vec<f64> {
        let shocks = noise(n, seed);
        let mut x = vec![0.0_f64];
        for i in 1..n {
            x.push(phi * x[i - 1] + shocks[i]);
        }
        x
    }

    #[test]
    fn ar1_recovers_its_coefficient_and_forecasts() {
        let x = ar1(800, 0.7, 0xDEAD_BEEF_CAFE_1234);
        let model = Arima::fit(&x[200..], 1, 0, 0).unwrap();
        assert!((model.ar[0] - 0.7).abs() < 0.1, "phi = {}", model.ar[0]);
        let forecast = model.forecast(3).unwrap();
        assert_eq!(forecast.len(), 3);
        assert!(forecast.iter().all(|v| v.is_finite()));
    }

    #[test]
    fn arima_with_differencing_forecasts_on_the_original_scale() {
        let shocks = noise(100, 0x0BAD_F00D_DEAD_BEEF);
        let x: Vec<f64> = (0..100)
            .map(|i| 10.0 + 0.5 * i as f64 + shocks[i])
            .collect();
        let model = Arima::fit(&x, 1, 1, 0).unwrap();
        let forecast = model.forecast(2).unwrap();
        assert_eq!(forecast.len(), 2);
        assert!(forecast[0] > 40.0 && forecast[0] < 80.0, "{forecast:?}");
        assert!(forecast[1].is_finite());
    }

    #[test]
    fn invalid_orders_are_rejected() {
        let x: Vec<f64> = (0..5).map(f64::from).collect();
        assert!(Arima::fit(&x, 1, 3, 0).is_err());
        assert!(Arima::fit(&x, 2, 0, 2).is_err());
        let longer: Vec<f64> = (0..40).map(f64::from).collect();
        assert!(Arima::fit(&longer, 1, 0, 0).unwrap().forecast(0).is_err());
    }
}
