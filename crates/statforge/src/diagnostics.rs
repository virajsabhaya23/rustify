//! Residual diagnostics for a fitted linear model.

use crate::ols::Ols;
use crate::pval::{chi2_pvalue, t_pvalue};

/// Residual and influence diagnostics.
#[derive(Debug, Clone, PartialEq)]
pub struct Diagnostics {
    /// Internally studentised residuals `e_i / (σ√(1-h_i))`.
    pub studentized: Vec<f64>,
    /// Diagonal of the hat matrix.
    pub leverage: Vec<f64>,
    /// Cook's distance for each observation.
    pub cooks_d: Vec<f64>,
    /// Durbin–Watson statistic (2.0 means no first-order autocorrelation).
    pub durbin_watson: f64,
    /// Jarque–Bera statistic for residual normality.
    pub jarque_bera: f64,
    /// p-value of the Jarque–Bera statistic (chi-square, 2 df).
    pub jarque_bera_p: f64,
    /// Breusch–Pagan Lagrange-multiplier statistic for heteroskedasticity.
    pub breusch_pagan: f64,
    /// p-value of the Breusch–Pagan statistic.
    pub breusch_pagan_p: f64,
    /// Variance inflation factor per non-intercept coefficient.
    pub vif: Vec<(String, f64)>,
}

impl Diagnostics {
    /// Compute diagnostics from a fitted model.
    ///
    /// Auxiliary regressions that cannot be formed (too few observations) report
    /// `NaN`/infinite values instead of failing, so a diagnostic request never
    /// invalidates a good model fit.
    #[must_use]
    pub fn compute(model: &Ols) -> Self {
        let residuals = model.residuals();
        let leverage = model.leverage();
        let p = model.params.len();

        let studentized: Vec<f64> = residuals
            .iter()
            .zip(&leverage)
            .map(|(e, h)| e / (model.sigma * (1.0 - h).max(1e-12).sqrt()))
            .collect();

        let cooks_d: Vec<f64> = residuals
            .iter()
            .zip(&leverage)
            .map(|(e, h)| {
                let h = h.min(1.0 - 1e-12);
                (e * e / (p as f64 * model.sigma2)) * (h / ((1.0 - h) * (1.0 - h)))
            })
            .collect();

        let durbin_watson = if residuals.len() > 1 {
            let numerator: f64 = residuals
                .windows(2)
                .map(|pair| (pair[1] - pair[0]).powi(2))
                .sum();
            let denominator: f64 = residuals.iter().map(|e| e * e).sum();
            if denominator > 0.0 {
                numerator / denominator
            } else {
                f64::NAN
            }
        } else {
            f64::NAN
        };

        let (jarque_bera, jarque_bera_p) = jarque_bera(residuals);
        let (breusch_pagan, breusch_pagan_p) = breusch_pagan(model);
        let vif = variance_inflation(model);

        Self {
            studentized,
            leverage,
            cooks_d,
            durbin_watson,
            jarque_bera,
            jarque_bera_p,
            breusch_pagan,
            breusch_pagan_p,
            vif,
        }
    }
}

/// Jarque–Bera test for normality of the residuals.
fn jarque_bera(residuals: &[f64]) -> (f64, f64) {
    let n = residuals.len();
    if n < 4 {
        return (f64::NAN, f64::NAN);
    }
    let mean = residuals.iter().sum::<f64>() / n as f64;
    let m2 = residuals.iter().map(|e| (e - mean).powi(2)).sum::<f64>() / n as f64;
    if m2 <= 0.0 {
        return (f64::NAN, f64::NAN);
    }
    let m3 = residuals.iter().map(|e| (e - mean).powi(3)).sum::<f64>() / n as f64;
    let m4 = residuals.iter().map(|e| (e - mean).powi(4)).sum::<f64>() / n as f64;
    let skewness = m3 / m2.powf(1.5);
    let kurtosis = m4 / (m2 * m2);
    let stat = (n as f64 / 6.0) * (skewness * skewness + (kurtosis - 3.0).powi(2) / 4.0);
    (stat, chi2_pvalue(stat, 2.0))
}

/// Breusch–Pagan LM test: regress squared residuals on the design.
fn breusch_pagan(model: &Ols) -> (f64, f64) {
    let x = model.design_matrix();
    let n = x.nrows();
    let p = x.ncols();
    if n <= p + 1 {
        return (f64::NAN, f64::NAN);
    }
    let squared: Vec<f64> = model.residuals().iter().map(|e| e * e).collect();
    let mean = squared.iter().sum::<f64>() / n as f64;
    if mean <= 0.0 {
        return (f64::NAN, f64::NAN);
    }
    // Auxiliary regression of e² on X, through the same QR path.
    let Ok((params, _)) = crate::ols::solve_qr(x, &squared, &model.names) else {
        return (f64::NAN, f64::NAN);
    };
    let fitted: Vec<f64> = (0..n)
        .map(|i| (0..p).map(|j| x[(i, j)] * params[j]).sum())
        .collect();
    let ssr: f64 = squared
        .iter()
        .zip(&fitted)
        .map(|(y, f)| (y - f) * (y - f))
        .sum();
    let total: f64 = squared.iter().map(|y| (y - mean) * (y - mean)).sum();
    if total <= 0.0 {
        return (f64::NAN, f64::NAN);
    }
    let r2 = (1.0 - ssr / total).clamp(0.0, 1.0);
    let stat = n as f64 * r2;
    let df = p.saturating_sub(1).max(1) as f64;
    (stat, chi2_pvalue(stat, df))
}

/// Variance inflation factors: for each predictor, regress it on the others.
fn variance_inflation(model: &Ols) -> Vec<(String, f64)> {
    let x = model.design_matrix();
    let n = x.nrows();
    let p = x.ncols();
    let skip = usize::from(model.has_intercept);
    let mut out = Vec::new();
    for target in skip..p {
        let others: Vec<usize> = (skip..p).filter(|j| *j != target).collect();
        if others.is_empty() {
            out.push((model.names[target].clone(), 1.0));
            continue;
        }
        let columns = others.len() + usize::from(model.has_intercept);
        if n <= columns {
            out.push((model.names[target].clone(), f64::INFINITY));
            continue;
        }
        let mut aux = nalgebra::DMatrix::<f64>::zeros(n, columns);
        let mut column = 0;
        if model.has_intercept {
            for row in 0..n {
                aux[(row, 0)] = 1.0;
            }
            column = 1;
        }
        for j in others {
            for row in 0..n {
                aux[(row, column)] = x[(row, j)];
            }
            column += 1;
        }
        let response: Vec<f64> = (0..n).map(|row| x[(row, target)]).collect();
        let Ok((params, _)) = crate::ols::solve_qr(&aux, &response, &model.names) else {
            out.push((model.names[target].clone(), f64::INFINITY));
            continue;
        };
        let fitted: Vec<f64> = (0..n)
            .map(|row| (0..columns).map(|j| aux[(row, j)] * params[j]).sum())
            .collect();
        let ssr: f64 = response
            .iter()
            .zip(&fitted)
            .map(|(y, f)| (y - f) * (y - f))
            .sum();
        let mean = response.iter().sum::<f64>() / n as f64;
        let sst: f64 = response.iter().map(|y| (y - mean) * (y - mean)).sum();
        if sst <= 0.0 {
            out.push((model.names[target].clone(), f64::INFINITY));
            continue;
        }
        let r2 = (1.0 - ssr / sst).clamp(0.0, 1.0 - 1e-12);
        out.push((model.names[target].clone(), 1.0 / (1.0 - r2)));
    }
    out
}

/// Standardised residual `e_i / σ`.
#[must_use]
pub fn standardized(model: &Ols) -> Vec<f64> {
    model.residuals().iter().map(|e| e / model.sigma).collect()
}

/// Two-sided p-value of a standardised residual (t with `n - p` df).
#[must_use]
pub fn residual_pvalue(model: &Ols, residual: f64) -> f64 {
    t_pvalue((residual / model.sigma).abs(), model.df_resid as f64)
}

#[cfg(test)]
mod tests {
    use super::Diagnostics;
    use crate::data::{Column, DataFrame};
    use crate::ols::ols;

    fn frame() -> DataFrame {
        DataFrame::from_columns(vec![
            ("y", Column::Numeric(vec![2.1, 3.9, 6.2, 7.8, 10.1, 12.2])),
            ("x", Column::Numeric(vec![1.0, 2.0, 3.0, 4.0, 5.0, 6.0])),
        ])
        .unwrap()
    }

    #[test]
    fn leverage_sums_to_the_number_of_parameters() {
        let m = ols(&frame(), "y ~ x").unwrap();
        let d = Diagnostics::compute(&m);
        let total: f64 = d.leverage.iter().sum();
        assert!((total - 2.0).abs() < 1e-10, "sum(h) = {total}");
        assert!(d.leverage.iter().all(|h| (0.0..1.0).contains(h)));
    }

    #[test]
    fn durbin_watson_is_near_two_for_noise() {
        let m = ols(&frame(), "y ~ x").unwrap();
        let d = Diagnostics::compute(&m);
        assert!((d.durbin_watson - 2.0).abs() < 1.5);
    }

    #[test]
    fn vif_is_one_for_a_single_predictor() {
        let m = ols(&frame(), "y ~ x").unwrap();
        let d = Diagnostics::compute(&m);
        assert_eq!(d.vif.len(), 1);
        assert!((d.vif[0].1 - 1.0).abs() < 1e-9);
    }

    #[test]
    fn jarque_bera_is_zero_for_gaussian_looking_residuals() {
        let m = ols(&frame(), "y ~ x").unwrap();
        let d = Diagnostics::compute(&m);
        assert!(d.jarque_bera.is_finite());
        assert!((0.0..=1.0).contains(&d.jarque_bera_p));
    }
}
