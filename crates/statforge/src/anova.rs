//! Sequential (type I) analysis of variance between nested models.

use crate::error::{Error, Result};
use crate::ols::Ols;
use crate::pval::f_pvalue;

/// One row of an ANOVA table.
#[derive(Debug, Clone, PartialEq)]
pub struct AnovaRow {
    /// Index of the model in the input slice.
    pub model: usize,
    /// Residual degrees of freedom of this model.
    pub df_resid: usize,
    /// Residual sum of squares of this model.
    pub ssr: f64,
    /// Degrees of freedom gained over the previous model (`0` for the first).
    pub df_diff: usize,
    /// Reduction in residual sum of squares (`0` for the first).
    pub ssr_diff: f64,
    /// F statistic for the added terms (`NaN` for the first model).
    pub f: f64,
    /// p-value of that F statistic (`NaN` for the first model).
    pub p: f64,
}

/// Compare nested models with sequential F tests.
///
/// Models must be ordered from smallest to largest, share the same observations,
/// and their residual sums of squares must not increase.
///
/// # Errors
///
/// [`Error::ModelComparison`] when fewer than two models are given, the sample
/// sizes differ, the degrees of freedom do not decrease, or the SSR increases
/// (which means the models are not nested as claimed).
pub fn anova(models: &[&Ols]) -> Result<Vec<AnovaRow>> {
    if models.len() < 2 {
        return Err(Error::ModelComparison(
            "at least two nested models are required".into(),
        ));
    }
    let nobs = models[0].nobs;
    for model in models {
        if model.nobs != nobs {
            return Err(Error::ModelComparison(format!(
                "models use different sample sizes ({} and {nobs})",
                model.nobs
            )));
        }
    }

    let mut rows = Vec::with_capacity(models.len());
    rows.push(AnovaRow {
        model: 0,
        df_resid: models[0].df_resid,
        ssr: models[0].ssr,
        df_diff: 0,
        ssr_diff: 0.0,
        f: f64::NAN,
        p: f64::NAN,
    });

    for (index, pair) in models.windows(2).enumerate() {
        let reduced = pair[0];
        let full = pair[1];
        if full.df_resid >= reduced.df_resid {
            return Err(Error::ModelComparison(format!(
                "model {index} is not smaller than model {} (df_resid {} vs {})",
                index + 1,
                reduced.df_resid,
                full.df_resid
            )));
        }
        let tolerance = 1e-9 * reduced.ssr.abs().max(1.0);
        if full.ssr > reduced.ssr + tolerance {
            return Err(Error::ModelComparison(format!(
                "model {} has a larger residual sum of squares than model {index}; \
                 the models are not nested",
                index + 1
            )));
        }
        let df_diff = reduced.df_resid - full.df_resid;
        let ssr_diff = (reduced.ssr - full.ssr).max(0.0);
        let sigma2 = full.ssr / full.df_resid as f64;
        let f = if sigma2 > 0.0 {
            (ssr_diff / df_diff as f64) / sigma2
        } else {
            f64::INFINITY
        };
        let p = f_pvalue(f, df_diff as f64, full.df_resid as f64);
        rows.push(AnovaRow {
            model: index + 1,
            df_resid: full.df_resid,
            ssr: full.ssr,
            df_diff,
            ssr_diff,
            f,
            p,
        });
    }
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::anova;
    use crate::data::{Column, DataFrame};
    use crate::ols::ols;

    fn frame() -> DataFrame {
        let x1: Vec<f64> = (1..=20).map(f64::from).collect();
        let x2: Vec<f64> = x1.iter().map(|v| (v * 0.7).sin()).collect();
        let y: Vec<f64> = x1
            .iter()
            .zip(&x2)
            .map(|(a, b)| 1.0 + 2.0 * a + 3.0 * b)
            .collect();
        DataFrame::from_columns(vec![
            ("y", Column::Numeric(y)),
            ("x1", Column::Numeric(x1)),
            ("x2", Column::Numeric(x2)),
        ])
        .unwrap()
    }

    #[test]
    fn nested_models_report_an_f_test() {
        let df = frame();
        let reduced = ols(&df, "y ~ x1").unwrap();
        let full = ols(&df, "y ~ x1 + x2").unwrap();
        let rows = anova(&[&reduced, &full]).unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].df_diff, 0);
        assert_eq!(rows[1].df_diff, 1);
        assert!(rows[1].ssr_diff > 0.0);
        assert!(rows[1].f > 0.0);
        assert!((0.0..=1.0).contains(&rows[1].p));
        assert!((rows[1].ssr - full.ssr).abs() < 1e-12);
    }

    #[test]
    fn non_nested_models_are_rejected() {
        let df = frame();
        let a = ols(&df, "y ~ x1").unwrap();
        let b = ols(&df, "y ~ x2").unwrap();
        // x2 alone can fit worse than x1 alone; the guard must catch the
        // non-monotone SSR or the equal df_resid.
        let result = anova(&[&a, &b]);
        assert!(result.is_err());
    }

    #[test]
    fn single_model_is_rejected() {
        let df = frame();
        let a = ols(&df, "y ~ x1").unwrap();
        assert!(anova(&[&a]).is_err());
    }
}
