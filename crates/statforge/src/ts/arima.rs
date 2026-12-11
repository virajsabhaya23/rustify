//! ARIMA by exact maximum likelihood.
//!
//! The likelihood is the exact Gaussian likelihood of the `d`-th differences,
//! computed by a Kalman filter initialised from the stationary ARMA covariance.
//! The residual variance is concentrated out. Coefficients are estimated by
//! BFGS on a partial-autocorrelation parameterisation that makes the AR
//! polynomial stationary and the MA polynomial invertible. Standard errors are
//! observed information from a numerical Hessian of the profile likelihood,
//! with a one-sided fallback where a central step would leave the boundary.
//!
//! Every one of the `n - d` differences contributes to the likelihood; nothing
//! is conditioned away, unlike conditional sum of squares.
//!
//! # Limitations
//!
//! * No seasonal terms, exogenous regressors, missing values or forecast
//!   intervals. Forecasts are point forecasts.
//! * `d` must be 0, 1 or 2, and `p + q` must not exceed 20 (the stationary
//!   covariance is a dense `(p + q)^2` solve). Forecast horizons above
//!   1,000,000 are rejected.
//! * The ARMA likelihood can have local maxima; a deterministic
//!   Hannan–Rissanen start and a zero start are tried, but no global optimum is
//!   promised.

use crate::error::{Error, Result};
use nalgebra::{DMatrix, DVector};
use numforge::optimize::{self, OptOptions};

/// Largest supported `p + q`.
const MAX_ORDER: usize = 20;
/// Largest accepted forecast horizon, so a bad call cannot attempt a huge
/// allocation.
const MAX_FORECAST: usize = 1_000_000;
/// The transform stops just inside the unit circle so the covariance is finite.
const PACF_LIMIT: f64 = 1.0 - 1e-9;
/// Objective sentinel for a parameter vector that is not a valid model.
const BAD_OBJECTIVE: f64 = 1e100;

/// A fitted ARIMA model (`p`, `d`, `q`).
#[derive(Debug, Clone)]
pub struct Arima {
    /// Autoregressive coefficients. The AR polynomial is stationary.
    pub ar: Vec<f64>,
    /// Moving-average coefficients, with the sign of
    /// `w_t = ... + theta_1 e_{t-1} + e_t`. The MA polynomial is invertible.
    pub ma: Vec<f64>,
    /// Mean of the `d`-th differences (the process mean when `d = 0` and the
    /// drift when `d = 1`).
    pub intercept: f64,
    /// Number of differences.
    pub d: usize,
    /// Maximum-likelihood residual variance: the filter's variance-weighted
    /// sum of squared innovations divided by `n - d`.
    pub sigma2: f64,
    /// Exact concentrated Gaussian log-likelihood.
    pub loglik: f64,
    /// Akaike information criterion, `-2 loglik + 2 (p + q + 2)`.
    pub aic: f64,
    /// Order `(p, d, q)`.
    pub order: (usize, usize, usize),
    /// One-step-ahead innovations on the differenced scale, length `n - d`.
    pub residuals: Vec<f64>,
    /// Observed-information standard errors of the profile likelihood in
    /// `[intercept, ar..., ma..., sigma2]` order; the `sigma2` entry comes from
    /// the concentrated variance.
    pub se: Vec<f64>,
    differenced: Vec<f64>,
    last_levels: Vec<f64>,
}

impl Arima {
    /// Fit an ARIMA model by exact maximum likelihood.
    ///
    /// The intercept is the mean of the `d`-th differences. The reported
    /// `sigma2` is the maximum-likelihood estimate on `n - d` observations, and
    /// `se` is the observed information of the profile likelihood.
    ///
    /// # Example
    ///
    /// ```
    /// use statforge::Arima;
    ///
    /// // A deterministic stationary AR(1) sample from an LCG.
    /// let mut state = 0x2545_F491_4F6C_DD1D_u64;
    /// let mut x = vec![0.0_f64];
    /// for i in 1..80 {
    ///     state ^= state << 13;
    ///     state ^= state >> 7;
    ///     state ^= state << 17;
    ///     let shock = ((state >> 11) as f64) / ((1_u64 << 53) as f64) - 0.5;
    ///     x.push(0.5 * x[i - 1] + shock);
    /// }
    /// let model = Arima::fit(&x, 1, 0, 0)?;
    /// assert_eq!(model.ar.len(), 1);
    /// assert_eq!(model.se.len(), 3);
    /// assert!(model.loglik.is_finite());
    /// # Ok::<(), statforge::Error>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`Error::InvalidValue`] for `d > 2`, `p + q > 20`, non-finite data, a
    /// constant differenced series, or fewer than `p + q + 3` usable
    /// observations; [`Error::Convergence`] when no finite maximum and no
    /// positive-definite observed information can be found.
    pub fn fit(x: &[f64], p: usize, d: usize, q: usize) -> Result<Self> {
        if d > 2 {
            return Err(Error::InvalidValue(
                "only d = 0, 1 or 2 is supported".into(),
            ));
        }
        if p > MAX_ORDER || q > MAX_ORDER || p + q > MAX_ORDER {
            return Err(Error::InvalidValue(format!(
                "p + q = {} exceeds the supported maximum of {MAX_ORDER}",
                p.saturating_add(q)
            )));
        }
        if x.iter().any(|v| !v.is_finite()) {
            return Err(Error::InvalidValue(
                "series contains non-finite values".into(),
            ));
        }
        let mut series = x.to_vec();
        for _ in 0..d {
            series = series.windows(2).map(|pair| pair[1] - pair[0]).collect();
        }
        let n = series.len();
        if n <= p + q + 2 {
            return Err(Error::InvalidValue(format!(
                "series has {n} usable observations for ARIMA({p},{d},{q}); need more than {}",
                p + q + 2
            )));
        }
        if series.iter().any(|v| !v.is_finite()) {
            return Err(Error::InvalidValue(
                "differenced series contains non-finite values".into(),
            ));
        }
        let mean = series.iter().sum::<f64>() / n as f64;
        let variance: f64 = series.iter().map(|v| (v - mean).powi(2)).sum();
        if variance <= 0.0 {
            return Err(Error::InvalidValue("differenced series is constant".into()));
        }

        let fitted = exact_fit(&series, p, q)?;
        let aic = -2.0 * fitted.loglik + 2.0 * (p + q + 2) as f64;
        let last_levels = if d == 0 {
            Vec::new()
        } else {
            x[x.len() - d..].to_vec()
        };
        Ok(Self {
            ar: fitted.ar,
            ma: fitted.ma,
            intercept: fitted.intercept,
            d,
            sigma2: fitted.sigma2,
            loglik: fitted.loglik,
            aic,
            order: (p, d, q),
            residuals: fitted.innovations,
            se: fitted.se,
            differenced: series,
            last_levels,
        })
    }

    /// Forecast `horizon` steps beyond the training sample.
    ///
    /// Forecasts are conditional means; they do not include parameter
    /// uncertainty or forecast intervals.
    ///
    /// # Errors
    ///
    /// [`Error::InvalidValue`] for a zero horizon or a horizon above 1,000,000.
    pub fn forecast(&self, horizon: usize) -> Result<Vec<f64>> {
        if horizon == 0 {
            return Err(Error::InvalidValue("horizon must be at least 1".into()));
        }
        if horizon > MAX_FORECAST {
            return Err(Error::InvalidValue(format!(
                "horizon {horizon} exceeds the supported maximum of {MAX_FORECAST}"
            )));
        }
        let p = self.ar.len();
        let q = self.ma.len();
        let total = self
            .differenced
            .len()
            .checked_add(horizon)
            .ok_or_else(|| Error::InvalidValue("forecast horizon is too large".into()))?;
        let too_large = || Error::InvalidValue("forecast horizon is too large".into());
        let mut levels = self.differenced.clone();
        let mut innovations = self.residuals.clone();
        levels.try_reserve(horizon).map_err(|_| too_large())?;
        innovations
            .try_reserve(total - innovations.len())
            .map_err(|_| too_large())?;
        innovations.resize(total, 0.0);
        let original_length = levels.len();
        for step in 0..horizon {
            let t = original_length + step;
            let mut prediction = self.intercept;
            for i in 0..p {
                prediction += self.ar[i] * (levels[t - 1 - i] - self.intercept);
            }
            for j in 0..q {
                prediction += self.ma[j] * innovations[t - 1 - j];
            }
            levels.push(prediction);
        }
        let differenced_forecast = levels[original_length..].to_vec();
        Ok(self.integrate(&differenced_forecast))
    }

    /// Names of the parameters in [`Arima::se`] order.
    #[must_use]
    pub fn param_names(&self) -> Vec<String> {
        let mut names = vec!["intercept".to_string()];
        for lag in 1..=self.order.0 {
            names.push(format!("ar.L{lag}"));
        }
        for lag in 1..=self.order.2 {
            names.push(format!("ma.L{lag}"));
        }
        names.push("sigma2".to_string());
        names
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

/// Result of one exact-likelihood evaluation.
#[derive(Debug, Clone)]
struct Likelihood {
    loglik: f64,
    sigma2: f64,
    innovations: Vec<f64>,
}

/// Linear state-space matrices for the innovations form of an ARMA process.
struct StateSpace {
    transition: DMatrix<f64>,
    loading: DVector<f64>,
    observation: DVector<f64>,
}

/// A starting point for the exact fit.
struct Start {
    mu: f64,
    ar: Vec<f64>,
    ma: Vec<f64>,
}

/// A finite candidate returned by the optimiser.
struct Candidate {
    intercept: f64,
    ar: Vec<f64>,
    ma: Vec<f64>,
    likelihood: Likelihood,
}

/// The fitted values the public struct is built from.
struct ExactFit {
    intercept: f64,
    ar: Vec<f64>,
    ma: Vec<f64>,
    sigma2: f64,
    loglik: f64,
    innovations: Vec<f64>,
    se: Vec<f64>,
}

/// Build the state-space form of an ARMA(`p`, `q`) process.
///
/// The state holds the current centred level and its lags, plus the current and
/// lagged innovations. A pure moving average needs one extra state because the
/// current level and the current innovation are different quantities.
fn state_space(ar: &[f64], ma: &[f64]) -> StateSpace {
    let p = ar.len();
    let q = ma.len();
    if p == 0 {
        let m = q + 1;
        let mut transition = DMatrix::zeros(m, m);
        let mut loading = DVector::zeros(m);
        let mut observation = DVector::zeros(m);
        observation[0] = 1.0;
        for (j, &theta) in ma.iter().enumerate() {
            transition[(0, j + 1)] = theta;
        }
        for j in 2..m {
            transition[(j, j - 1)] = 1.0;
        }
        loading[0] = 1.0;
        if q > 0 {
            loading[1] = 1.0;
        }
        return StateSpace {
            transition,
            loading,
            observation,
        };
    }
    let m = p + q;
    let mut transition = DMatrix::zeros(m, m);
    let mut loading = DVector::zeros(m);
    let mut observation = DVector::zeros(m);
    observation[0] = 1.0;
    for (i, &phi) in ar.iter().enumerate() {
        transition[(0, i)] = phi;
    }
    for (j, &theta) in ma.iter().enumerate() {
        transition[(0, p + j)] = theta;
    }
    for i in 1..p {
        transition[(i, i - 1)] = 1.0;
    }
    loading[0] = 1.0;
    if q > 0 {
        loading[p] = 1.0;
        for j in 1..q {
            transition[(p + j, p + j - 1)] = 1.0;
        }
    }
    StateSpace {
        transition,
        loading,
        observation,
    }
}

/// Covariance of the stationary state, solving `P = T P T' + R R'`.
fn stationary_covariance(
    transition: &DMatrix<f64>,
    loading: &DVector<f64>,
) -> Option<DMatrix<f64>> {
    let m = transition.nrows();
    if m == 0 || transition.ncols() != m || loading.len() != m {
        return None;
    }
    let size = m.checked_mul(m)?;
    let mut system = DMatrix::zeros(size, size);
    let mut rhs = DVector::zeros(size);
    for i in 0..m {
        for j in 0..m {
            let row = i * m + j;
            system[(row, row)] = 1.0;
            rhs[row] = loading[i] * loading[j];
            for k in 0..m {
                let left = transition[(i, k)];
                if left == 0.0 {
                    continue;
                }
                for l in 0..m {
                    let right = transition[(j, l)];
                    if right != 0.0 {
                        system[(row, k * m + l)] -= left * right;
                    }
                }
            }
        }
    }
    let solution = system.lu().solve(&rhs)?;
    let mut covariance = DMatrix::zeros(m, m);
    for i in 0..m {
        for j in 0..m {
            covariance[(i, j)] = solution[i * m + j];
        }
    }
    for i in 0..m {
        for j in (i + 1)..m {
            let value = covariance[(i, j)].midpoint(covariance[(j, i)]);
            covariance[(i, j)] = value;
            covariance[(j, i)] = value;
        }
    }
    if covariance.iter().any(|v| !v.is_finite()) {
        return None;
    }
    if (0..m).any(|i| covariance[(i, i)] <= 0.0) {
        return None;
    }
    covariance.clone().cholesky()?;
    Some(covariance)
}

fn symmetrize(matrix: &DMatrix<f64>) -> DMatrix<f64> {
    let mut out = matrix.clone();
    for i in 0..out.nrows() {
        for j in (i + 1)..out.ncols() {
            let value = out[(i, j)].midpoint(out[(j, i)]);
            out[(i, j)] = value;
            out[(j, i)] = value;
        }
    }
    out
}

/// Exact Gaussian log-likelihood of a stationary ARMA process with mean `mu`.
///
/// The variance is concentrated out: the returned `sigma2` is the MLE and the
/// returned `loglik` is the maximised likelihood. `None` means the candidate is
/// not a valid stationary model or the filter met a non-positive variance.
fn innovations_loglik(y: &[f64], mu: f64, ar: &[f64], ma: &[f64]) -> Option<Likelihood> {
    if y.is_empty()
        || !mu.is_finite()
        || y.iter().any(|v| !v.is_finite())
        || ar.iter().chain(ma).any(|v| !v.is_finite())
    {
        return None;
    }
    // The likelihood is defined on the stationary, invertible representation.
    if ar_to_pacf(ar).is_none() || theta_to_pacf(ma).is_none() {
        return None;
    }
    let space = state_space(ar, ma);
    let mut covariance = stationary_covariance(&space.transition, &space.loading)?;
    let mut state = DVector::zeros(space.transition.nrows());
    let mut innovations = Vec::with_capacity(y.len());
    let mut log_variance = 0.0;
    let mut weighted_squares = 0.0;
    for &value in y {
        let predicted_state = &space.transition * &state;
        let predicted_covariance = &space.transition * &covariance * space.transition.transpose()
            + &space.loading * space.loading.transpose();
        let innovation = value - mu - space.observation.dot(&predicted_state);
        let variance = space
            .observation
            .dot(&(&predicted_covariance * &space.observation));
        if !variance.is_finite() || variance <= 0.0 {
            return None;
        }
        log_variance += variance.ln();
        weighted_squares += innovation * innovation / variance;
        let gain = &predicted_covariance * &space.observation / variance;
        state = predicted_state + &gain * innovation;
        let correction = &gain * (space.observation.transpose() * &predicted_covariance);
        let next_covariance = predicted_covariance - correction;
        covariance = symmetrize(&next_covariance);
        innovations.push(innovation);
    }
    let n = y.len() as f64;
    let sigma2 = weighted_squares / n;
    if !sigma2.is_finite() || sigma2 <= 0.0 {
        return None;
    }
    let loglik = -0.5 * (n * std::f64::consts::TAU.ln() + n * sigma2.ln() + log_variance + n);
    Some(Likelihood {
        loglik,
        sigma2,
        innovations,
    })
}

/// AR coefficients from partial autocorrelations (Durbin–Levinson).
fn pacf_to_ar(kappa: &[f64]) -> Vec<f64> {
    let p = kappa.len();
    if p == 0 {
        return Vec::new();
    }
    let mut phi = vec![vec![0.0_f64; p + 1]; p + 1];
    phi[1][1] = kappa[0];
    for k in 2..=p {
        let value = kappa[k - 1];
        phi[k][k] = value;
        for j in 1..k {
            phi[k][j] = phi[k - 1][j] - value * phi[k - 1][k - j];
        }
    }
    phi[p][1..=p].to_vec()
}

/// Partial autocorrelations from AR coefficients, or `None` if non-stationary.
fn ar_to_pacf(ar: &[f64]) -> Option<Vec<f64>> {
    let p = ar.len();
    if p == 0 {
        return Some(Vec::new());
    }
    if ar.iter().any(|v| !v.is_finite()) {
        return None;
    }
    let mut phi = vec![vec![0.0_f64; p + 1]; p + 1];
    phi[p][1..=p].copy_from_slice(ar);
    let mut kappa = vec![0.0_f64; p];
    for k in (1..=p).rev() {
        let value = phi[k][k];
        if !value.is_finite() || value.abs() >= 1.0 {
            return None;
        }
        kappa[k - 1] = value;
        let scale = 1.0 - value * value;
        for j in 1..k {
            phi[k - 1][j] = (phi[k][j] + value * phi[k][k - j]) / scale;
        }
    }
    Some(kappa)
}

/// Invertible MA coefficients from partial autocorrelations.
fn theta_from_pacf(kappa: &[f64]) -> Vec<f64> {
    pacf_to_ar(kappa).into_iter().map(|v| -v).collect()
}

/// Partial autocorrelations of `-theta`, or `None` if `theta` is not invertible.
fn theta_to_pacf(theta: &[f64]) -> Option<Vec<f64>> {
    let negated: Vec<f64> = theta.iter().map(|v| -v).collect();
    ar_to_pacf(&negated)
}

fn zero_start(y: &[f64], p: usize, q: usize) -> Start {
    let mean = y.iter().sum::<f64>() / y.len() as f64;
    Start {
        mu: mean,
        ar: vec![0.0; p],
        ma: vec![0.0; q],
    }
}

/// Hannan–Rissanen starting values from two least-squares regressions.
fn hannan_rissanen_start(y: &[f64], p: usize, q: usize) -> Start {
    let n = y.len();
    let m = ((p + q).max(1) + 3).min(n / 4).min(12);
    if m == 0 || n <= m + 1 {
        return zero_start(y, p, q);
    }
    let rows = n - m;
    let mut design = DMatrix::zeros(rows, m + 1);
    let mut response = vec![0.0; rows];
    for row in 0..rows {
        let t = m + row;
        design[(row, 0)] = 1.0;
        for lag in 1..=m {
            design[(row, lag)] = y[t - lag];
        }
        response[row] = y[t];
    }
    let names: Vec<String> = (0..=m).map(|j| format!("preliminary{j}")).collect();
    let Ok((coefficients, _)) = crate::ols::solve_qr(&design, &response, &names) else {
        return zero_start(y, p, q);
    };
    let mut residuals = vec![0.0; n];
    for t in m..n {
        let mut fitted = coefficients[0];
        for lag in 1..=m {
            fitted += coefficients[lag] * y[t - lag];
        }
        residuals[t] = y[t] - fitted;
    }

    let columns = 1 + p + q;
    if n <= m + columns {
        return zero_start(y, p, q);
    }
    let mut design = DMatrix::zeros(n - m, columns);
    let mut response = vec![0.0; n - m];
    for row in 0..(n - m) {
        let t = m + row;
        design[(row, 0)] = 1.0;
        for i in 0..p {
            design[(row, 1 + i)] = y[t - 1 - i];
        }
        for j in 0..q {
            design[(row, 1 + p + j)] = residuals[t - 1 - j];
        }
        response[row] = y[t];
    }
    let names: Vec<String> = (0..columns).map(|j| format!("start{j}")).collect();
    let Ok((coefficients, _)) = crate::ols::solve_qr(&design, &response, &names) else {
        return zero_start(y, p, q);
    };
    let mut ar = coefficients[1..][..p].to_vec();
    let mut ma = coefficients[1 + p..].to_vec();
    let denominator = 1.0 - ar.iter().sum::<f64>();
    let mu = if denominator.is_finite() && denominator.abs() > 1e-8 {
        coefficients[0] / denominator
    } else {
        zero_start(y, p, q).mu
    };

    let mut scale = 1.0;
    loop {
        let ar_scaled: Vec<f64> = ar.iter().map(|v| v * scale).collect();
        let ma_scaled: Vec<f64> = ma.iter().map(|v| v * scale).collect();
        let ar_ok = p == 0 || ar_to_pacf(&ar_scaled).is_some();
        let ma_ok = q == 0 || theta_to_pacf(&ma_scaled).is_some();
        if ar_ok && ma_ok {
            ar = ar_scaled;
            ma = ma_scaled;
            break;
        }
        scale *= 0.9;
        if scale < 1e-6 {
            return zero_start(y, p, q);
        }
    }
    Start { mu, ar, ma }
}

fn unpack(z: &[f64], p: usize, q: usize) -> (f64, Vec<f64>, Vec<f64>) {
    let mu = z[0];
    let kappa_ar: Vec<f64> = z[1..][..p]
        .iter()
        .map(|v| v.tanh().clamp(-PACF_LIMIT, PACF_LIMIT))
        .collect();
    let kappa_ma: Vec<f64> = z[1 + p..][..q]
        .iter()
        .map(|v| v.tanh().clamp(-PACF_LIMIT, PACF_LIMIT))
        .collect();
    (mu, pacf_to_ar(&kappa_ar), theta_from_pacf(&kappa_ma))
}

fn objective(z: &[f64], y: &[f64], p: usize, q: usize) -> f64 {
    let (mu, ar, ma) = unpack(z, p, q);
    innovations_loglik(y, mu, &ar, &ma).map_or(BAD_OBJECTIVE, |likelihood| -likelihood.loglik)
}

fn transform_start(start: &Start, p: usize, q: usize) -> Option<Vec<f64>> {
    let kappa_ar = if p == 0 {
        Vec::new()
    } else {
        ar_to_pacf(&start.ar).unwrap_or_else(|| vec![0.0; p])
    };
    let kappa_ma = if q == 0 {
        Vec::new()
    } else {
        theta_to_pacf(&start.ma).unwrap_or_else(|| vec![0.0; q])
    };
    let mut z = Vec::with_capacity(1 + p + q);
    z.push(start.mu);
    z.extend(kappa_ar.iter().map(|v| v.clamp(-0.9999, 0.9999).atanh()));
    z.extend(kappa_ma.iter().map(|v| v.clamp(-0.9999, 0.9999).atanh()));
    if z.iter().any(|v| !v.is_finite()) {
        return None;
    }
    Some(z)
}

fn optimize_from(y: &[f64], p: usize, q: usize, start: &Start) -> Option<Candidate> {
    let z0 = transform_start(start, p, q)?;
    let options = OptOptions {
        max_iter: 1_000,
        x_tol: 1e-10,
        f_tol: 1e-12,
        g_tol: 1e-7,
    };
    let optimized = if let Ok(result) = optimize::bfgs(|z| objective(z, y, p, q), &z0, &options) {
        result.x
    } else {
        let fallback = OptOptions {
            max_iter: 20_000,
            x_tol: 1e-9,
            f_tol: 1e-12,
            g_tol: 1e-8,
        };
        optimize::nelder_mead(|z| objective(z, y, p, q), &z0, &fallback)
            .ok()?
            .x
    };
    let (intercept, ar, ma) = unpack(&optimized, p, q);
    let likelihood = innovations_loglik(y, intercept, &ar, &ma)?;
    Some(Candidate {
        intercept,
        ar,
        ma,
        likelihood,
    })
}

fn exact_fit(y: &[f64], p: usize, q: usize) -> Result<ExactFit> {
    let starts = [hannan_rissanen_start(y, p, q), zero_start(y, p, q)];
    let mut best: Option<Candidate> = None;
    for start in starts {
        if let Some(candidate) = optimize_from(y, p, q, &start) {
            let better = best
                .as_ref()
                .is_none_or(|current| candidate.likelihood.loglik > current.likelihood.loglik);
            if better {
                best = Some(candidate);
            }
        }
    }
    let Some(best) = best else {
        return Err(Error::Convergence { iterations: 0 });
    };
    let se = profile_standard_errors(
        y,
        best.intercept,
        &best.ar,
        &best.ma,
        best.likelihood.sigma2,
    )?;
    Ok(ExactFit {
        intercept: best.intercept,
        ar: best.ar,
        ma: best.ma,
        sigma2: best.likelihood.sigma2,
        loglik: best.likelihood.loglik,
        innovations: best.likelihood.innovations,
        se,
    })
}

/// Hessian by central differences, with a one-sided fallback at a boundary.
fn numerical_hessian<F>(base: &[f64], evaluate: &F) -> Option<DMatrix<f64>>
where
    F: Fn(&[f64]) -> Option<f64>,
{
    let k = base.len();
    let at = evaluate(base)?;
    let mut steps = vec![0.0; k];
    let mut plus = vec![false; k];
    let mut minus = vec![false; k];
    let mut direction = vec![1.0; k];
    for i in 0..k {
        steps[i] = 1e-4 * (1.0 + base[i].abs());
        let mut up = base.to_vec();
        let mut down = base.to_vec();
        up[i] += steps[i];
        down[i] -= steps[i];
        plus[i] = evaluate(&up).is_some();
        minus[i] = evaluate(&down).is_some();
        if !plus[i] && !minus[i] {
            return None;
        }
        if !plus[i] {
            direction[i] = -1.0;
        }
    }
    let mut hessian = DMatrix::zeros(k, k);
    for i in 0..k {
        for j in i..k {
            let (hi, hj) = (steps[i], steps[j]);
            let value = if i == j {
                if plus[i] && minus[i] {
                    let mut up = base.to_vec();
                    let mut down = base.to_vec();
                    up[i] += hi;
                    down[i] -= hi;
                    (evaluate(&up)? - 2.0 * at + evaluate(&down)?) / (hi * hi)
                } else {
                    let mut first = base.to_vec();
                    let mut second = base.to_vec();
                    first[i] += direction[i] * hi;
                    second[i] += 2.0 * direction[i] * hi;
                    (at - 2.0 * evaluate(&first)? + evaluate(&second)?) / (hi * hi)
                }
            } else {
                // Prefer the four-corner central difference, but a corner can
                // be invalid even when every single step is valid (a curved
                // boundary). Fall back to a one-sided difference and halve
                // both steps until it is valid, so a near-corner point does
                // not lose the whole standard-error computation.
                let mut value = None;
                if plus[i] && minus[i] && plus[j] && minus[j] {
                    let mut pp = base.to_vec();
                    let mut pm = base.to_vec();
                    let mut mp = base.to_vec();
                    let mut mm = base.to_vec();
                    pp[i] += hi;
                    pp[j] += hj;
                    pm[i] += hi;
                    pm[j] -= hj;
                    mp[i] -= hi;
                    mp[j] += hj;
                    mm[i] -= hi;
                    mm[j] -= hj;
                    if let (Some(a), Some(b), Some(c), Some(d)) =
                        (evaluate(&pp), evaluate(&pm), evaluate(&mp), evaluate(&mm))
                    {
                        value = Some((a - b - c + d) / (4.0 * hi * hj));
                    }
                }
                if value.is_none() {
                    let mut step_i = hi;
                    let mut step_j = hj;
                    for _ in 0..20 {
                        let mut both = base.to_vec();
                        let mut only_i = base.to_vec();
                        let mut only_j = base.to_vec();
                        both[i] += direction[i] * step_i;
                        both[j] += direction[j] * step_j;
                        only_i[i] += direction[i] * step_i;
                        only_j[j] += direction[j] * step_j;
                        if let (Some(both), Some(only_i), Some(only_j)) =
                            (evaluate(&both), evaluate(&only_i), evaluate(&only_j))
                        {
                            value = Some((both - only_i - only_j + at) / (step_i * step_j));
                            break;
                        }
                        step_i *= 0.5;
                        step_j *= 0.5;
                    }
                }
                value?
            };
            if !value.is_finite() {
                return None;
            }
            hessian[(i, j)] = value;
            hessian[(j, i)] = value;
        }
    }
    Some(hessian)
}

/// Observed-information standard errors of the profile likelihood.
///
/// The Hessian uses central differences in the natural coefficients. When a
/// coefficient sits on the stationarity boundary, the central step can leave
/// the valid region, so that coordinate uses a second-order one-sided
/// difference and a mixed one-sided difference for its off-diagonal entries.
fn profile_standard_errors(
    y: &[f64],
    intercept: f64,
    ar: &[f64],
    ma: &[f64],
    sigma2: f64,
) -> Result<Vec<f64>> {
    let p = ar.len();
    let q = ma.len();
    let mut base = Vec::with_capacity(1 + p + q);
    base.push(intercept);
    base.extend_from_slice(ar);
    base.extend_from_slice(ma);
    let k = base.len();
    let evaluate = |theta: &[f64]| -> Option<f64> {
        innovations_loglik(y, theta[0], &theta[1..][..p], &theta[1 + p..])
            .map(|likelihood| -likelihood.loglik)
    };
    let hessian =
        numerical_hessian(&base, &evaluate).ok_or(Error::Convergence { iterations: 0 })?;
    let covariance = hessian
        .try_inverse()
        .ok_or(Error::Convergence { iterations: 0 })?;
    let mut se = Vec::with_capacity(k + 1);
    for i in 0..k {
        let variance = covariance[(i, i)];
        if !variance.is_finite() || variance <= 0.0 {
            return Err(Error::Convergence { iterations: 0 });
        }
        se.push(variance.sqrt());
    }
    se.push(sigma2 * (2.0 / y.len() as f64).sqrt());
    Ok(se)
}

#[cfg(test)]
mod tests {
    use super::{
        Arima, ar_to_pacf, innovations_loglik, pacf_to_ar, profile_standard_errors, state_space,
        stationary_covariance, theta_from_pacf, theta_to_pacf,
    };
    use nalgebra::{DMatrix, DVector};
    use numforge::linalg::Cholesky;
    use proptest::prelude::*;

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
        assert!((model.ar[0] - 0.7).abs() < 0.05, "phi = {}", model.ar[0]);
        let forecast = model.forecast(3).unwrap();
        assert_eq!(forecast.len(), 3);
        assert!(forecast.iter().all(|v| v.is_finite()));
    }

    #[test]
    fn ar1_forecast_matches_the_closed_form() {
        let x = ar1(200, 0.6, 0x0BAD_F00D_DEAD_BEEF);
        let model = Arima::fit(&x, 1, 0, 0).unwrap();
        let last = *model.differenced.last().unwrap();
        let expected = model.intercept + model.ar[0] * (last - model.intercept);
        let forecast = model.forecast(1).unwrap();
        assert!((forecast[0] - expected).abs() < 1e-12 * expected.abs().max(1.0));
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
    fn aic_counts_the_mean_ar_ma_and_sigma2() {
        let x = ar1(300, 0.5, 0x1234_5678_9ABC_DEF1);
        let model = Arima::fit(&x, 1, 0, 0).unwrap();
        let expected = -2.0 * model.loglik + 2.0 * 3.0;
        assert!((model.aic - expected).abs() < 1e-12 * expected.abs().max(1.0));
    }

    #[test]
    fn exact_mle_is_at_least_the_likelihood_at_the_css_estimate() {
        let x = ar1(500, 0.6, 0xDEAD_BEEF_CAFE_1234);
        let model = Arima::fit(&x, 1, 0, 0).unwrap();
        // Conditional sum of squares for an AR(1) is the OLS regression of
        // x_t on x_{t-1} and a constant, conditional on the first point.
        let n = x.len();
        let response = &x[1..];
        let lagged = &x[..n - 1];
        let response_mean = response.iter().sum::<f64>() / (n - 1) as f64;
        let lagged_mean = lagged.iter().sum::<f64>() / (n - 1) as f64;
        let mut sxy = 0.0;
        let mut sxx = 0.0;
        for (y, x) in response.iter().zip(lagged) {
            sxy += (y - response_mean) * (x - lagged_mean);
            sxx += (x - lagged_mean).powi(2);
        }
        let phi = sxy / sxx;
        let constant = response_mean - phi * lagged_mean;
        let mu = constant / (1.0 - phi);
        let css = innovations_loglik(&x, mu, &[phi], &[]).unwrap();
        assert!(
            model.loglik >= css.loglik - 1e-9,
            "exact MLE {} is below the exact likelihood at the CSS estimate {}",
            model.loglik,
            css.loglik
        );
    }

    #[test]
    fn score_is_zero_at_the_ar1_fit() {
        let x = ar1(300, 0.6, 0xDEAD_BEEF_CAFE_1234);
        let model = Arima::fit(&x, 1, 0, 0).unwrap();
        let evaluate = |mu: f64, phi: f64| innovations_loglik(&x, mu, &[phi], &[]).unwrap().loglik;
        let h_mu = 1e-6 * (1.0 + model.intercept.abs());
        let h_phi = 1e-6 * (1.0 + model.ar[0].abs());
        let d_mu = (evaluate(model.intercept + h_mu, model.ar[0])
            - evaluate(model.intercept - h_mu, model.ar[0]))
            / (2.0 * h_mu);
        let d_phi = (evaluate(model.intercept, model.ar[0] + h_phi)
            - evaluate(model.intercept, model.ar[0] - h_phi))
            / (2.0 * h_phi);
        assert!(d_mu.abs() < 1e-4, "d_mu = {d_mu}");
        assert!(d_phi.abs() < 1e-4, "d_phi = {d_phi}");
    }

    #[test]
    fn white_noise_fit_reports_the_sample_mean() {
        let x = noise(300, 0x2545_F491_4F6C_DD1D);
        let mean = x.iter().sum::<f64>() / x.len() as f64;
        let model = Arima::fit(&x, 0, 0, 0).unwrap();
        assert!((model.intercept - mean).abs() < 1e-8, "{}", model.intercept);
        assert_eq!(model.param_names(), vec!["intercept", "sigma2"]);
        assert_eq!(model.se.len(), 2);
        let expected = model.sigma2 * (2.0 / x.len() as f64).sqrt();
        assert!((model.se[1] - expected).abs() < 1e-12);
    }

    #[test]
    fn d2_forecast_integrates_twice() {
        let shocks = noise(80, 0x0BAD_F00D_DEAD_BEEF);
        let x: Vec<f64> = (0..80)
            .map(|i| 5.0 + 0.2 * (i as f64).powi(2) + shocks[i])
            .collect();
        let model = Arima::fit(&x, 0, 2, 0).unwrap();
        let forecast = model.forecast(2).unwrap();
        let expected = model.intercept + 2.0 * x[79] - x[78];
        assert!(
            (forecast[0] - expected).abs() < 1e-10 * expected.abs().max(1.0),
            "{} vs {expected}",
            forecast[0]
        );
        assert!(forecast[1].is_finite());
    }

    #[test]
    fn d2_with_ar_terms_forecasts() {
        let shocks = noise(80, 0x0BAD_F00D_DEAD_BEEF);
        let x: Vec<f64> = (0..80)
            .map(|i| 5.0 + 0.2 * (i as f64).powi(2) + shocks[i])
            .collect();
        let model = Arima::fit(&x, 1, 2, 0).unwrap();
        let forecast = model.forecast(3).unwrap();
        assert!(forecast.iter().all(|v| v.is_finite()));
    }

    #[test]
    fn intercept_is_the_mean_of_the_differences() {
        let x = noise(600, 0x2545_F491_4F6C_DD1D);
        let mean = x.iter().sum::<f64>() / x.len() as f64;
        let model = Arima::fit(&x, 1, 0, 0).unwrap();
        assert!((model.intercept - mean).abs() < 0.2, "{}", model.intercept);
    }

    #[test]
    fn standard_errors_are_positive_and_align_with_names() {
        let x = ar1(300, 0.6, 0x9E37_79B9_7F4A_7C15);
        let model = Arima::fit(&x, 1, 0, 0).unwrap();
        assert_eq!(model.se.len(), 3);
        assert_eq!(model.param_names(), vec!["intercept", "ar.L1", "sigma2"]);
        assert!(model.se.iter().all(|v| v.is_finite() && *v > 0.0));
        let expected = model.sigma2 * (2.0 / model.residuals.len() as f64).sqrt();
        assert!((model.se[2] - expected).abs() < 1e-12 * expected.abs().max(1.0));
    }

    #[test]
    fn near_boundary_standard_errors_use_a_one_sided_step() {
        let x = ar1(200, 0.6, 0x9E37_79B9_7F4A_7C15);
        let se = profile_standard_errors(&x, 0.0, &[0.9999], &[], 1.0).unwrap();
        assert_eq!(se.len(), 3);
        assert!(se.iter().all(|v| v.is_finite() && *v > 0.0));
    }

    #[test]
    fn high_order_covariance_is_positive_definite() {
        let ar = vec![0.05; 10];
        let ma = vec![0.05; 10];
        let space = state_space(&ar, &ma);
        let covariance = stationary_covariance(&space.transition, &space.loading).unwrap();
        assert_eq!(covariance.nrows(), 20);
        assert!(covariance.clone().cholesky().is_some());
    }

    #[test]
    fn param_names_and_se_have_the_same_length() {
        let x = ar1(300, 0.4, 0x0BAD_F00D_DEAD_BEEF);
        let model = Arima::fit(&x, 2, 0, 1).unwrap();
        assert_eq!(model.param_names().len(), model.se.len());
        assert_eq!(model.param_names()[0], "intercept");
        assert_eq!(model.param_names().last().unwrap(), "sigma2");
    }

    #[test]
    fn invalid_orders_are_rejected() {
        let x: Vec<f64> = (0..60).map(f64::from).collect();
        assert!(Arima::fit(&x, 1, 3, 0).is_err());
        assert!(Arima::fit(&x, 11, 0, 10).is_err());
        assert!(Arima::fit(&x, usize::MAX, 0, usize::MAX).is_err());
        let short: Vec<f64> = (0..5).map(f64::from).collect();
        assert!(Arima::fit(&short, 2, 0, 2).is_err());
        let longer = ar1(40, 0.5, 0x2545_F491_4F6C_DD1D);
        assert!(Arima::fit(&longer, 1, 0, 0).unwrap().forecast(0).is_err());
    }

    #[test]
    fn huge_horizon_is_an_error() {
        let model = Arima::fit(&ar1(40, 0.5, 0x2545_F491_4F6C_DD1D), 1, 0, 0).unwrap();
        assert!(model.forecast(usize::MAX).is_err());
        assert!(model.forecast(super::MAX_FORECAST + 1).is_err());
    }

    #[test]
    fn mixed_step_halves_when_the_corner_is_invalid() {
        // A curved boundary: x^2 + y^2 <= 1. The base point is close enough to
        // it that each one-sided step is valid but the combined corner is not,
        // which used to abort the whole Hessian.
        let base = [0.6_f64, 0.799_780_565_5];
        let evaluate = |p: &[f64]| {
            if p[0] * p[0] + p[1] * p[1] <= 1.0 {
                Some(p[0] * p[0] + p[1] * p[1])
            } else {
                None
            }
        };
        let hessian = super::numerical_hessian(&base, &evaluate).expect("halving finds a corner");
        assert!(hessian.iter().all(|v| v.is_finite()));
    }

    #[test]
    fn bad_data_is_rejected_without_panicking() {
        let constant: Vec<f64> = vec![3.0; 40];
        assert!(Arima::fit(&constant, 1, 0, 0).is_err());
        let mut nan = ar1(100, 0.5, 77);
        nan[50] = f64::NAN;
        assert!(Arima::fit(&nan, 1, 0, 0).is_err());
        // A linear trend has constant first differences.
        let trend: Vec<f64> = (0..40).map(|i| 2.0 + 0.5 * f64::from(i)).collect();
        assert!(Arima::fit(&trend, 0, 1, 0).is_err());
    }

    const SHORT: [f64; 12] = [
        0.3, -0.2, 1.1, 0.7, -0.4, 0.9, 0.1, -1.2, 0.5, 0.8, -0.3, 0.2,
    ];

    fn autocovariance(ar: &[f64], ma: &[f64], lag_max: usize) -> Vec<f64> {
        let terms = 2_000;
        let mut psi = vec![0.0; terms];
        psi[0] = 1.0;
        for j in 1..terms {
            let mut value = 0.0;
            for (i, &phi) in ar.iter().enumerate() {
                if j > i {
                    value += phi * psi[j - 1 - i];
                }
            }
            if j <= ma.len() {
                value += ma[j - 1];
            }
            psi[j] = value;
        }
        (0..=lag_max)
            .map(|k| (0..terms - k).map(|j| psi[j] * psi[j + k]).sum())
            .collect()
    }

    fn dense_loglik(y: &[f64], mu: f64, ar: &[f64], ma: &[f64]) -> f64 {
        let n = y.len();
        let gamma = autocovariance(ar, ma, n - 1);
        let covariance = DMatrix::from_fn(n, n, |i, j| gamma[i.abs_diff(j)]);
        let factor = Cholesky::new(&covariance).expect("Toeplitz covariance is positive definite");
        let lower = factor.lower();
        let log_det: f64 = (0..n).map(|i| 2.0 * lower[i * n + i].ln()).sum();
        let centered = DVector::from_fn(n, |i, _| y[i] - mu);
        let solved = factor.solve(&centered).expect("factor holds");
        let sigma2 = centered.dot(&solved) / n as f64;
        -0.5 * (n as f64 * std::f64::consts::TAU.ln() + n as f64 * sigma2.ln() + log_det + n as f64)
    }

    #[test]
    fn ar1_likelihood_matches_the_closed_form() {
        let y = [0.1, 0.8, 0.3, 1.2, 0.9, 0.4, 1.5, 1.1, 0.7, 1.8];
        let (mu, phi) = (0.8, 0.55);
        let n = y.len() as f64;
        let first = y[0] - mu;
        let mut squares = (1.0 - phi * phi) * first * first;
        for t in 1..y.len() {
            let residual = y[t] - mu - phi * (y[t - 1] - mu);
            squares += residual * residual;
        }
        let sigma2 = squares / n;
        let closed = -0.5
            * (n * std::f64::consts::TAU.ln()
                + n * sigma2.ln()
                + (1.0 / (1.0 - phi * phi)).ln()
                + n);
        let got = innovations_loglik(&y, mu, &[phi], &[]).unwrap();
        assert!((got.sigma2 - sigma2).abs() < 1e-12);
        assert!((got.loglik - closed).abs() < 1e-12 * closed.abs().max(1.0));
    }

    #[test]
    fn white_noise_likelihood_matches_the_closed_form() {
        let y: [f64; 6] = [1.0, -0.3, 0.7, 2.1, 0.0, -0.8];
        let mu = 0.4;
        let n = y.len() as f64;
        let sigma2 = y.iter().map(|v| (v - mu).powi(2)).sum::<f64>() / n;
        let closed = -0.5 * n * (std::f64::consts::TAU.ln() + sigma2.ln() + 1.0);
        let got = innovations_loglik(&y, mu, &[], &[]).unwrap();
        assert!((got.sigma2 - sigma2).abs() < 1e-12);
        assert!((got.loglik - closed).abs() < 1e-12 * closed.abs().max(1.0));
    }

    #[test]
    fn stationary_covariance_solves_the_lyapunov_equation() {
        let shapes: [(Vec<f64>, Vec<f64>); 7] = [
            (vec![], vec![]),
            (vec![0.6], vec![]),
            (vec![], vec![0.4]),
            (vec![], vec![0.5, -0.3]),
            (vec![0.6], vec![0.4]),
            (vec![0.5, -0.2], vec![0.3]),
            (vec![0.4, 0.1], vec![0.2, -0.25]),
        ];
        for (ar, ma) in shapes {
            let space = state_space(&ar, &ma);
            let initial = stationary_covariance(&space.transition, &space.loading).unwrap();
            let rebuilt = &space.transition * &initial * space.transition.transpose()
                + &space.loading * space.loading.transpose();
            assert!(
                (rebuilt - &initial).amax() < 1e-10,
                "P0 residual for {ar:?}/{ma:?}"
            );
            assert!((0..initial.nrows()).all(|i| initial[(i, i)] > 0.0));
        }
    }

    #[test]
    fn kalman_likelihood_matches_a_dense_covariance() {
        let y = SHORT;
        let got = innovations_loglik(&y, 0.4, &[0.5, -0.2], &[0.3]).unwrap();
        let dense = dense_loglik(&y, 0.4, &[0.5, -0.2], &[0.3]);
        assert!((got.loglik - dense).abs() < 1e-9 * dense.abs().max(1.0));
    }

    #[test]
    fn fixed_parameter_likelihoods_match_the_independent_oracle() {
        let text = include_str!("../../tests/golden/arima_reference.json");
        let root: serde_json::Value = serde_json::from_str(text).expect("fixture is valid JSON");
        for case in root["fixed_likelihoods"].as_array().expect("array") {
            let y: Vec<f64> = case["y"]
                .as_array()
                .expect("y")
                .iter()
                .map(|v| v.as_f64().expect("number"))
                .collect();
            let mu = case["mu"].as_f64().expect("mu");
            let ar: Vec<f64> = case["ar"]
                .as_array()
                .expect("ar")
                .iter()
                .map(|v| v.as_f64().expect("number"))
                .collect();
            let ma: Vec<f64> = case["ma"]
                .as_array()
                .expect("ma")
                .iter()
                .map(|v| v.as_f64().expect("number"))
                .collect();
            let got = innovations_loglik(&y, mu, &ar, &ma).expect("valid model");
            let expected = case["loglik"].as_f64().expect("loglik");
            assert!(
                (got.loglik - expected).abs() <= 1e-10 * expected.abs().max(1.0),
                "{}: {} vs {expected}",
                case["name"],
                got.loglik
            );
            let expected_sigma2 = case["sigma2"].as_f64().expect("sigma2");
            assert!(
                (got.sigma2 - expected_sigma2).abs() <= 1e-10 * expected_sigma2.abs().max(1.0),
                "{} sigma2: {} vs {expected_sigma2}",
                case["name"],
                got.sigma2
            );
        }
    }

    #[test]
    fn non_stationary_polynomials_are_rejected() {
        assert!(ar_to_pacf(&[1.2]).is_none());
        assert!(ar_to_pacf(&[0.5, 0.6]).is_none());
        assert!(theta_to_pacf(&[1.0]).is_none());
        assert_eq!(theta_from_pacf(&[0.5]), vec![-0.5]);

        let y = ar1(50, 0.3, 0x2545_F491_4F6C_DD1D);
        assert!(innovations_loglik(&y, 0.0, &[1.5, -0.5], &[]).is_none());
        assert!(innovations_loglik(&y, 0.0, &[], &[1.2]).is_none());
    }

    proptest! {
        #[test]
        fn transforms_round_trip(kappa in prop::collection::vec(-0.95f64..0.95, 0..6)) {
            let ar = pacf_to_ar(&kappa);
            let back = ar_to_pacf(&ar).unwrap();
            prop_assert_eq!(back.len(), kappa.len());
            for (a, b) in back.iter().zip(&kappa) {
                prop_assert!((a - b).abs() < 1e-12);
            }
            let theta = theta_from_pacf(&kappa);
            let back = theta_to_pacf(&theta).unwrap();
            for (a, b) in back.iter().zip(&kappa) {
                prop_assert!((a - b).abs() < 1e-12);
            }
        }
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(12))]

        #[test]
        fn ar1_mle_recovers_phi(phi in -0.8f64..0.8) {
            let shocks = noise(400, 0x1234_5678_9ABC_DEF1);
            let mut x = vec![1.0_f64];
            for i in 1..400 {
                x.push(1.0 + phi * (x[i - 1] - 1.0) + 2.0 * shocks[i]);
            }
            let model = Arima::fit(&x, 1, 0, 0).unwrap();
            let error = (model.ar[0] - phi).abs();
            prop_assert!(
                error <= 4.0 * model.se[1],
                "phi = {phi}, estimate = {}, se = {}",
                model.ar[0],
                model.se[1]
            );
        }
    }
}
