//! Time-series tools: autocorrelation, a unit-root test and exact-MLE ARIMA.
//!
//! [`Arima`] lives in a private submodule and is re-exported here. This module
//! holds the correlation and unit-root tools it builds on.

use crate::error::{Error, Result};
use crate::pval::t_pvalue;

mod arima;

pub use arima::Arima;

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
    use super::{acf, adfuller, pacf};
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
}
