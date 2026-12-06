//! Generalised linear models fitted by iteratively reweighted least squares.
//!
//! Supported families and links: Gaussian/identity, Binomial/logit,
//! Poisson/log and Gamma/log. Inference is the model-based covariance
//! `(X'WX)⁻¹` with a normal (Wald) approximation, matching `statsmodels.GLM`
//! with its default non-robust covariance.

use std::fmt;

use nalgebra::DMatrix;

use crate::data::DataFrame;
use crate::design::DesignSpec;
use crate::error::{Error, Result};
use crate::formula::parse;
use crate::pval::{ln_gamma, norm_two_sided};

/// Exponential family used by [`glm`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Family {
    /// Gaussian errors with an identity link (equals OLS).
    Gaussian,
    /// Binary response with a logit link.
    Binomial,
    /// Count response with a log link.
    Poisson,
    /// Positive continuous response with a log link.
    Gamma,
}

impl Family {
    /// Family name as used in reports.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Gaussian => "Gaussian",
            Self::Binomial => "Binomial",
            Self::Poisson => "Poisson",
            Self::Gamma => "Gamma",
        }
    }

    /// Canonical link name.
    #[must_use]
    pub fn link(self) -> &'static str {
        match self {
            Self::Gaussian => "identity",
            Self::Binomial => "logit",
            Self::Poisson | Self::Gamma => "log",
        }
    }

    fn variance(self, mu: f64) -> f64 {
        match self {
            Self::Gaussian => 1.0,
            Self::Binomial => mu * (1.0 - mu),
            Self::Poisson => mu,
            Self::Gamma => mu * mu,
        }
    }

    fn inv_link(self, eta: f64) -> f64 {
        match self {
            Self::Gaussian => eta,
            Self::Binomial => 1.0 / (1.0 + (-eta).exp()),
            Self::Poisson | Self::Gamma => eta.exp(),
        }
    }

    fn d_eta_d_mu(self, mu: f64) -> f64 {
        match self {
            Self::Gaussian => 1.0,
            Self::Binomial => 1.0 / (mu * (1.0 - mu)),
            Self::Poisson | Self::Gamma => 1.0 / mu,
        }
    }

    fn clamp_mu(self, mu: f64) -> f64 {
        match self {
            Self::Gaussian => mu,
            Self::Binomial => mu.clamp(1e-12, 1.0 - 1e-12),
            Self::Poisson | Self::Gamma => mu.max(1e-12),
        }
    }
}

impl fmt::Display for Family {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}/{}", self.name(), self.link())
    }
}

/// A fitted generalised linear model.
#[derive(Debug, Clone)]
pub struct Glm {
    /// Estimated coefficients.
    pub params: Vec<f64>,
    /// Coefficient names.
    pub names: Vec<String>,
    /// Model-based standard errors.
    pub se: Vec<f64>,
    /// Wald z statistics.
    pub zvalues: Vec<f64>,
    /// Two-sided p-values from the normal approximation.
    pub pvalues: Vec<f64>,
    /// Number of observations.
    pub nobs: usize,
    /// Residual degrees of freedom.
    pub df_resid: usize,
    /// Model degrees of freedom (excluding the intercept).
    pub df_model: usize,
    /// Residual deviance.
    pub deviance: f64,
    /// Deviance of the intercept-only model.
    pub null_deviance: f64,
    /// `McFadden` pseudo-R².
    pub pseudo_r2: f64,
    /// Akaike information criterion.
    pub aic: f64,
    /// Log-likelihood at the estimate.
    pub loglik: f64,
    /// Whether IRLS converged.
    pub converged: bool,
    /// IRLS iterations performed.
    pub iterations: usize,
    /// The fitted family.
    pub family: Family,
    /// Response column name.
    pub response: String,
    /// Fitted means `μ`.
    pub fitted: Vec<f64>,
    spec: DesignSpec,
}

impl Glm {
    /// Fit a GLM from a formula.
    ///
    /// # Errors
    ///
    /// [`Error::Formula`], [`Error::UnknownColumn`], [`Error::NonFinite`],
    /// [`Error::NotEnoughObservations`], [`Error::Collinear`],
    /// [`Error::InvalidValue`] for responses outside the family's support, and
    /// [`Error::Convergence`] when IRLS does not settle.
    pub fn fit(df: &DataFrame, formula: &str, family: Family) -> Result<Self> {
        let parsed = parse(formula)?;
        let response = parsed.response.clone().ok_or_else(|| {
            Error::Formula("formula needs a response, for example `y ~ x`".into())
        })?;
        let y = df.numeric(&response)?.to_vec();
        validate_response(family, &y, &response)?;

        let spec = DesignSpec::fit(df, &parsed)?;
        let x = spec.apply(df)?;
        let n = x.nrows();
        let p = x.ncols();
        if n <= p {
            return Err(Error::NotEnoughObservations { n, p });
        }

        let mut beta = vec![0.0; p];
        if spec.intercept {
            let mean = y.iter().sum::<f64>() / n as f64;
            beta[0] = match family {
                Family::Gaussian => mean,
                Family::Binomial => {
                    let clamped = mean.clamp(1e-6, 1.0 - 1e-6);
                    (clamped / (1.0 - clamped)).ln()
                }
                Family::Poisson | Family::Gamma => mean.max(1e-6).ln(),
            };
        }

        let (beta, r_inv, iterations) = irls(&x, &y, family, beta, &spec.names)?;
        let converged = true;

        let fitted: Vec<f64> = (0..n)
            .map(|i| {
                let eta: f64 = (0..p).map(|j| x[(i, j)] * beta[j]).sum();
                family.clamp_mu(family.inv_link(eta))
            })
            .collect();

        let deviance_value = deviance(family, &y, &fitted);
        let mean = y.iter().sum::<f64>() / n as f64;
        let null_fitted = vec![family.clamp_mu(mean); n];
        let null_deviance = deviance(family, &y, &null_fitted);
        let pseudo_r2 = if null_deviance > 0.0 {
            1.0 - deviance_value / null_deviance
        } else {
            f64::NAN
        };
        let loglik = log_likelihood(family, &y, &fitted, n, p);
        let aic = -2.0 * loglik + 2.0 * p as f64;

        let covariance = &r_inv * r_inv.transpose();
        let se: Vec<f64> = (0..p).map(|j| covariance[(j, j)].max(0.0).sqrt()).collect();
        let zvalues: Vec<f64> = (0..p).map(|j| beta[j] / se[j]).collect();
        let pvalues: Vec<f64> = zvalues.iter().map(|z| norm_two_sided(z.abs())).collect();

        Ok(Self {
            names: spec.names.clone(),
            params: beta,
            se,
            zvalues,
            pvalues,
            nobs: n,
            df_resid: n - p,
            df_model: if spec.intercept { p - 1 } else { p },
            deviance: deviance_value,
            null_deviance,
            pseudo_r2,
            aic,
            loglik,
            converged,
            iterations,
            family,
            response,
            fitted,
            spec,
        })
    }

    /// Index of a coefficient by name.
    #[must_use]
    pub fn index_of(&self, name: &str) -> Option<usize> {
        self.names.iter().position(|candidate| candidate == name)
    }

    /// Coefficient named `name`, if present.
    #[must_use]
    pub fn coef(&self, name: &str) -> Option<f64> {
        self.index_of(name).map(|index| self.params[index])
    }

    /// Fitted means on the estimation data.
    #[must_use]
    pub fn fitted(&self) -> &[f64] {
        &self.fitted
    }

    /// Predict the conditional mean `μ` for new data.
    ///
    /// # Errors
    ///
    /// [`Error::UnknownColumn`], [`Error::NonFinite`] or [`Error::InvalidValue`]
    /// for unseen categorical levels.
    pub fn predict(&self, df: &DataFrame) -> Result<Vec<f64>> {
        let x = self.spec.apply(df)?;
        Ok((0..x.nrows())
            .map(|i| {
                let eta: f64 = (0..x.ncols()).map(|j| x[(i, j)] * self.params[j]).sum();
                self.family.clamp_mu(self.family.inv_link(eta))
            })
            .collect())
    }

    /// A printable coefficient table.
    #[must_use]
    pub fn summary(&self) -> crate::summary::Summary {
        crate::summary::Summary::glm(self)
    }
}

/// Fit a generalised linear model. See [`Glm::fit`].
///
/// # Errors
///
/// As [`Glm::fit`].
pub fn glm(df: &DataFrame, formula: &str, family: Family) -> Result<Glm> {
    Glm::fit(df, formula, family)
}

/// Check that a response is inside the family's support.
fn validate_response(family: Family, y: &[f64], response: &str) -> Result<()> {
    for (row, value) in y.iter().enumerate() {
        if !value.is_finite() {
            return Err(Error::NonFinite {
                column: response.to_string(),
                row,
            });
        }
        // Binary responses arrive as 0/1; tolerate representation noise from CSV.
        let binary = value.abs() < 1e-12 || (value - 1.0).abs() < 1e-12;
        match family {
            Family::Binomial if !binary => {
                return Err(Error::InvalidValue(format!(
                    "binomial response must be 0 or 1, found {value} at row {row}"
                )));
            }
            Family::Poisson if *value < 0.0 => {
                return Err(Error::InvalidValue(format!(
                    "poisson response must be non-negative, found {value} at row {row}"
                )));
            }
            Family::Gamma if *value <= 0.0 => {
                return Err(Error::InvalidValue(format!(
                    "gamma response must be positive, found {value} at row {row}"
                )));
            }
            _ => {}
        }
    }
    Ok(())
}

/// Iteratively reweighted least squares.
///
/// Returns the coefficients, `R⁻¹` of the final weighted design, and the number
/// of iterations performed.
fn irls(
    x: &DMatrix<f64>,
    y: &[f64],
    family: Family,
    mut beta: Vec<f64>,
    names: &[String],
) -> Result<(Vec<f64>, DMatrix<f64>, usize)> {
    let n = x.nrows();
    let p = x.ncols();
    let mut iterations = 0;
    for iteration in 0..100 {
        iterations = iteration + 1;
        let mut weighted_x = DMatrix::<f64>::zeros(n, p);
        let mut weighted_z = vec![0.0; n];
        for i in 0..n {
            let eta: f64 = (0..p).map(|j| x[(i, j)] * beta[j]).sum();
            let mu = family.clamp_mu(family.inv_link(eta));
            let derivative = family.d_eta_d_mu(mu);
            let variance = family.variance(mu).max(1e-12);
            let weight = 1.0 / (variance * derivative * derivative).max(1e-12);
            let working = eta + (y[i] - mu) * derivative;
            let scale = weight.sqrt();
            for j in 0..p {
                weighted_x[(i, j)] = x[(i, j)] * scale;
            }
            weighted_z[i] = working * scale;
        }
        let (new_beta, r_inv) = crate::ols::solve_qr(&weighted_x, &weighted_z, names)?;
        let mut delta = 0.0_f64;
        for j in 0..p {
            delta = delta.max((new_beta[j] - beta[j]).abs());
        }
        let scale = beta.iter().fold(1.0_f64, |acc, b| acc.max(b.abs()));
        beta = new_beta;
        if delta <= 1e-8 * scale {
            return Ok((beta, r_inv, iterations));
        }
    }
    Err(Error::Convergence { iterations })
}

fn deviance(family: Family, y: &[f64], mu: &[f64]) -> f64 {
    let mut total = 0.0;
    for (observed, fitted) in y.iter().zip(mu) {
        let observed = *observed;
        let fitted = *fitted;
        let term = match family {
            Family::Gaussian => (observed - fitted).powi(2),
            Family::Binomial => {
                let upper = if observed > 0.0 {
                    observed * (observed / fitted).ln()
                } else {
                    0.0
                };
                let lower = if observed < 1.0 {
                    (1.0 - observed) * ((1.0 - observed) / (1.0 - fitted)).ln()
                } else {
                    0.0
                };
                2.0 * (upper + lower)
            }
            Family::Poisson => {
                let log_term = if observed > 0.0 {
                    observed * (observed / fitted).ln()
                } else {
                    0.0
                };
                2.0 * (log_term - (observed - fitted))
            }
            Family::Gamma => 2.0 * (-(observed / fitted).ln() + (observed - fitted) / fitted),
        };
        total += term;
    }
    total.max(0.0)
}

fn log_likelihood(family: Family, y: &[f64], mu: &[f64], n: usize, p: usize) -> f64 {
    match family {
        Family::Gaussian => {
            let sse: f64 = y.iter().zip(mu).map(|(a, b)| (a - b).powi(2)).sum();
            if sse <= 0.0 {
                f64::INFINITY
            } else {
                let sigma2 = sse / n as f64;
                -0.5 * n as f64 * ((2.0 * std::f64::consts::PI * sigma2).ln() + 1.0)
            }
        }
        Family::Binomial => y
            .iter()
            .zip(mu)
            .map(|(observed, fitted)| {
                let mut term = 0.0;
                if *observed > 0.0 {
                    term += observed * fitted.ln();
                }
                if *observed < 1.0 {
                    term += (1.0 - observed) * (1.0 - fitted).ln();
                }
                term
            })
            .sum(),
        Family::Poisson => y
            .iter()
            .zip(mu)
            .map(|(observed, fitted)| observed * fitted.ln() - fitted - ln_gamma(observed + 1.0))
            .sum(),
        Family::Gamma => {
            let pearson: f64 = y
                .iter()
                .zip(mu)
                .map(|(observed, fitted)| ((observed - fitted) / fitted).powi(2))
                .sum();
            let df_resid = (n - p).max(1) as f64;
            let dispersion = (pearson / df_resid).max(1e-12);
            let nu = 1.0 / dispersion;
            y.iter()
                .zip(mu)
                .map(|(observed, fitted)| {
                    nu * (nu * observed / fitted).ln()
                        - nu * observed / fitted
                        - observed.ln()
                        - ln_gamma(nu)
                })
                .sum()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Family, glm};
    use crate::data::{Column, DataFrame};

    fn frame() -> DataFrame {
        DataFrame::from_columns(vec![
            ("y", Column::Numeric(vec![2.0, 4.0, 5.0, 4.0, 5.0])),
            ("x", Column::Numeric(vec![1.0, 2.0, 3.0, 4.0, 5.0])),
        ])
        .unwrap()
    }

    #[test]
    fn gaussian_identity_reproduces_ols_coefficients() {
        let df = frame();
        let ols = crate::ols::ols(&df, "y ~ x").unwrap();
        let g = glm(&df, "y ~ x", Family::Gaussian).unwrap();
        for (a, b) in ols.params.iter().zip(&g.params) {
            assert!((a - b).abs() < 1e-9, "{a} != {b}");
        }
        assert!((g.deviance - ols.ssr).abs() < 1e-9);
    }

    #[test]
    fn intercept_only_poisson_recovers_log_mean() {
        let y = vec![1.0, 2.0, 3.0, 4.0, 10.0];
        let mean = y.iter().sum::<f64>() / y.len() as f64;
        let df = DataFrame::from_columns(vec![
            ("y", Column::Numeric(y)),
            ("x", Column::Numeric(vec![1.0, 2.0, 3.0, 4.0, 5.0])),
        ])
        .unwrap();
        let g = glm(&df, "y ~ 1", Family::Poisson).unwrap();
        assert!((g.params[0] - mean.ln()).abs() < 1e-8, "{}", g.params[0]);
        assert!((g.fitted[0] - mean).abs() < 1e-6);
        assert!((g.null_deviance - g.deviance).abs() < 1e-8);
    }

    #[test]
    fn logit_recovers_a_positive_slope_on_overlapping_data() {
        // Non-separable on purpose: perfectly separated data has no finite MLE
        // and correctly surfaces as `Error::Convergence`.
        let x: Vec<f64> = (1..=20).map(f64::from).collect();
        let y = vec![
            0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 1.0, 0.0, 1.0, 1.0, 0.0, 1.0, 1.0, 1.0, 1.0, 1.0,
            0.0, 1.0, 1.0,
        ];
        let df =
            DataFrame::from_columns(vec![("y", Column::Numeric(y)), ("x", Column::Numeric(x))])
                .unwrap();
        let g = glm(&df, "y ~ x", Family::Binomial).unwrap();
        assert!(g.params[1] > 0.1, "slope = {}", g.params[1]);
        assert!(g.fitted.iter().all(|mu| *mu > 0.0 && *mu < 1.0));
        assert!(g.pseudo_r2 > 0.0);
        assert!(g.converged);
    }

    #[test]
    fn separable_logit_reports_non_convergence() {
        let x: Vec<f64> = (0..20).map(f64::from).collect();
        let y: Vec<f64> = x.iter().map(|v| f64::from(u8::from(*v > 9.0))).collect();
        let df =
            DataFrame::from_columns(vec![("y", Column::Numeric(y)), ("x", Column::Numeric(x))])
                .unwrap();
        let err = glm(&df, "y ~ x", Family::Binomial).unwrap_err();
        assert!(matches!(err, crate::Error::Convergence { .. }), "{err:?}");
    }

    #[test]
    fn binomial_response_must_be_binary() {
        let df = DataFrame::from_columns(vec![
            ("y", Column::Numeric(vec![0.0, 0.5, 1.0, 0.0, 1.0])),
            ("x", Column::Numeric(vec![1.0, 2.0, 3.0, 4.0, 5.0])),
        ])
        .unwrap();
        let err = glm(&df, "y ~ x", Family::Binomial).unwrap_err();
        assert!(err.to_string().contains("0 or 1"));
    }

    #[test]
    fn gamma_requires_positive_response() {
        let df = DataFrame::from_columns(vec![
            ("y", Column::Numeric(vec![1.0, 0.0, 3.0, 4.0, 5.0])),
            ("x", Column::Numeric(vec![1.0, 2.0, 3.0, 4.0, 5.0])),
        ])
        .unwrap();
        let err = glm(&df, "y ~ x", Family::Gamma).unwrap_err();
        assert!(err.to_string().contains("positive"));
    }

    #[test]
    fn predict_matches_fitted() {
        let df = frame();
        let g = glm(&df, "y ~ x", Family::Gaussian).unwrap();
        let predicted = g.predict(&df).unwrap();
        for (a, b) in predicted.iter().zip(g.fitted()) {
            assert!((a - b).abs() < 1e-8);
        }
    }
}
