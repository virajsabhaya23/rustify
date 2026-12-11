//! Generalised linear models fitted by iteratively reweighted least squares.
//!
//! Supported families and links: Gaussian/identity, Binomial/logit,
//! Poisson/log and Gamma/log. Inference is the model-based covariance
//! `(X'WX)⁻¹` with a normal (Wald) approximation, matching `statsmodels.GLM`
//! with its default non-robust covariance. The covariance carries the estimated
//! dispersion: Pearson's χ² over the residual degrees of freedom for Gaussian
//! and Gamma, fixed at 1 for binomial and Poisson. [`Glm::scale`] exposes that
//! factor.

use std::fmt;

use numforge::linalg::{Cholesky, DMatrix, DVector};
use numforge::special::ln_gamma;

use crate::data::DataFrame;
use crate::design::DesignSpec;
use crate::error::{Error, Result};
use crate::formula::parse;
use crate::pval::norm_two_sided;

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

    fn inv_link(self, eta: f64) -> f64 {
        match self {
            Self::Gaussian => eta,
            Self::Binomial => 1.0 / (1.0 + (-eta).exp()),
            Self::Poisson | Self::Gamma => eta.exp(),
        }
    }

    fn clamp_mu(self, mu: f64) -> f64 {
        match self {
            Self::Gaussian => mu,
            Self::Binomial => mu.clamp(1e-12, 1.0 - 1e-12),
            Self::Poisson | Self::Gamma => mu.max(1e-12),
        }
    }

    /// IRLS weight and working response for one observation at `eta`.
    ///
    /// The weight is `1 / (V(μ) (dη/dμ)²)`, which collapses for the canonical
    /// links: `μ(1 - μ)` for the logit, `μ` for the log link of a Poisson mean
    /// and `1` for the log link of a Gamma mean or the identity link. Folding
    /// the canonical links by hand keeps one division per observation instead
    /// of a variance and a derivative, and it restores the exact weight for a
    /// point the model already fits: at `μ` near the clamp the generic form
    /// floored `V(μ)(dη/dμ)²` and handed that point a weight of `1e12` instead
    /// of the `μ(1 - μ)` it deserves.
    #[inline]
    fn weights_and_working(self, observed: f64, eta: f64) -> (f64, f64) {
        let mu = self.clamp_mu(self.inv_link(eta));
        match self {
            Self::Binomial => {
                let variance = mu * (1.0 - mu);
                (variance, eta + (observed - mu) / variance)
            }
            Self::Poisson => (mu, eta + (observed - mu) / mu),
            // `V(μ) = μ²` and `dη/dμ = 1/μ`, so the Gamma weight is exactly 1.
            Self::Gamma => (1.0, eta + (observed - mu) / mu),
            Self::Gaussian => (1.0, observed),
        }
    }

    /// Whether every observation carries weight exactly 1, which makes `X'WX`
    /// the same at every iterate.
    ///
    /// The identity link of a Gaussian mean and the log link of a Gamma mean
    /// both give `1 / (V(μ)(dη/dμ)²) = 1`. IRLS can then skip refactoring at the
    /// answer: the factorisation it already has belongs to every `β`.
    fn weights_are_constant(self) -> bool {
        matches!(self, Self::Gaussian | Self::Gamma)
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
    /// Estimated dispersion: Pearson's χ² over the residual degrees of freedom
    /// for Gaussian and Gamma, fixed at 1 for binomial and Poisson.
    ///
    /// [`Glm::se`] is the scale-free standard error times the square root of
    /// this value, giving the covariance `scale · (X'WX)⁻¹`; this matches
    /// `statsmodels.GLM`'s default covariance.
    pub scale: f64,
    /// Deviance of the intercept-only model.
    pub null_deviance: f64,
    /// `McFadden` pseudo-R².
    pub pseudo_r2: f64,
    /// Akaike information criterion.
    pub aic: f64,
    /// Log-likelihood at the estimate.
    pub loglik: f64,
    /// Always `true`: a fit that does not converge returns
    /// [`Error::Convergence`] instead, so this field mirrors the other
    /// solvers' result structs rather than reporting anything.
    pub converged: bool,
    /// IRLS steps taken. The extra design pass that puts the covariance at the
    /// answer is not a step and is not counted.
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

        let eta = x * DVector::from_column_slice(&beta);
        let fitted: Vec<f64> = eta
            .iter()
            .map(|value| family.clamp_mu(family.inv_link(*value)))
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
        let scale = scale_of(family, &y, &fitted, n - p);
        let loglik = log_likelihood(family, &y, &fitted, n, scale);
        let aic = -2.0 * loglik + 2.0 * p as f64;

        let covariance = &r_inv * r_inv.transpose();
        let se: Vec<f64> = (0..p)
            .map(|j| (scale * covariance[(j, j)]).max(0.0).sqrt())
            .collect();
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
            scale,
            null_deviance,
            pseudo_r2,
            aic,
            loglik,
            converged: true,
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
        Ok((x * DVector::from_column_slice(&self.params))
            .iter()
            .map(|eta| self.family.clamp_mu(self.family.inv_link(*eta)))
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
///
/// The fast path solves the weighted normal equations `X'WX β = X'Wz` by
/// Cholesky. `X'WX` is only `p × p`, so one sequential pass over a row-major
/// copy of the design assembles the whole system: 66 multiply-adds per row at
/// `p = 11` and one read of the design, against `2p²` multiply-adds and `p`
/// passes for a fresh Householder QR. Normal equations square the condition
/// number, so the path is guarded twice: the columns are equilibrated before
/// the factorisation, and the finished fit is checked by evaluating the score
/// from the data. If the cross-product is not positive definite or the score
/// does not vanish to working precision, the fit is redone with [`irls_qr`].
/// Both guards cost one extra sweep over the data each — the score check once,
/// and the covariance refactor at the end once, for the families whose weights
/// vary with `β` — on top of the iterations.
fn irls(
    x: &DMatrix<f64>,
    y: &[f64],
    family: Family,
    beta: Vec<f64>,
    names: &[String],
) -> Result<(Vec<f64>, DMatrix<f64>, usize)> {
    let n = x.nrows();
    let p = x.ncols();
    // IRLS reads one observation at a time while the design is column-major, so
    // a row-major copy turns every iteration into a sequential sweep. It costs
    // one `n × p` copy for the whole fit.
    let mut rows = vec![0.0_f64; n * p];
    for j in 0..p {
        for (i, value) in x.column(j).iter().enumerate() {
            rows[i * p + j] = *value;
        }
    }
    if let Some((new_beta, r_inv, iterations)) = irls_normal(&rows, y, family, &beta, p) {
        if score_is_small(&rows, y, family, &new_beta, n, p) {
            return Ok((new_beta, r_inv, iterations));
        }
    }
    irls_qr(x, y, family, beta, names, TOLERANCE)
}

/// IRLS on the equilibrated normal equations.
///
/// Returns the coefficients, `R⁻¹` of the weighted cross-product at those
/// coefficients and the iteration count. `None` when the cross-product is not
/// positive definite to working precision, or when the step size does not
/// settle within 100 iterations; both send the caller to the QR path.
///
/// Every buffer is allocated once for the whole fit: the packed cross-product,
/// the right-hand side, the equilibration scales, the step and a
/// [`Cholesky`] factor from `numforge::linalg`. `Cholesky::refactor` overwrites
/// its factor buffer, and `Cholesky::solve_into` writes both triangular passes
/// into the step vector, so an iteration allocates nothing.
fn irls_normal(
    rows: &[f64],
    y: &[f64],
    family: Family,
    start: &[f64],
    p: usize,
) -> Option<(Vec<f64>, DMatrix<f64>, usize)> {
    let mut beta = start.to_vec();
    let mut cross = vec![0.0_f64; p * p];
    let mut rhs = vec![0.0_f64; p];
    let mut scale = vec![0.0_f64; p];
    let mut step = vec![0.0_f64; p];
    let mut new_beta = vec![0.0_f64; p];
    let mut factor = Cholesky::workspace(p).ok()?;
    for iteration in 0..100 {
        weighted_cross_into(&mut cross, &mut rhs, rows, y, family, &beta, p);
        equilibrate_into(&mut cross, &mut rhs, &mut scale, p)?;
        factor.refactor(&cross, p).ok()?;
        factor.solve_into(&rhs, &mut step).ok()?;
        for ((value, s), target) in step.iter().zip(&scale).zip(new_beta.iter_mut()) {
            *target = value * s;
        }
        let finished = settled(&new_beta, &beta, TOLERANCE);
        std::mem::swap(&mut beta, &mut new_beta);
        if finished {
            // The covariance must belong to the coefficients we return, not to
            // the iterate this step started from: refactoring at the answer
            // removes a staleness that would otherwise be bounded only by the
            // convergence tolerance. It costs one pass, except for the families
            // whose weight is identically 1 — there the cross-product is the
            // same at every iterate and the factor in hand already is the
            // answer's.
            if !family.weights_are_constant() {
                weighted_cross_into(&mut cross, &mut rhs, rows, y, family, &beta, p);
                scale_columns_into(&mut cross, &mut scale, p)?;
                factor.refactor(&cross, p).ok()?;
            }
            let inverse = factor.inverse_lower().ok()?;
            return Some((beta, cross_inverse(&inverse, &scale, p), iteration + 1));
        }
    }
    None
}

/// Fill `cross` with `X'WX` (lower triangle) and `rhs` with `X'Wz` at `beta`,
/// in one pass over the design. Both buffers are cleared first; the caller owns
/// them, so an iteration allocates nothing.
fn weighted_cross_into(
    cross: &mut [f64],
    rhs: &mut [f64],
    rows: &[f64],
    y: &[f64],
    family: Family,
    beta: &[f64],
    p: usize,
) {
    cross.fill(0.0);
    rhs.fill(0.0);
    let n = y.len();
    for i in 0..n {
        let row = &rows[i * p..(i + 1) * p];
        let eta: f64 = row.iter().zip(beta).map(|(xj, b)| xj * b).sum();
        let (weight, working) = family.weights_and_working(y[i], eta);
        let scaled = weight * working;
        for (accumulator, xj) in rhs.iter_mut().zip(row) {
            *accumulator += scaled * xj;
        }
        // Lower triangle only: `p(p + 1) / 2` multiply-adds for the row.
        for (j, xj) in row.iter().enumerate() {
            let wxj = weight * xj;
            let column = &mut cross[j * p..=j * p + j];
            for (accumulator, xk) in column.iter_mut().zip(row) {
                *accumulator += wxj * xk;
            }
        }
    }
}

/// Scale the columns of `cross` to a unit diagonal and map `rhs` the same way.
///
/// The factorisation then sees a correlation-sized matrix instead of one scaled
/// by `x'x`, and `scale` maps the scaled solution back.
fn equilibrate_into(cross: &mut [f64], rhs: &mut [f64], scale: &mut [f64], p: usize) -> Option<()> {
    scale_columns_into(cross, scale, p)?;
    for (value, s) in rhs.iter_mut().zip(scale.iter()) {
        *value *= *s;
    }
    Some(())
}

/// The column equilibration alone: `D X'WX D` written into `cross` and `D`'s
/// diagonal into `scale`.
fn scale_columns_into(cross: &mut [f64], scale: &mut [f64], p: usize) -> Option<()> {
    for (j, s) in scale.iter_mut().enumerate() {
        let diagonal = cross[j * p + j];
        if !diagonal.is_finite() || diagonal <= 0.0 {
            return None;
        }
        *s = 1.0 / diagonal.sqrt();
    }
    for (j, sj) in scale.iter().enumerate() {
        for (k, sk) in scale.iter().enumerate().take(j + 1) {
            cross[j * p + k] *= sj * sk;
        }
    }
    Some(())
}

/// `R⁻¹` with `R⁻ᵀR⁻¹ = X'WX`, from the inverse of an equilibrated lower
/// Cholesky factor.
fn cross_inverse(inverse: &DMatrix<f64>, scale: &[f64], p: usize) -> DMatrix<f64> {
    let mut r_inv = DMatrix::<f64>::zeros(p, p);
    for (i, si) in scale.iter().enumerate() {
        for j in i..p {
            r_inv[(i, j)] = si * inverse[(j, i)];
        }
    }
    r_inv
}

/// Convergence tolerance on the coefficient step, relative to the size of the
/// coefficients.
const TOLERANCE: f64 = 1e-8;

/// True when the step `new - old` is at most `tolerance` relative to the size of
/// the coefficients.
fn settled(new: &[f64], old: &[f64], tolerance: f64) -> bool {
    let mut delta = 0.0_f64;
    for (a, b) in new.iter().zip(old) {
        delta = delta.max((a - b).abs());
    }
    let magnitude = old.iter().fold(1.0_f64, |acc, b| acc.max(b.abs()));
    delta <= tolerance * magnitude
}

/// IRLS with a Householder QR solve per iteration.
///
/// This is the fallback for a cross-product that loses too much accuracy to the
/// normal equations. It never squares a condition number, and it costs `p`
/// passes over the weighted design per iteration.
fn irls_qr(
    x: &DMatrix<f64>,
    y: &[f64],
    family: Family,
    mut beta: Vec<f64>,
    names: &[String],
    tolerance: f64,
) -> Result<(Vec<f64>, DMatrix<f64>, usize)> {
    for iteration in 0..100 {
        let iterations = iteration + 1;
        let (weighted_x, weighted_z) = weighted_design(x, y, family, &beta);
        let (new_beta, _) = crate::ols::solve_qr(&weighted_x, &weighted_z, names)?;
        let finished = settled(&new_beta, &beta, tolerance);
        beta = new_beta;
        if finished {
            // Factor once at the answer and keep that factorisation, discarding
            // the step it produces: the covariance and the returned coefficients
            // must come from the same weighted design, and at a fixed point the
            // step is below the convergence tolerance anyway.
            let (weighted_x, weighted_z) = weighted_design(x, y, family, &beta);
            let (_, r_inv) = crate::ols::solve_qr(&weighted_x, &weighted_z, names)?;
            return Ok((beta, r_inv, iterations));
        }
    }
    Err(Error::Convergence { iterations: 100 })
}

/// The weighted design `(√w X, √w z)` at `beta`.
///
/// The design is column-major, so each weighted column is written sequentially
/// instead of striding over one row at a time.
fn weighted_design(
    x: &DMatrix<f64>,
    y: &[f64],
    family: Family,
    beta: &[f64],
) -> (DMatrix<f64>, Vec<f64>) {
    let n = x.nrows();
    let p = x.ncols();
    let eta = x * DVector::from_column_slice(beta);
    let mut scales = vec![0.0_f64; n];
    let mut weighted_z = vec![0.0_f64; n];
    for i in 0..n {
        let (weight, working) = family.weights_and_working(y[i], eta[i]);
        scales[i] = weight.sqrt();
        weighted_z[i] = working * scales[i];
    }
    let mut weighted_x = DMatrix::<f64>::zeros(n, p);
    for j in 0..p {
        let source = x.column(j);
        let mut target = weighted_x.column_mut(j);
        for i in 0..n {
            target[i] = source[i] * scales[i];
        }
    }
    (weighted_x, weighted_z)
}

/// True when the fitted score `Σ wᵢ xᵢ (zᵢ - xᵢ'β)` vanishes to working
/// precision, relative to the size of the terms being summed.
///
/// This is what makes the normal-equations path safe. The score is evaluated in
/// a fresh pass from the data, not from the cross-product that produced `beta`,
/// so a loss of accuracy from squaring the condition number cannot pass
/// silently. Rounding in a sum of `n` terms is at most `n ε` of the sum of
/// magnitudes, so a `1e-9` relative bound leaves two orders of magnitude of
/// headroom while still catching real cancellation.
fn score_is_small(
    rows: &[f64],
    y: &[f64],
    family: Family,
    beta: &[f64],
    n: usize,
    p: usize,
) -> bool {
    let mut score = vec![0.0_f64; p];
    let mut magnitude = vec![0.0_f64; p];
    for i in 0..n {
        let row = &rows[i * p..(i + 1) * p];
        let eta: f64 = row.iter().zip(beta).map(|(xj, b)| xj * b).sum();
        let (weight, working) = family.weights_and_working(y[i], eta);
        let residual = weight * (working - eta);
        let size = residual.abs();
        for ((sum, scale), xj) in score.iter_mut().zip(magnitude.iter_mut()).zip(row) {
            *sum += residual * xj;
            *scale += size * xj.abs();
        }
    }
    score
        .iter()
        .zip(&magnitude)
        .all(|(sum, scale)| sum.abs() <= 1e-9 * scale.max(f64::MIN_POSITIVE))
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

/// Dispersion used by the covariance and by the Gamma likelihood.
///
/// Gaussian and Gamma estimate it as Pearson's χ² over the residual degrees of
/// freedom, matching `statsmodels.GLM`; binomial and Poisson fix it at 1. The
/// variance function is 1 for a Gaussian mean and `μ²` for a Gamma mean. The
/// floor keeps a perfectly fitted Gamma finite, because `ν = 1 / scale` cannot
/// be infinite.
fn scale_of(family: Family, y: &[f64], mu: &[f64], df_resid: usize) -> f64 {
    let residual = df_resid.max(1) as f64;
    match family {
        Family::Gaussian => {
            let ssr: f64 = y
                .iter()
                .zip(mu)
                .map(|(observed, fitted)| (observed - fitted).powi(2))
                .sum();
            (ssr / residual).max(1e-12)
        }
        Family::Gamma => {
            let pearson: f64 = y
                .iter()
                .zip(mu)
                .map(|(observed, fitted)| ((observed - fitted) / fitted).powi(2))
                .sum();
            (pearson / residual).max(1e-12)
        }
        Family::Binomial | Family::Poisson => 1.0,
    }
}

/// Log-likelihood at the fitted means.
///
/// `scale` is read by the Gamma branch, where the shape is `1 / scale`. The
/// Gaussian branch uses the maximum-likelihood variance `SSE / n` instead, and
/// binomial and Poisson have no free scale.
fn log_likelihood(family: Family, y: &[f64], mu: &[f64], n: usize, scale: f64) -> f64 {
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
            .map(|(observed, fitted)| {
                observed * fitted.ln() - fitted - ln_gamma(observed + 1.0).unwrap_or(f64::NAN)
            })
            .sum(),
        Family::Gamma => {
            // `scale` is the Pearson estimate over the residual degrees of
            // freedom, computed once in `scale_of` and shared with the
            // covariance.
            let nu = 1.0 / scale;
            y.iter()
                .zip(mu)
                .map(|(observed, fitted)| {
                    nu * (nu * observed / fitted).ln()
                        - nu * observed / fitted
                        - observed.ln()
                        - ln_gamma(nu).unwrap_or(f64::NAN)
                })
                .sum()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Family, glm};
    use crate::data::{Column, DataFrame};
    use numforge::linalg::{Cholesky, DMatrix};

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
    fn scale_uses_each_family_variance_function() {
        let y = [2.0, 4.0, 5.0];
        let mu = [2.5, 3.5, 5.5];
        // SSR 0.75 over three residual degrees of freedom.
        assert!((super::scale_of(Family::Gaussian, &y, &mu, 3) - 0.25).abs() < 1e-12);
        let pearson = 0.04 + (0.5_f64 / 3.5).powi(2) + (0.5_f64 / 5.5).powi(2);
        assert!((super::scale_of(Family::Gamma, &y, &mu, 3) - pearson / 3.0).abs() < 1e-12);
        assert_eq!(super::scale_of(Family::Binomial, &y, &mu, 3), 1.0);
        assert_eq!(super::scale_of(Family::Poisson, &y, &mu, 3), 1.0);
    }

    #[test]
    fn gamma_scale_is_pearson_over_the_residual_df() {
        let df = frame();
        let g = glm(&df, "y ~ x", Family::Gamma).unwrap();
        let y = df.numeric("y").unwrap();
        let pearson: f64 = y
            .iter()
            .zip(&g.fitted)
            .map(|(observed, fitted)| ((observed - fitted) / fitted).powi(2))
            .sum();
        let expected = pearson / g.df_resid as f64;
        assert!(
            (g.scale - expected).abs() < 1e-12,
            "{} vs {expected}",
            g.scale
        );
        assert!(g.se.iter().all(|se| se.is_finite() && *se > 0.0));
        assert!(g.summary().to_string().contains("Scale:"));
    }

    #[test]
    fn fixed_scale_families_report_unit_scale() {
        let poisson = DataFrame::from_columns(vec![
            ("y", Column::Numeric(vec![1.0, 2.0, 3.0, 4.0, 10.0])),
            ("x", Column::Numeric(vec![1.0, 2.0, 3.0, 4.0, 5.0])),
        ])
        .unwrap();
        assert_eq!(glm(&poisson, "y ~ 1", Family::Poisson).unwrap().scale, 1.0);
        let binomial = DataFrame::from_columns(vec![
            ("y", Column::Numeric(vec![0.0, 0.0, 1.0, 0.0, 1.0])),
            ("x", Column::Numeric(vec![1.0, 2.0, 3.0, 4.0, 5.0])),
        ])
        .unwrap();
        assert_eq!(
            glm(&binomial, "y ~ x", Family::Binomial).unwrap().scale,
            1.0
        );
    }

    #[test]
    fn gaussian_glm_reproduces_ols_standard_errors() {
        let df = frame();
        let linear = crate::ols::ols(&df, "y ~ x").unwrap();
        let g = glm(&df, "y ~ x", Family::Gaussian).unwrap();
        assert!(
            (g.scale - linear.sigma2).abs() < 1e-12,
            "{} vs {}",
            g.scale,
            linear.sigma2
        );
        for j in 0..2 {
            assert!(
                (g.se[j] - linear.se[j]).abs() < 1e-10,
                "se({j}) {} vs {}",
                g.se[j],
                linear.se[j]
            );
        }
        assert!((g.loglik - linear.loglik).abs() < 1e-9);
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

    /// A logistic fixture with real signal: the response flips against a
    /// threshold on the probability, so the fit needs several iterations instead
    /// of landing on the answer at the first step.
    fn logistic_frame() -> DataFrame {
        let mut x = Vec::with_capacity(60);
        let mut y = Vec::with_capacity(60);
        for i in 0..60_i32 {
            let value = f64::from(i) * 0.1 - 3.0;
            let probability = 1.0 / (1.0 + (-(0.8 * value - 0.3)).exp());
            let draw = f64::from((i * 37 + 11) % 100) / 100.0;
            x.push(value);
            y.push(f64::from(u8::from(draw < probability)));
        }
        DataFrame::from_columns(vec![("y", Column::Numeric(y)), ("x", Column::Numeric(x))]).unwrap()
    }

    /// Inverse of a 2×2 matrix by the adjugate.
    fn inverse2(m: [[f64; 2]; 2]) -> [[f64; 2]; 2] {
        let determinant = m[0][0] * m[1][1] - m[0][1] * m[1][0];
        [
            [m[1][1] / determinant, -m[0][1] / determinant],
            [-m[1][0] / determinant, m[0][0] / determinant],
        ]
    }

    /// `inv(X'WX)` of a two-column logistic design at `beta`, by hand.
    fn binomial_covariance(design: &DMatrix<f64>, response: &[f64], beta: &[f64]) -> [[f64; 2]; 2] {
        let mut cross = [[0.0_f64; 2]; 2];
        for (i, observed) in response.iter().enumerate() {
            let eta = design[(i, 0)] * beta[0] + design[(i, 1)] * beta[1];
            let weight = Family::Binomial.weights_and_working(*observed, eta).0;
            let row = [design[(i, 0)], design[(i, 1)]];
            for (j, xj) in row.iter().enumerate() {
                for (k, xk) in row.iter().enumerate() {
                    cross[j][k] += weight * xj * xk;
                }
            }
        }
        inverse2(cross)
    }

    /// Require `covariance` to equal `want` at the same coefficients.
    fn assert_covariance(covariance: &DMatrix<f64>, want: [[f64; 2]; 2], label: &str) {
        for (j, row) in want.iter().enumerate() {
            for (k, expected) in row.iter().enumerate() {
                let got = covariance[(j, k)];
                assert!(
                    (got - expected).abs() < 1e-11 * expected.abs().max(1.0),
                    "{label} ({j}, {k}): {got} vs {expected}"
                );
            }
        }
    }

    /// The Cholesky factor, triangular solve and triangular inverse that this
    /// module used before the 0.2 move to `numforge::linalg`, frozen as a
    /// witness. Do not tidy these loops: the assertion below is bit equality
    /// with the deleted implementation, not closeness.
    fn legacy_cholesky(cross: &[f64], p: usize) -> Vec<f64> {
        let mut lower = vec![0.0_f64; p * p];
        for j in 0..p {
            let mut pivot = cross[j * p + j];
            for k in 0..j {
                pivot -= lower[j * p + k] * lower[j * p + k];
            }
            assert!(pivot.is_finite() && pivot > 1e-14, "legacy pivot {pivot}");
            let diagonal = pivot.sqrt();
            lower[j * p + j] = diagonal;
            for i in (j + 1)..p {
                let mut value = cross[i * p + j];
                for k in 0..j {
                    value -= lower[i * p + k] * lower[j * p + k];
                }
                lower[i * p + j] = value / diagonal;
            }
        }
        lower
    }

    fn legacy_cholesky_solve(lower: &[f64], rhs: &[f64], p: usize) -> Vec<f64> {
        let mut forward = vec![0.0_f64; p];
        for i in 0..p {
            let mut value = rhs[i];
            for k in 0..i {
                value -= lower[i * p + k] * forward[k];
            }
            forward[i] = value / lower[i * p + i];
        }
        let mut solution = vec![0.0_f64; p];
        for i in (0..p).rev() {
            let mut value = forward[i];
            for k in (i + 1)..p {
                value -= lower[k * p + i] * solution[k];
            }
            solution[i] = value / lower[i * p + i];
        }
        solution
    }

    fn legacy_lower_inverse(lower: &[f64], p: usize) -> Vec<f64> {
        let mut inverse = vec![0.0_f64; p * p];
        for column in 0..p {
            inverse[column * p + column] = 1.0 / lower[column * p + column];
            for i in (column + 1)..p {
                let mut value = 0.0;
                for k in column..i {
                    value += lower[i * p + k] * inverse[k * p + column];
                }
                inverse[i * p + column] = -value / lower[i * p + i];
            }
        }
        inverse
    }

    fn bits(values: &[f64]) -> Vec<u64> {
        values.iter().map(|value| value.to_bits()).collect()
    }

    #[test]
    fn the_factor_matches_the_deleted_kernels_bit_for_bit() {
        // A three-column logit design at a fixed non-answer iterate, so every
        // weight is non-trivial and the cross-product is not near-diagonal.
        let mut df = logistic_frame();
        let x = df.numeric("x").unwrap().to_vec();
        df.push_column(
            "x2",
            Column::Numeric(x.iter().map(|value| value * value).collect()),
        )
        .unwrap();
        let parsed = crate::formula::parse("y ~ x + x2").unwrap();
        let spec = crate::design::DesignSpec::fit(&df, &parsed).unwrap();
        let design = spec.apply(&df).unwrap();
        let response = df.numeric("y").unwrap().to_vec();
        let (n, p) = (design.nrows(), design.ncols());
        let mut rows = vec![0.0_f64; n * p];
        for j in 0..p {
            for (i, value) in design.column(j).iter().enumerate() {
                rows[i * p + j] = *value;
            }
        }
        let beta = vec![0.3, -0.2, 0.1];
        let mut cross = vec![0.0_f64; p * p];
        let mut rhs = vec![0.0_f64; p];
        let mut scale = vec![0.0_f64; p];
        super::weighted_cross_into(
            &mut cross,
            &mut rhs,
            &rows,
            &response,
            Family::Binomial,
            &beta,
            p,
        );
        super::equilibrate_into(&mut cross, &mut rhs, &mut scale, p).unwrap();

        let mut factor = Cholesky::workspace(p).unwrap();
        factor.refactor(&cross, p).unwrap();
        let mut step = vec![0.0_f64; p];
        factor.solve_into(&rhs, &mut step).unwrap();
        let inverse = factor.inverse_lower().unwrap();

        let legacy_lower = legacy_cholesky(&cross, p);
        assert_eq!(bits(factor.lower()), bits(&legacy_lower), "factor bits");
        assert_eq!(
            bits(&step),
            bits(&legacy_cholesky_solve(&legacy_lower, &rhs, p)),
            "step bits"
        );
        let legacy_inverse = legacy_lower_inverse(&legacy_lower, p);
        for i in 0..p {
            for j in 0..p {
                assert_eq!(
                    inverse[(i, j)].to_bits(),
                    legacy_inverse[i * p + j].to_bits(),
                    "inverse ({i}, {j})"
                );
            }
        }
    }

    #[test]
    fn the_qr_fallback_covariance_belongs_to_its_coefficients() {
        // Two things at once. The normal-equations path is guarded and falls
        // back to `irls_qr`, so the solvers must land on the same fit; and the
        // fallback must factor `X'WX` at the coefficients it returns, not at the
        // iterate its last step started from. The fixture needs several
        // iterations so those two points are far enough apart to tell apart.
        let df = logistic_frame();
        let parsed = crate::formula::parse("y ~ x").unwrap();
        let spec = crate::design::DesignSpec::fit(&df, &parsed).unwrap();
        let design = spec.apply(&df).unwrap();
        let response = df.numeric("y").unwrap().to_vec();
        let start = vec![0.0, 0.0];
        let (fast, fast_cov, fast_iterations) = super::irls(
            &design,
            &response,
            Family::Binomial,
            start.clone(),
            &spec.names,
        )
        .unwrap();
        assert!(
            fast_iterations >= 3,
            "the fixture must need several steps, took {fast_iterations}"
        );
        // `irls` takes the normal-equations path only when the cross-product is
        // positive definite and the score check passes. Assert both, so this
        // compares the two solvers rather than running QR twice.
        let (n, p) = (design.nrows(), design.ncols());
        let mut rows = vec![0.0_f64; n * p];
        for j in 0..p {
            for (i, value) in design.column(j).iter().enumerate() {
                rows[i * p + j] = *value;
            }
        }
        assert!(
            super::irls_normal(&rows, &response, Family::Binomial, &start, p).is_some(),
            "the fixture must be solvable on the normal equations"
        );
        assert!(
            super::score_is_small(&rows, &response, Family::Binomial, &fast, n, p),
            "the fixture must pass the score guard, so `irls` uses the fast path"
        );
        let (slow, slow_cov, slow_iterations) = super::irls_qr(
            &design,
            &response,
            Family::Binomial,
            start.clone(),
            &spec.names,
            super::TOLERANCE,
        )
        .unwrap();
        assert!(slow_iterations >= 3);
        for (a, b) in fast.iter().zip(&slow) {
            assert!((a - b).abs() < 1e-10, "coefficients {a} vs {b}");
        }
        // `r_inv` is only defined up to a sign pattern (Householder QR may give
        // `R` a negative diagonal), so compare the covariance it produces.
        let direct = binomial_covariance(&design, &response, &slow);
        assert_covariance(&(&slow_cov * slow_cov.transpose()), direct, "fallback");
        assert_covariance(
            &(&fast_cov * fast_cov.transpose()),
            direct,
            "normal equations",
        );

        // The regression guard for the final pass: stop the fallback while the
        // step it is about to take is still large, and require its covariance to
        // belong to the coefficients it returns. A fit that pairs the factor of
        // the step's starting point with the step's result fails here by ~1e-2;
        // at the converged tolerance the same defect is invisible, because
        // quadratic convergence puts the accepted step at roundoff.
        let (early, early_cov, early_iterations) = super::irls_qr(
            &design,
            &response,
            Family::Binomial,
            start,
            &spec.names,
            0.5,
        )
        .unwrap();
        assert!(early_iterations >= 1);
        let early_direct = binomial_covariance(&design, &response, &early);
        assert_covariance(
            &(&early_cov * early_cov.transpose()),
            early_direct,
            "fallback at a loose tolerance",
        );
    }
}
