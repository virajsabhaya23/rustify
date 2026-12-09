//! Time-series tools: autocorrelation, a unit-root test and a small ARIMA.
//!
//! The ARIMA estimator is **conditional sum of squares** (CSS): it conditions on
//! the first `max(p, q)` observations and minimises the residual sum of squares
//! with Nelder–Mead. That is the estimator `statsmodels` uses when
//! `method="css"`; it is consistent and fast, but it is not exact maximum
//! likelihood and it does not report parameter uncertainty.

use crate::error::{Error, Result};
use crate::pval::t_pvalue;

/// Sample autocorrelation function, biased (divide by `n`) estimator.
///
/// Index `0` is lag 0 and is always `1.0`.
///
/// # Errors
///
/// [`Error::InvalidValue`] for fewer than two observations, `nlags >= n`, or a
/// constant series.
pub fn acf(x: &[f64], nlags: usize) -> Result<Vec<f64>> {
    let n = x.len();
    if n < 2 {
        return Err(Error::InvalidValue(
            "autocorrelation needs at least two observations".into(),
        ));
    }
    if nlags >= n {
        return Err(Error::InvalidValue(format!(
            "nlags ({nlags}) must be smaller than the series length ({n})"
        )));
    }
    let mean = x.iter().sum::<f64>() / n as f64;
    let denominator: f64 = x.iter().map(|v| (v - mean).powi(2)).sum();
    if denominator <= 0.0 {
        return Err(Error::InvalidValue("series is constant".into()));
    }
    let mut out = Vec::with_capacity(nlags + 1);
    out.push(1.0);
    for lag in 1..=nlags {
        let numerator: f64 = (lag..n).map(|t| (x[t] - mean) * (x[t - lag] - mean)).sum();
        out.push(numerator / denominator);
    }
    Ok(out)
}

/// Partial autocorrelation function via the Durbin–Levinson recursion.
///
/// Index `0` is lag 0 and is `1.0`; index `k` is the lag-`k` partial
/// autocorrelation.
///
/// # Errors
///
/// As [`acf`], plus [`Error::InvalidValue`] if the recursion becomes singular
/// (a perfectly predictable series).
pub fn pacf(x: &[f64], nlags: usize) -> Result<Vec<f64>> {
    let r = acf(x, nlags)?;
    let mut phi = vec![vec![0.0_f64; nlags + 1]; nlags + 1];
    let mut out = vec![1.0; nlags + 1];
    if nlags == 0 {
        return Ok(out);
    }
    phi[1][1] = r[1];
    out[1] = r[1];
    for k in 2..=nlags {
        let mut numerator = r[k];
        for j in 1..k {
            numerator -= phi[k - 1][j] * r[k - j];
        }
        let mut denominator = 1.0;
        for j in 1..k {
            denominator -= phi[k - 1][j] * r[j];
        }
        if denominator.abs() < 1e-12 {
            return Err(Error::InvalidValue(
                "partial autocorrelation is singular for this series".into(),
            ));
        }
        let value = numerator / denominator;
        phi[k][k] = value;
        for j in 1..k {
            phi[k][j] = phi[k - 1][j] - value * phi[k - 1][k - j];
        }
        out[k] = value;
    }
    Ok(out)
}

/// Result of an augmented Dickey–Fuller test with a constant.
#[derive(Debug, Clone, PartialEq)]
pub struct AdfResult {
    /// t statistic on the lagged level coefficient.
    pub stat: f64,
    /// Number of lagged differences included.
    pub lags: usize,
    /// Observations used by the auxiliary regression.
    pub nobs: usize,
    /// `MacKinnon` asymptotic critical values at 1%, 5% and 10%.
    pub crit_values: [f64; 3],
    /// Not computed in 0.1; see the crate limitations.
    pub p_value: Option<f64>,
    /// Whether the unit-root null is rejected at 5%.
    pub stationary_5pct: bool,
}

/// Augmented Dickey–Fuller test with a constant (no trend).
///
/// Critical values are `MacKinnon`'s asymptotic values for the constant-only
/// specification: `-3.43`, `-2.86`, `-2.57`. A p-value needs `MacKinnon`'s full
/// response surface, so `p_value` is `None` in 0.1 rather than an approximation
/// dressed up as a p-value.
///
/// # Errors
///
/// [`Error::InvalidValue`] for a short or constant series, or when
/// `n <= 2 * maxlag + 3` so the auxiliary regression has no residual degrees of
/// freedom.
pub fn adfuller(x: &[f64], maxlag: usize) -> Result<AdfResult> {
    let n = x.len();
    if n < 6 {
        return Err(Error::InvalidValue(
            "ADF needs at least six observations".into(),
        ));
    }
    if x.iter().any(|v| !v.is_finite()) {
        return Err(Error::InvalidValue(
            "series contains non-finite values".into(),
        ));
    }
    if maxlag + 4 >= n {
        return Err(Error::InvalidValue(format!(
            "maxlag ({maxlag}) is too large for {n} observations"
        )));
    }
    let differences: Vec<f64> = (1..n).map(|i| x[i] - x[i - 1]).collect();
    let columns = 2 + maxlag;
    let rows = n - maxlag - 1;
    if rows <= columns {
        return Err(Error::InvalidValue(format!(
            "ADF regression has {rows} rows for {columns} parameters"
        )));
    }

    let mut design = nalgebra::DMatrix::<f64>::zeros(rows, columns);
    let mut response = vec![0.0; rows];
    for (row, t) in ((maxlag + 1)..n).enumerate() {
        design[(row, 0)] = 1.0;
        design[(row, 1)] = x[t - 1];
        for lag in 1..=maxlag {
            design[(row, 1 + lag)] = differences[t - 1 - lag];
        }
        response[row] = differences[t - 1];
    }
    let names: Vec<String> = (0..columns).map(|j| format!("beta{j}")).collect();
    let (params, r_inv) = crate::ols::solve_qr(&design, &response, &names)?;

    let fitted: Vec<f64> = (0..rows)
        .map(|i| (0..columns).map(|j| design[(i, j)] * params[j]).sum())
        .collect();
    let ssr: f64 = response
        .iter()
        .zip(&fitted)
        .map(|(y, f)| (y - f).powi(2))
        .sum();
    let df_resid = (rows - columns) as f64;
    let sigma2 = ssr / df_resid;
    let covariance = &r_inv * r_inv.transpose();
    let se = (covariance[(1, 1)].max(0.0) * sigma2).sqrt();
    if !se.is_finite() || se <= 0.0 {
        return Err(Error::InvalidValue(
            "ADF regression is singular; the series may be constant".into(),
        ));
    }
    let stat = params[1] / se;
    let crit_values = [-3.43, -2.86, -2.57];
    Ok(AdfResult {
        stat,
        lags: maxlag,
        nobs: rows,
        crit_values,
        p_value: None,
        stationary_5pct: stat < crit_values[1],
    })
}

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

/// Two-sided t test that an autocorrelation is zero, using Bartlett's
/// large-sample standard error `1/√n`.
#[must_use]
pub fn acf_significance(acf_value: f64, n: usize, lag: usize) -> f64 {
    if n == 0 || lag == 0 {
        return f64::NAN;
    }
    let se = 1.0 / (n as f64).sqrt();
    t_pvalue((acf_value / se).abs(), (n - 1) as f64)
}

#[cfg(test)]
mod tests {
    use super::{Arima, acf, adfuller, pacf};
    use crate::error::Error;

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
    fn acf_of_a_linear_trend_decays_slowly() {
        let x: Vec<f64> = (0..20).map(f64::from).collect();
        let r = acf(&x, 5).unwrap();
        assert_eq!(r[0], 1.0);
        assert!(r[1] > 0.8, "{r:?}");
        assert!(r.windows(2).all(|w| w[0] >= w[1]));
    }

    #[test]
    fn acf_of_white_noise_is_small() {
        let x = noise(400, 0x2545_F491_4F6C_DD1D);
        let r = acf(&x, 5).unwrap();
        assert!(r[1..].iter().all(|v| v.abs() < 0.25), "{r:?}");
    }

    #[test]
    fn pacf_of_ar1_cuts_off_after_lag_one() {
        let x = ar1(2_000, 0.7, 0x9E37_79B9_7F4A_7C15);
        let r = pacf(&x[1_500..], 5).unwrap();
        assert!(r[1] > 0.55, "{r:?}");
        assert!(r[2].abs() < 0.15, "{r:?}");
    }

    #[test]
    fn adf_rejects_a_stationary_series() {
        let shocks = noise(120, 0x1234_5678_9ABC_DEF1);
        let stationary: Vec<f64> = (0..120)
            .map(|i| ((i as f64) * 0.7).sin() + 0.2 * shocks[i])
            .collect();
        let result = adfuller(&stationary, 2).unwrap();
        assert!(result.stat < -3.43, "stat = {}", result.stat);
        assert!(result.stationary_5pct);
        assert_eq!(result.crit_values, [-3.43, -2.86, -2.57]);
        assert!(result.p_value.is_none());
    }

    #[test]
    fn adf_input_validation() {
        assert!(matches!(
            adfuller(&[1.0, 2.0, 3.0], 1),
            Err(Error::InvalidValue(_))
        ));
        let x: Vec<f64> = (0..10).map(f64::from).collect();
        assert!(adfuller(&x, 20).is_err());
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
