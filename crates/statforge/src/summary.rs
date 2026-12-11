//! Printable model summaries and machine-readable coefficient tables.

use std::fmt::{self, Write as _};

use crate::glm::Glm;
use crate::ols::Ols;
use crate::pval::t_crit_975;

/// A formatted model summary.
///
/// `Display` produces a statsmodels-style plain-text report; [`Summary::to_rows`]
/// returns the coefficient table as strings for plotting or CSV export.
#[derive(Debug, Clone, PartialEq)]
pub struct Summary {
    /// Report title, for example `"OLS Regression Results"`.
    pub title: String,
    /// Label/value pairs shown under the title.
    pub info: Vec<(String, String)>,
    /// Coefficient-table header.
    pub header: Vec<String>,
    /// Coefficient-table rows.
    pub rows: Vec<Vec<String>>,
    /// Footnotes.
    pub notes: Vec<String>,
}

impl Summary {
    /// Build the summary of a linear model.
    #[must_use]
    pub fn ols(model: &Ols) -> Self {
        let crit = t_crit_975(model.df_resid as f64);
        let coefficients: Vec<CoefficientRow<'_>> = model
            .names
            .iter()
            .enumerate()
            .map(|(j, name)| CoefficientRow {
                name,
                coef: model.params[j],
                se: model.se[j],
                statistic: model.tvalues[j],
                p: model.pvalues[j],
            })
            .collect();
        let (header, rows) = coefficient_table(&coefficients, "t", "P>|t|", crit);
        let info = vec![
            ("Dep. Variable:".to_string(), model.response.clone()),
            ("Model:".to_string(), model.method.to_string()),
            ("No. Observations:".to_string(), model.nobs.to_string()),
            ("Df Residuals:".to_string(), model.df_resid.to_string()),
            ("Df Model:".to_string(), model.df_model.to_string()),
            ("R-squared:".to_string(), num(model.r2)),
            ("Adj. R-squared:".to_string(), num(model.adj_r2)),
            (
                "F-statistic:".to_string(),
                model.f.map_or_else(|| "n/a".to_string(), num),
            ),
            (
                "Prob (F-statistic):".to_string(),
                model.f_pvalue.map_or_else(|| "n/a".to_string(), num),
            ),
            ("Log-Likelihood:".to_string(), num(model.loglik)),
            ("AIC:".to_string(), num(model.aic)),
            ("BIC:".to_string(), num(model.bic)),
        ];
        Self {
            title: "OLS Regression Results".to_string(),
            info,
            header,
            rows,
            notes: vec![
                "Standard errors assume a homoskedastic covariance.".to_string(),
                "Use `robust_se` for HC0–HC3 or cluster-robust inference.".to_string(),
            ],
        }
    }

    /// Build the summary of a generalised linear model.
    #[must_use]
    pub fn glm(model: &Glm) -> Self {
        let coefficients: Vec<CoefficientRow<'_>> = model
            .names
            .iter()
            .enumerate()
            .map(|(j, name)| CoefficientRow {
                name,
                coef: model.params[j],
                se: model.se[j],
                statistic: model.zvalues[j],
                p: model.pvalues[j],
            })
            .collect();
        let (header, rows) = coefficient_table(&coefficients, "z", "P>|z|", 1.959_963_984_540_054);
        let info = vec![
            ("Dep. Variable:".to_string(), model.response.clone()),
            ("Model:".to_string(), format!("GLM ({})", model.family)),
            ("No. Observations:".to_string(), model.nobs.to_string()),
            ("Df Residuals:".to_string(), model.df_resid.to_string()),
            ("Df Model:".to_string(), model.df_model.to_string()),
            ("Pseudo R-squ.:".to_string(), num(model.pseudo_r2)),
            ("Log-Likelihood:".to_string(), num(model.loglik)),
            ("Deviance:".to_string(), num(model.deviance)),
            ("Scale:".to_string(), num(model.scale)),
            ("AIC:".to_string(), num(model.aic)),
            ("Iterations:".to_string(), model.iterations.to_string()),
        ];
        Self {
            title: "Generalized Linear Model Results".to_string(),
            info,
            header,
            rows,
            notes: vec![
                "Inference uses the normal approximation (Wald z).".to_string(),
                "Dispersion is Pearson's chi-square over the residual degrees of freedom \
                 for Gaussian and Gamma, and 1 for binomial and Poisson."
                    .to_string(),
                "Quasi-families are not implemented.".to_string(),
            ],
        }
    }

    /// Coefficient table as rows of strings, header first.
    ///
    /// The first row is the header (`""`, `coef`, `std err`, statistic, p-value
    /// and the two confidence bounds) so the output can be written straight to
    /// CSV or fed to a plotting layer.
    #[must_use]
    pub fn to_rows(&self) -> Vec<Vec<String>> {
        let mut out = Vec::with_capacity(self.rows.len() + 1);
        out.push(self.header.clone());
        out.extend(self.rows.iter().cloned());
        out
    }

    fn column_widths(&self) -> Vec<usize> {
        let mut widths: Vec<usize> = self.header.iter().map(|h| h.chars().count()).collect();
        for row in &self.rows {
            for (j, cell) in row.iter().enumerate() {
                if j < widths.len() {
                    widths[j] = widths[j].max(cell.chars().count());
                }
            }
        }
        widths
    }
}

impl fmt::Display for Summary {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        const WIDTH: usize = 78;
        writeln!(f, "{:^WIDTH$}", self.title)?;
        writeln!(f, "{}", "=".repeat(WIDTH))?;
        for pair in self.info.chunks(2) {
            let mut line = String::new();
            for (i, (label, value)) in pair.iter().enumerate() {
                if i > 0 {
                    line.push_str("   ");
                }
                let _ = write!(line, "{label:<22}{value:>12}");
            }
            writeln!(f, "{line}")?;
        }
        writeln!(f, "{}", "=".repeat(WIDTH))?;

        let widths = self.column_widths();
        let header = format_row(&self.header, &widths);
        writeln!(f, "{header}")?;
        writeln!(f, "{}", "-".repeat(header.chars().count()))?;
        for row in &self.rows {
            writeln!(f, "{}", format_row(row, &widths))?;
        }
        writeln!(f, "{}", "=".repeat(header.chars().count()))?;
        for note in &self.notes {
            writeln!(f, "{note}")?;
        }
        Ok(())
    }
}

fn format_row(row: &[String], widths: &[usize]) -> String {
    let mut out = String::new();
    for (j, cell) in row.iter().enumerate() {
        let width = widths.get(j).copied().unwrap_or(0);
        if j == 0 {
            let _ = write!(out, "{cell:<width$}  ");
        } else if j + 1 == row.len() {
            let _ = write!(out, "{cell:>width$}");
        } else {
            let _ = write!(out, "{cell:>width$}  ");
        }
    }
    out
}

/// One coefficient-table row, borrowed from a fitted model.
struct CoefficientRow<'a> {
    name: &'a str,
    coef: f64,
    se: f64,
    statistic: f64,
    p: f64,
}

fn coefficient_table(
    coefficients: &[CoefficientRow<'_>],
    stat_label: &str,
    p_label: &str,
    crit: f64,
) -> (Vec<String>, Vec<Vec<String>>) {
    let header = vec![
        String::new(),
        "coef".to_string(),
        "std err".to_string(),
        stat_label.to_string(),
        p_label.to_string(),
        "[0.025".to_string(),
        "0.975]".to_string(),
    ];
    let rows = coefficients
        .iter()
        .map(|row| {
            vec![
                row.name.to_string(),
                num(row.coef),
                num(row.se),
                num(row.statistic),
                num(row.p),
                num(row.coef - crit * row.se),
                num(row.coef + crit * row.se),
            ]
        })
        .collect();
    (header, rows)
}

/// Format a number for a report: fixed notation in the readable range,
/// scientific outside it, `nan`/`inf` spelled out.
#[must_use]
pub fn num(value: f64) -> String {
    if value.is_nan() {
        return "nan".to_string();
    }
    if value.is_infinite() {
        return if value > 0.0 { "inf" } else { "-inf" }.to_string();
    }
    if value == 0.0 {
        return "0.0000".to_string();
    }
    let magnitude = value.abs();
    if (1e-4..1e5).contains(&magnitude) {
        format!("{value:.4}")
    } else {
        format!("{value:.3e}")
    }
}

#[cfg(test)]
mod tests {
    use super::Summary;
    use crate::data::{Column, DataFrame};
    use crate::ols::ols;

    fn frame() -> DataFrame {
        DataFrame::from_columns(vec![
            ("y", Column::Numeric(vec![2.0, 4.0, 5.0, 4.0, 5.0])),
            ("x", Column::Numeric(vec![1.0, 2.0, 3.0, 4.0, 5.0])),
        ])
        .unwrap()
    }

    #[test]
    fn summary_contains_coefficients_and_statistics() {
        let m = ols(&frame(), "y ~ x").unwrap();
        let text = m.summary().to_string();
        assert!(text.contains("OLS Regression Results"));
        assert!(text.contains("Intercept"));
        assert!(text.contains("2.2000"));
        assert!(text.contains("0.6000"));
        assert!(text.contains("R-squared"));
    }

    #[test]
    fn to_rows_starts_with_the_header() {
        let m = ols(&frame(), "y ~ x").unwrap();
        let rows = m.summary().to_rows();
        assert_eq!(rows[0][1], "coef");
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[1][0], "Intercept");
    }

    #[test]
    fn number_formatting_is_readable() {
        assert_eq!(super::num(0.0), "0.0000");
        assert_eq!(super::num(f64::NAN), "nan");
        assert_eq!(super::num(1.5e-9), "1.500e-9");
        assert_eq!(super::num(2.2), "2.2000");
    }

    #[test]
    fn summary_is_a_summary_type() {
        let m = ols(&frame(), "y ~ x").unwrap();
        let s: Summary = m.summary();
        assert_eq!(s.header.len(), 7);
    }
}
