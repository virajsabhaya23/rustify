//! Ordinary and weighted least squares with inference.
//!
//! The design matrix is factored once with Householder QR. `R⁻¹` is retained, so
//! the classical covariance, leverage, and every robust covariance variant are
//! all available without re-factorising.

use nalgebra::{DMatrix, DVector};

use crate::data::DataFrame;
use crate::design::DesignSpec;
use crate::error::{Error, Result};
use crate::formula::parse;
use crate::pval::{f_pvalue, t_pvalue};

/// Covariance estimator used by [`Ols::robust_se`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CovKind {
    /// Classical homoskedastic covariance `σ²(X'X)⁻¹`.
    Classical,
    /// Heteroskedasticity-consistent, no small-sample correction.
    Hc0,
    /// HC0 scaled by `n / (n - p)`.
    Hc1,
    /// HC0 with leverage adjustment `e_i² / (1 - h_i)`.
    Hc2,
    /// HC0 with leverage adjustment `e_i² / (1 - h_i)²` (most conservative).
    Hc3,
    /// One-way cluster-robust covariance; one cluster id per observation.
    Cluster(Vec<usize>),
}

/// A fitted linear model, with everything needed for inference.
#[derive(Debug, Clone)]
pub struct Ols {
    /// Estimated coefficients, in design-matrix column order.
    pub params: Vec<f64>,
    /// Coefficient (column) names.
    pub names: Vec<String>,
    /// Classical standard errors.
    pub se: Vec<f64>,
    /// t statistics (coefficient divided by its standard error).
    pub tvalues: Vec<f64>,
    /// Two-sided p-values from Student's t with `df_resid` degrees of freedom.
    pub pvalues: Vec<f64>,
    /// Number of observations.
    pub nobs: usize,
    /// Residual degrees of freedom (`n - p`).
    pub df_resid: usize,
    /// Model degrees of freedom (excluding the intercept).
    pub df_model: usize,
    /// Residual sum of squares.
    pub ssr: f64,
    /// Total sum of squares (centred when the model has an intercept).
    pub sst: f64,
    /// Coefficient of determination.
    pub r2: f64,
    /// Adjusted R².
    pub adj_r2: f64,
    /// Overall F statistic, when the model has at least one predictor.
    pub f: Option<f64>,
    /// p-value of the overall F statistic.
    pub f_pvalue: Option<f64>,
    /// Gaussian log-likelihood at the MLE.
    pub loglik: f64,
    /// Akaike information criterion.
    pub aic: f64,
    /// Bayesian information criterion.
    pub bic: f64,
    /// Unbiased residual variance estimate.
    pub sigma2: f64,
    /// Square root of [`Ols::sigma2`].
    pub sigma: f64,
    /// Name of the response column.
    pub response: String,
    /// Whether the model includes an intercept.
    pub has_intercept: bool,
    /// `"OLS"` or `"WLS"`.
    pub method: &'static str,
    spec: DesignSpec,
    x: DMatrix<f64>,
    fitted: Vec<f64>,
    residuals: Vec<f64>,
    r_inv: DMatrix<f64>,
}

impl Ols {
    /// Fit an OLS model from a formula.
    ///
    /// # Errors
    ///
    /// [`Error::Formula`] when the formula is malformed or has no response,
    /// [`Error::UnknownColumn`] for missing columns, [`Error::NonFinite`] for
    /// non-finite data, [`Error::NotEnoughObservations`] when `n <= p`, and
    /// [`Error::Collinear`] when the design is rank deficient.
    pub fn fit(df: &DataFrame, formula: &str) -> Result<Self> {
        fit_impl(df, formula, None)
    }

    /// Index of a coefficient by name, if present.
    #[must_use]
    pub fn index_of(&self, name: &str) -> Option<usize> {
        self.names.iter().position(|candidate| candidate == name)
    }

    /// Coefficient named `name`, if present.
    #[must_use]
    pub fn coef(&self, name: &str) -> Option<f64> {
        self.index_of(name).map(|index| self.params[index])
    }

    /// Standard error of the coefficient named `name`, if present.
    #[must_use]
    pub fn se_of(&self, name: &str) -> Option<f64> {
        self.index_of(name).map(|index| self.se[index])
    }

    /// Fitted values on the estimation data (weighted for [`wls`]).
    #[must_use]
    pub fn fitted(&self) -> &[f64] {
        &self.fitted
    }

    /// Residuals on the estimation data (weighted for [`wls`]).
    #[must_use]
    pub fn residuals(&self) -> &[f64] {
        &self.residuals
    }

    /// The fitted design specification, reusable for new data.
    #[must_use]
    pub fn design(&self) -> &DesignSpec {
        &self.spec
    }

    /// Design matrix used to fit the model.
    #[must_use]
    pub fn design_matrix(&self) -> &DMatrix<f64> {
        &self.x
    }

    /// Predict the response for new data, reusing the training encoding.
    ///
    /// # Errors
    ///
    /// [`Error::UnknownColumn`], [`Error::NonFinite`], or [`Error::InvalidValue`]
    /// when new data contains an unseen categorical level.
    pub fn predict(&self, df: &DataFrame) -> Result<Vec<f64>> {
        let x = self.spec.apply(df)?;
        Ok((x * DVector::from_column_slice(&self.params))
            .iter()
            .copied()
            .collect())
    }

    /// Leverage (diagonal of the hat matrix) for each observation.
    #[must_use]
    pub fn leverage(&self) -> Vec<f64> {
        let projected = &self.x * &self.r_inv;
        (0..projected.nrows())
            .map(|i| projected.row(i).norm_squared())
            .collect()
    }

    /// Standard errors under the requested covariance estimator.
    ///
    /// # Errors
    ///
    /// [`Error::LengthMismatch`] when a cluster vector does not have one id per
    /// observation, and [`Error::InvalidValue`] for fewer than two clusters.
    /// Heteroskedasticity-robust standard errors.
    ///
    /// `CovKind::Classical` returns the classical `se` unchanged. The HC2/HC3
    /// leverage factor is clamped at `1e-12`: at `h = 1` the leave-one-out
    /// refit is undefined, so statsmodels divides through and can return
    /// arbitrary values; the clamp gives such a point effectively zero weight
    /// and keeps the result finite.
    pub fn robust_se(&self, kind: CovKind) -> Result<Vec<f64>> {
        let n = self.nobs;
        let p = self.params.len();
        let squared_residual = |i: usize| self.residuals[i] * self.residuals[i];
        // Every estimator below is a sandwich with the same bread, so build the
        // meat first (Classical returns before any of it) and the bread once.
        // Only HC2/HC3 need the leverage vector; HC0/HC1 and cluster do not.
        let meat = match kind {
            CovKind::Classical => return Ok(self.se.clone()),
            CovKind::Cluster(ids) => self.cluster_meat(&ids)?,
            CovKind::Hc0 => self.meat(squared_residual),
            CovKind::Hc1 => {
                let mut meat = self.meat(squared_residual);
                meat.scale_mut(n as f64 / (n as f64 - p as f64));
                meat
            }
            CovKind::Hc2 => self.hc2_meat(),
            CovKind::Hc3 => self.hc3_meat(),
        };
        let bread = &self.r_inv * self.r_inv.transpose();
        let cov = &bread * &meat * &bread;
        Ok((0..p).map(|j| cov[(j, j)].max(0.0).sqrt()).collect())
    }

    fn hc2_meat(&self) -> DMatrix<f64> {
        self.hc_leverage_meat(1)
    }

    fn hc3_meat(&self) -> DMatrix<f64> {
        self.hc_leverage_meat(2)
    }

    /// HC2/HC3 meat: `Σ xᵢxᵢ' eᵢ² / (1 - hᵢ)^power`, `power` 1 or 2.
    fn hc_leverage_meat(&self, power: i32) -> DMatrix<f64> {
        let leverage = self.leverage();
        self.meat(|i| {
            // h = 1 makes HC2/HC3 undefined. statsmodels divides through and
            // returns arbitrary values when the fit interpolates a point; the
            // floor gives such a point effectively zero weight instead.
            let denominator = (1.0 - leverage[i]).max(1e-12);
            self.residuals[i] * self.residuals[i] / denominator.powi(power)
        })
    }

    /// Meat matrix `Σ wᵢ xᵢxᵢ'`, with the weight supplied per observation.
    ///
    /// Accumulated rank-one into the lower triangle (`66` multiply-adds per
    /// row at `p = 11`) instead of building a `p × p` matrix per observation:
    /// the dense form allocated twice per row, which dominated the runtime.
    fn meat(&self, weight: impl Fn(usize) -> f64) -> DMatrix<f64> {
        let n = self.nobs;
        let p = self.params.len();
        let mut meat = DMatrix::<f64>::zeros(p, p);
        for i in 0..n {
            let w = weight(i);
            if w == 0.0 {
                continue;
            }
            let row = self.x.row(i);
            for j in 0..p {
                let wj = w * row[j];
                if wj == 0.0 {
                    continue;
                }
                for k in 0..=j {
                    meat[(j, k)] += wj * row[k];
                }
            }
        }
        for j in 0..p {
            for k in 0..j {
                meat[(k, j)] = meat[(j, k)];
            }
        }
        meat
    }

    /// Meat matrix for one-way clustering: `Σ_g s_g s_g'` with `s_g = Σ_{i∈g} xᵢeᵢ`.
    fn cluster_meat(&self, ids: &[usize]) -> Result<DMatrix<f64>> {
        let n = self.nobs;
        let p = self.params.len();
        if ids.len() != n {
            return Err(Error::LengthMismatch {
                expected: n,
                found: ids.len(),
            });
        }
        let mut clusters: Vec<usize> = ids.to_vec();
        clusters.sort_unstable();
        clusters.dedup();
        if clusters.len() < 2 {
            return Err(Error::InvalidValue(
                "cluster-robust covariance needs at least two clusters".into(),
            ));
        }
        let mut scores: std::collections::BTreeMap<usize, DVector<f64>> =
            std::collections::BTreeMap::new();
        for (i, id) in ids.iter().enumerate() {
            let score = self.x.row(i).transpose().into_owned() * self.residuals[i];
            if let Some(acc) = scores.get_mut(id) {
                *acc += &score;
            } else {
                scores.insert(*id, score);
            }
        }
        let mut meat = DMatrix::<f64>::zeros(p, p);
        for score in scores.values() {
            meat += score * score.transpose();
        }
        let g = scores.len() as f64;
        meat.scale_mut((g / (g - 1.0)) * ((n as f64 - 1.0) / (n as f64 - p as f64)));
        Ok(meat)
    }

    /// Residual diagnostics. See [`crate::diagnostics::Diagnostics`].
    #[must_use]
    pub fn diagnostics(&self) -> crate::diagnostics::Diagnostics {
        crate::diagnostics::Diagnostics::compute(self)
    }

    /// A printable coefficient table.
    #[must_use]
    pub fn summary(&self) -> crate::summary::Summary {
        crate::summary::Summary::ols(self)
    }

    /// Covariance matrix of the coefficients (classical).
    #[must_use]
    pub fn cov(&self) -> DMatrix<f64> {
        (&self.r_inv * self.r_inv.transpose()) * self.sigma2
    }
}

/// Fit an OLS model from a formula. See [`Ols::fit`].
///
/// # Errors
///
/// As [`Ols::fit`].
pub fn ols(df: &DataFrame, formula: &str) -> Result<Ols> {
    fit_impl(df, formula, None)
}

/// Fit a weighted least-squares model from a formula.
///
/// Weights must be finite and strictly positive. The returned model reports
/// weighted residuals, weighted SSR and weighted R², matching `statsmodels.WLS`.
///
/// # Errors
///
/// As [`Ols::fit`], plus [`Error::LengthMismatch`] for a weight vector of the
/// wrong length and [`Error::InvalidValue`] for non-positive or non-finite
/// weights.
pub fn wls(df: &DataFrame, formula: &str, weights: &[f64]) -> Result<Ols> {
    if weights.len() != df.nrows() {
        return Err(Error::LengthMismatch {
            expected: df.nrows(),
            found: weights.len(),
        });
    }
    for (row, w) in weights.iter().enumerate() {
        if !w.is_finite() || *w <= 0.0 {
            return Err(Error::InvalidValue(format!(
                "weight at row {row} must be finite and positive, got {w}"
            )));
        }
    }
    fit_impl(df, formula, Some(weights))
}

fn fit_impl(df: &DataFrame, formula: &str, weights: Option<&[f64]>) -> Result<Ols> {
    let parsed = parse(formula)?;
    let response = parsed
        .response
        .clone()
        .ok_or_else(|| Error::Formula("formula needs a response, for example `y ~ x`".into()))?;
    let y_raw = df.numeric(&response)?;
    for (row, value) in y_raw.iter().enumerate() {
        if !value.is_finite() {
            return Err(Error::NonFinite {
                column: response.clone(),
                row,
            });
        }
    }
    let spec = DesignSpec::fit(df, &parsed)?;
    let x_raw = spec.apply(df)?;
    let y = y_raw.to_vec();

    let (x, y) = if let Some(w) = weights {
        let mut xw = x_raw.clone();
        let mut yw = y.clone();
        for i in 0..xw.nrows() {
            let scale = w[i].sqrt();
            for j in 0..xw.ncols() {
                xw[(i, j)] *= scale;
            }
            yw[i] *= scale;
        }
        (xw, yw)
    } else {
        (x_raw, y)
    };

    let (params, r_inv) = solve_qr(&x, &y, &spec.names)?;
    let n = x.nrows();
    let p = x.ncols();
    let df_resid = n - p;

    let fitted: Vec<f64> = (0..n)
        .map(|i| (0..p).map(|j| x[(i, j)] * params[j]).sum())
        .collect();
    let residuals: Vec<f64> = (0..n).map(|i| y[i] - fitted[i]).collect();

    let stats = linear_stats(&y, &params, &residuals, &r_inv, spec.intercept, &response)?;

    Ok(Ols {
        params,
        names: spec.names.clone(),
        se: stats.se,
        tvalues: stats.tvalues,
        pvalues: stats.pvalues,
        nobs: n,
        df_resid,
        df_model: stats.df_model,
        ssr: stats.ssr,
        sst: stats.sst,
        r2: stats.r2,
        adj_r2: stats.adj_r2,
        f: stats.f,
        f_pvalue: stats.f_p,
        loglik: stats.loglik,
        aic: stats.aic,
        bic: stats.bic,
        sigma2: stats.sigma2,
        sigma: stats.sigma,
        response,
        has_intercept: spec.intercept,
        method: if weights.is_some() { "WLS" } else { "OLS" },
        spec,
        x,
        fitted,
        residuals,
        r_inv,
    })
}

/// Inference statistics for a fitted linear model.
struct LinearStats {
    se: Vec<f64>,
    tvalues: Vec<f64>,
    pvalues: Vec<f64>,
    ssr: f64,
    sst: f64,
    r2: f64,
    adj_r2: f64,
    sigma2: f64,
    sigma: f64,
    loglik: f64,
    aic: f64,
    bic: f64,
    df_model: usize,
    f: Option<f64>,
    f_p: Option<f64>,
}

fn linear_stats(
    y: &[f64],
    params: &[f64],
    residuals: &[f64],
    r_inv: &DMatrix<f64>,
    intercept: bool,
    response: &str,
) -> Result<LinearStats> {
    let n = y.len();
    let p = params.len();
    let df_resid = n - p;
    let ssr: f64 = residuals.iter().map(|r| r * r).sum();
    let (sst, df_model) = if intercept {
        let mean = y.iter().sum::<f64>() / n as f64;
        let sst: f64 = y.iter().map(|v| (v - mean) * (v - mean)).sum();
        (sst, p.saturating_sub(1))
    } else {
        (y.iter().map(|v| v * v).sum(), p)
    };
    if sst <= 0.0 {
        return Err(Error::InvalidValue(format!(
            "response `{response}` has zero variance"
        )));
    }
    let r2 = 1.0 - ssr / sst;
    let adj_r2 = if intercept {
        1.0 - (1.0 - r2) * (n as f64 - 1.0) / df_resid as f64
    } else {
        1.0 - (1.0 - r2) * n as f64 / df_resid as f64
    };
    let sigma2 = ssr / df_resid as f64;
    let sigma = sigma2.sqrt();

    let xtx_inv = r_inv * r_inv.transpose();
    let se: Vec<f64> = (0..p)
        .map(|j| (xtx_inv[(j, j)].max(0.0) * sigma2).sqrt())
        .collect();
    let tvalues: Vec<f64> = (0..p).map(|j| params[j] / se[j]).collect();
    let pvalues: Vec<f64> = tvalues
        .iter()
        .map(|t| t_pvalue(t.abs(), df_resid as f64))
        .collect();

    let loglik = if ssr > 0.0 {
        -0.5 * n as f64 * ((2.0 * std::f64::consts::PI).ln() + (ssr / n as f64).ln() + 1.0)
    } else {
        f64::INFINITY
    };
    let aic = -2.0 * loglik + 2.0 * p as f64;
    let bic = -2.0 * loglik + (n as f64).ln() * p as f64;

    let (f, f_p) = if df_model > 0 {
        let explained = (sst - ssr).max(0.0);
        let statistic = (explained / df_model as f64) / sigma2.max(f64::MIN_POSITIVE);
        (
            Some(statistic),
            Some(f_pvalue(statistic, df_model as f64, df_resid as f64)),
        )
    } else {
        (None, None)
    };

    Ok(LinearStats {
        se,
        tvalues,
        pvalues,
        ssr,
        sst,
        r2,
        adj_r2,
        sigma2,
        sigma,
        loglik,
        aic,
        bic,
        df_model,
        f,
        f_p,
    })
}

/// Householder QR solve with explicit rank detection.
///
/// Returns the coefficient vector and `R⁻¹` so callers can form covariance and
/// leverage without factoring twice.
pub(crate) fn solve_qr(
    x: &DMatrix<f64>,
    y: &[f64],
    names: &[String],
) -> Result<(Vec<f64>, DMatrix<f64>)> {
    let n = x.nrows();
    let p = x.ncols();
    if n <= p {
        return Err(Error::NotEnoughObservations { n, p });
    }

    // Householder QR on a row-major copy. This is done by hand rather than with
    // nalgebra's QR because (a) `QR::solve` rejects rectangular systems and
    // (b) forming `Q` explicitly costs O(n²) memory, which is fatal for the
    // 1e5-row benchmarks this crate targets.
    let mut a = vec![0.0_f64; n * p];
    for i in 0..n {
        for j in 0..p {
            a[i * p + j] = x[(i, j)];
        }
    }
    let mut b = y.to_vec();

    for k in 0..p {
        let mut norm = 0.0_f64;
        for i in k..n {
            norm += a[i * p + k] * a[i * p + k];
        }
        norm = norm.sqrt();
        if norm == 0.0 {
            continue;
        }
        let diagonal = a[k * p + k];
        let alpha = if diagonal > 0.0 { -norm } else { norm };
        let mut reflector = vec![0.0_f64; n - k];
        reflector[0] = diagonal - alpha;
        for i in (k + 1)..n {
            reflector[i - k] = a[i * p + k];
        }
        let mut norm_squared = 0.0_f64;
        for value in &reflector {
            norm_squared += value * value;
        }
        if norm_squared <= f64::MIN_POSITIVE {
            a[k * p + k] = alpha;
            continue;
        }
        let scale = 2.0 / norm_squared;
        for j in k..p {
            let mut dot = 0.0_f64;
            for i in k..n {
                dot += reflector[i - k] * a[i * p + j];
            }
            let factor = scale * dot;
            for i in k..n {
                a[i * p + j] -= factor * reflector[i - k];
            }
        }
        let mut dot = 0.0_f64;
        for i in k..n {
            dot += reflector[i - k] * b[i];
        }
        let factor = scale * dot;
        for i in k..n {
            b[i] -= factor * reflector[i - k];
        }
        a[k * p + k] = alpha;
        for i in (k + 1)..n {
            a[i * p + k] = 0.0;
        }
    }

    let mut r = DMatrix::<f64>::zeros(p, p);
    for i in 0..p {
        for j in i..p {
            r[(i, j)] = a[i * p + j];
        }
    }
    let scale = (0..p).map(|i| r[(i, i)].abs()).fold(0.0_f64, f64::max);
    if scale == 0.0 {
        return Err(Error::Collinear {
            column: names.first().cloned().unwrap_or_default(),
        });
    }
    for i in 0..p {
        if r[(i, i)].abs() < 1e-11 * scale {
            return Err(Error::Collinear {
                column: names.get(i).cloned().unwrap_or_default(),
            });
        }
    }

    let mut beta = vec![0.0_f64; p];
    for i in (0..p).rev() {
        let mut sum = b[i];
        for j in (i + 1)..p {
            sum -= r[(i, j)] * beta[j];
        }
        beta[i] = sum / r[(i, i)];
    }

    let r_inv = upper_inverse(&r).ok_or_else(|| Error::Collinear {
        column: names.first().cloned().unwrap_or_default(),
    })?;
    Ok((beta, r_inv))
}

/// Inverse of an upper-triangular matrix by back substitution.
fn upper_inverse(r: &DMatrix<f64>) -> Option<DMatrix<f64>> {
    let p = r.nrows();
    let mut inv = DMatrix::<f64>::zeros(p, p);
    for column in 0..p {
        for i in (0..p).rev() {
            let mut sum = if i == column { 1.0 } else { 0.0 };
            for k in (i + 1)..p {
                sum -= r[(i, k)] * inv[(k, column)];
            }
            let diagonal = r[(i, i)];
            if diagonal.abs() < f64::MIN_POSITIVE {
                return None;
            }
            inv[(i, column)] = sum / diagonal;
        }
    }
    Some(inv)
}

#[cfg(test)]
mod tests {
    use super::{CovKind, ols, wls};
    use crate::data::{Column, DataFrame};

    fn anscombe_like() -> DataFrame {
        DataFrame::from_columns(vec![
            ("y", Column::Numeric(vec![2.0, 4.0, 5.0, 4.0, 5.0])),
            ("x", Column::Numeric(vec![1.0, 2.0, 3.0, 4.0, 5.0])),
        ])
        .unwrap()
    }

    #[test]
    fn closed_form_ols_matches_hand_computation() {
        let df = anscombe_like();
        let m = ols(&df, "y ~ x").unwrap();
        // slope = Sxy/Sxx = 6/10, intercept = 4 - 0.6*3.
        assert!((m.params[0] - 2.2).abs() < 1e-12);
        assert!((m.params[1] - 0.6).abs() < 1e-12);
        assert!((m.ssr - 2.4).abs() < 1e-12);
        assert!((m.sst - 6.0).abs() < 1e-12);
        assert!((m.r2 - 0.6).abs() < 1e-12);
        assert!((m.adj_r2 - 0.466_666_666_666_666_7).abs() < 1e-12);
        // sigma2 = 2.4 / 3, se(slope) = sqrt(sigma2 / Sxx).
        assert!((m.sigma2 - 0.8).abs() < 1e-12);
        assert!((m.se[1] - (0.08_f64).sqrt()).abs() < 1e-12);
        assert!((m.tvalues[1] - 0.6 / 0.08_f64.sqrt()).abs() < 1e-12);
        assert!((m.f.unwrap() - 4.5).abs() < 1e-12);
    }

    #[test]
    fn residuals_are_orthogonal_to_the_design() {
        let df = anscombe_like();
        let m = ols(&df, "y ~ x").unwrap();
        let x = m.design_matrix();
        for j in 0..x.ncols() {
            let dot: f64 = (0..x.nrows()).map(|i| x[(i, j)] * m.residuals()[i]).sum();
            assert!(dot.abs() < 1e-12, "column {j} dot residual = {dot}");
        }
    }

    #[test]
    fn predict_reproduces_fitted_values() {
        let df = anscombe_like();
        let m = ols(&df, "y ~ x").unwrap();
        let predicted = m.predict(&df).unwrap();
        for (a, b) in predicted.iter().zip(m.fitted()) {
            assert!((a - b).abs() < 1e-12);
        }
    }

    #[test]
    fn hc3_is_larger_than_classical_under_heteroskedasticity() {
        // Errors grow with x, so the homoskedastic assumption is violated.
        let x: Vec<f64> = (1..=40).map(f64::from).collect();
        let y: Vec<f64> = x
            .iter()
            .enumerate()
            .map(|(i, v)| 1.0 + 2.0 * v + if i % 2 == 0 { 0.05 * v } else { -0.05 * v })
            .collect();
        let df =
            DataFrame::from_columns(vec![("y", Column::Numeric(y)), ("x", Column::Numeric(x))])
                .unwrap();
        let m = ols(&df, "y ~ x").unwrap();
        let classical = m.se.clone();
        let hc3 = m.robust_se(CovKind::Hc3).unwrap();
        assert!(hc3[1] > classical[1], "hc3={hc3:?} classical={classical:?}");
    }

    #[test]
    fn robust_standard_errors_are_finite_and_positive() {
        let df = anscombe_like();
        let m = ols(&df, "y ~ x").unwrap();
        for kind in [CovKind::Hc0, CovKind::Hc1, CovKind::Hc2, CovKind::Hc3] {
            let se = m.robust_se(kind.clone()).unwrap();
            assert!(se.iter().all(|v| v.is_finite() && *v > 0.0), "{kind:?}");
            assert_eq!(se.len(), m.params.len());
        }
    }

    #[test]
    fn collinearity_and_small_samples_are_errors() {
        let df = DataFrame::from_columns(vec![
            ("y", Column::Numeric(vec![1.0, 2.0, 3.0, 4.0])),
            ("x", Column::Numeric(vec![1.0, 2.0, 3.0, 4.0])),
            ("x2", Column::Numeric(vec![2.0, 4.0, 6.0, 8.0])),
        ])
        .unwrap();
        let err = ols(&df, "y ~ x + x2").unwrap_err();
        assert!(matches!(err, crate::Error::Collinear { .. }), "{err:?}");

        let small = DataFrame::from_columns(vec![
            ("y", Column::Numeric(vec![1.0, 2.0])),
            ("x", Column::Numeric(vec![1.0, 2.0])),
        ])
        .unwrap();
        let err = ols(&small, "y ~ x").unwrap_err();
        assert!(matches!(
            err,
            crate::Error::NotEnoughObservations { n: 2, p: 2 }
        ));
    }

    #[test]
    fn weights_change_the_fit_in_the_expected_direction() {
        let df = DataFrame::from_columns(vec![
            ("y", Column::Numeric(vec![1.0, 2.0, 3.0, 100.0])),
            ("x", Column::Numeric(vec![1.0, 2.0, 3.0, 4.0])),
        ])
        .unwrap();
        let unweighted = ols(&df, "y ~ x").unwrap();
        let weighted = wls(&df, "y ~ x", &[1.0, 1.0, 1.0, 1e-8]).unwrap();
        // Down-weighting the outlier pulls the slope towards 1.
        assert!(weighted.params[1] < unweighted.params[1]);
        assert!(
            (weighted.params[1] - 1.0).abs() < 1e-3,
            "slope = {}",
            weighted.params[1]
        );
        assert!(
            (weighted.params[0]).abs() < 1e-3,
            "intercept = {}",
            weighted.params[0]
        );
    }

    #[test]
    fn cluster_errors_are_validated() {
        let df = anscombe_like();
        let m = ols(&df, "y ~ x").unwrap();
        assert!(m.robust_se(CovKind::Cluster(vec![0, 0, 1, 1])).is_err());
        assert!(m.robust_se(CovKind::Cluster(vec![0, 1, 0, 1, 0])).is_ok());
    }
}
