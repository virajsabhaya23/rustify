//! Classical hypothesis tests that do not need a regression model.

use crate::error::{Error, Result};
use crate::pval::{chi2_pvalue, t_pvalue};

/// Result of a t test.
#[derive(Debug, Clone, PartialEq)]
pub struct TTest {
    /// t statistic.
    pub t: f64,
    /// Degrees of freedom (fractional for Welch's test).
    pub df: f64,
    /// Two-sided p-value.
    pub p: f64,
    /// Estimated difference (mean, mean difference, or mean difference from `mu0`).
    pub estimate: f64,
    /// Standard error of the estimate.
    pub se: f64,
    /// Mean of the first sample.
    pub mean1: f64,
    /// Mean of the second sample, when there is one.
    pub mean2: Option<f64>,
    /// Human-readable test name.
    pub method: &'static str,
}

/// One-sample t test of `mean(x) == mu`.
///
/// # Errors
///
/// [`Error::InvalidValue`] for fewer than two observations, non-finite values,
/// or a zero-variance sample.
pub fn ttest_1samp(x: &[f64], mu: f64) -> Result<TTest> {
    check_sample(x, "sample")?;
    if !mu.is_finite() {
        return Err(Error::InvalidValue("mu must be finite".into()));
    }
    let n = x.len() as f64;
    let mean = x.iter().sum::<f64>() / n;
    let variance = x.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / (n - 1.0);
    if variance <= 0.0 {
        return Err(Error::InvalidValue("sample has zero variance".into()));
    }
    let se = (variance / n).sqrt();
    let t = (mean - mu) / se;
    Ok(TTest {
        t,
        df: n - 1.0,
        p: t_pvalue(t.abs(), n - 1.0),
        estimate: mean - mu,
        se,
        mean1: mean,
        mean2: None,
        method: "one-sample t-test",
    })
}

/// Two-sample t test, pooled (`equal_var = true`) or Welch's.
///
/// # Errors
///
/// [`Error::InvalidValue`] for samples shorter than two, non-finite values, or
/// zero combined variance.
pub fn ttest_ind(x: &[f64], y: &[f64], equal_var: bool) -> Result<TTest> {
    check_sample(x, "first sample")?;
    check_sample(y, "second sample")?;
    let n1 = x.len() as f64;
    let n2 = y.len() as f64;
    let mean1 = x.iter().sum::<f64>() / n1;
    let mean2 = y.iter().sum::<f64>() / n2;
    let var1 = x.iter().map(|v| (v - mean1).powi(2)).sum::<f64>() / (n1 - 1.0);
    let var2 = y.iter().map(|v| (v - mean2).powi(2)).sum::<f64>() / (n2 - 1.0);
    let difference = mean1 - mean2;

    let (se, df, method) = if equal_var {
        let pooled = ((n1 - 1.0) * var1 + (n2 - 1.0) * var2) / (n1 + n2 - 2.0);
        if pooled <= 0.0 {
            return Err(Error::InvalidValue("pooled variance is zero".into()));
        }
        (
            (pooled * (1.0 / n1 + 1.0 / n2)).sqrt(),
            n1 + n2 - 2.0,
            "pooled two-sample t-test",
        )
    } else {
        let se = (var1 / n1 + var2 / n2).sqrt();
        if se <= 0.0 {
            return Err(Error::InvalidValue("standard error is zero".into()));
        }
        let a = var1 / n1;
        let b = var2 / n2;
        let df = (se * se).powi(2) / (a * a / (n1 - 1.0) + b * b / (n2 - 1.0));
        (se, df, "Welch two-sample t-test")
    };

    let t = difference / se;
    Ok(TTest {
        t,
        df,
        p: t_pvalue(t.abs(), df),
        estimate: difference,
        se,
        mean1,
        mean2: Some(mean2),
        method,
    })
}

/// Paired t test on the differences `x - y`.
///
/// # Errors
///
/// [`Error::LengthMismatch`] for unequal lengths, and the same conditions as
/// [`ttest_1samp`].
pub fn ttest_rel(x: &[f64], y: &[f64]) -> Result<TTest> {
    if x.len() != y.len() {
        return Err(Error::LengthMismatch {
            expected: x.len(),
            found: y.len(),
        });
    }
    let differences: Vec<f64> = x.iter().zip(y).map(|(a, b)| a - b).collect();
    let mut result = ttest_1samp(&differences, 0.0)?;
    result.mean1 = x.iter().sum::<f64>() / x.len() as f64;
    result.mean2 = Some(y.iter().sum::<f64>() / y.len() as f64);
    result.method = "paired t-test";
    Ok(result)
}

/// Result of a chi-square contingency test.
#[derive(Debug, Clone, PartialEq)]
pub struct Chi2Test {
    /// Pearson chi-square statistic.
    pub chi2: f64,
    /// Degrees of freedom `(rows - 1)(cols - 1)`.
    pub df: usize,
    /// Upper-tail p-value.
    pub p: f64,
    /// Cramér's V effect size.
    pub cramers_v: f64,
    /// Expected counts under independence.
    pub expected: Vec<Vec<f64>>,
}

/// Pearson chi-square test of independence on a contingency table.
///
/// # Errors
///
/// [`Error::InvalidValue`] for tables that are not at least 2×2, ragged rows,
/// negative or non-finite counts, an empty table, or a zero expected count.
pub fn chi2_contingency(table: &[Vec<f64>]) -> Result<Chi2Test> {
    if table.len() < 2 {
        return Err(Error::InvalidValue(
            "contingency table needs at least two rows".into(),
        ));
    }
    let cols = table[0].len();
    if cols < 2 {
        return Err(Error::InvalidValue(
            "contingency table needs at least two columns".into(),
        ));
    }
    for (index, row) in table.iter().enumerate() {
        if row.len() != cols {
            return Err(Error::InvalidValue(format!(
                "row {index} has {} entries, expected {cols}",
                row.len()
            )));
        }
        for value in row {
            if !value.is_finite() || *value < 0.0 {
                return Err(Error::InvalidValue(
                    "contingency counts must be finite and non-negative".into(),
                ));
            }
        }
    }
    let total: f64 = table.iter().flat_map(|row| row.iter()).sum();
    if total <= 0.0 {
        return Err(Error::InvalidValue(
            "contingency table has no observations".into(),
        ));
    }
    let row_totals: Vec<f64> = table.iter().map(|row| row.iter().sum()).collect();
    let mut col_totals = vec![0.0; cols];
    for row in table {
        for (j, value) in row.iter().enumerate() {
            col_totals[j] += value;
        }
    }

    let mut chi2 = 0.0;
    let mut expected = Vec::with_capacity(table.len());
    for (i, row) in table.iter().enumerate() {
        let mut expected_row = Vec::with_capacity(cols);
        for (j, observed) in row.iter().enumerate() {
            let e = row_totals[i] * col_totals[j] / total;
            if e <= 0.0 {
                return Err(Error::InvalidValue(
                    "a zero expected count makes the chi-square approximation invalid".into(),
                ));
            }
            chi2 += (observed - e).powi(2) / e;
            expected_row.push(e);
        }
        expected.push(expected_row);
    }
    let df = (table.len() - 1) * (cols - 1);
    let min_dim = (table.len() - 1).min(cols - 1) as f64;
    Ok(Chi2Test {
        chi2,
        df,
        p: chi2_pvalue(chi2, df as f64),
        cramers_v: (chi2 / (total * min_dim)).sqrt(),
        expected,
    })
}

fn check_sample(values: &[f64], name: &str) -> Result<()> {
    if values.len() < 2 {
        return Err(Error::InvalidValue(format!(
            "{name} needs at least two observations"
        )));
    }
    if values.iter().any(|v| !v.is_finite()) {
        return Err(Error::InvalidValue(format!(
            "{name} contains non-finite values"
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{chi2_contingency, ttest_1samp, ttest_ind, ttest_rel};

    #[test]
    fn one_sample_t_of_identical_values_is_zero() {
        let r = ttest_1samp(&[1.0, 2.0, 3.0, 4.0, 5.0], 3.0).unwrap();
        assert!(r.t.abs() < 1e-12);
        assert!((r.p - 1.0).abs() < 1e-12);
        assert_eq!(r.df, 4.0);
    }

    #[test]
    fn one_sample_t_matches_hand_computation() {
        // mean 3, sd sqrt(2.5) = 1.5811, se = 1.5811/sqrt(5) = 0.7071,
        // t = (3 - 1) / 0.7071 = 2.8284 with 4 df.
        let r = ttest_1samp(&[1.0, 2.0, 3.0, 4.0, 5.0], 1.0).unwrap();
        assert!((r.t - 2.828_427_124_746_19).abs() < 1e-10, "t = {}", r.t);
        assert!((r.p - 0.047_36).abs() < 5e-4, "p = {}", r.p);
    }

    #[test]
    fn pooled_and_welch_agree_when_variances_match() {
        let x = [1.0, 2.0, 3.0, 4.0, 5.0];
        let y = [11.0, 12.0, 13.0, 14.0, 15.0];
        let pooled = ttest_ind(&x, &y, true).unwrap();
        let welch = ttest_ind(&x, &y, false).unwrap();
        assert!((pooled.t - welch.t).abs() < 1e-12);
        assert_eq!(pooled.df, 8.0);
        assert!((welch.df - 8.0).abs() < 1e-9);
        assert!(pooled.p < 1e-5);
    }

    #[test]
    fn paired_test_uses_differences() {
        let x = [10.0, 12.0, 14.0, 16.0, 18.0];
        let y = [9.0, 11.0, 12.5, 15.5, 17.0];
        let r = ttest_rel(&x, &y).unwrap();
        // Differences are [1, 1, 1.5, 0.5, 1]: mean 1, sd 0.35355, se 0.15811,
        // t = 6.3246 with 4 degrees of freedom.
        assert!((r.estimate - 1.0).abs() < 1e-12);
        assert!((r.t - 6.324_555_320_339_33).abs() < 1e-9, "t = {}", r.t);
        assert!(r.p < 0.01);
        assert_eq!(r.method, "paired t-test");
    }

    #[test]
    fn chi_square_matches_hand_computation() {
        // [[10, 20], [30, 40]]: row totals 30/70, column totals 40/60,
        // expected [[12, 18], [28, 42]] and chi2 = 0.7936508.
        let table = vec![vec![10.0, 20.0], vec![30.0, 40.0]];
        let r = chi2_contingency(&table).unwrap();
        assert_eq!(r.df, 1);
        assert!(
            (r.chi2 - 0.793_650_793_650_793_7).abs() < 1e-10,
            "{}",
            r.chi2
        );
        assert!((r.expected[0][0] - 12.0).abs() < 1e-12);
        assert!((r.expected[1][1] - 42.0).abs() < 1e-12);
        assert!((0.0..=1.0).contains(&r.p));
        assert!(r.p > 0.3 && r.p < 0.4, "p = {}", r.p);
    }

    #[test]
    fn degenerate_inputs_are_rejected() {
        assert!(ttest_1samp(&[1.0], 0.0).is_err());
        assert!(ttest_ind(&[1.0, 1.0], &[2.0, 2.0], true).is_err());
        assert!(chi2_contingency(&[vec![1.0, 2.0]]).is_err());
        assert!(chi2_contingency(&[vec![1.0, -2.0], vec![3.0, 4.0]]).is_err());
    }
}
