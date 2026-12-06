//! Design-matrix construction from a parsed [`Formula`].
//!
//! Categorical predictors use **treatment coding**: levels are sorted, the first
//! level is the reference and one indicator column is produced for every other
//! level (`C(g)[T.level]`). Sorting rather than order-of-appearance is what makes
//! the design matrix — and therefore every coefficient — reproducible.
//!
//! [`DesignSpec`] is the fitted encoding: it stores the training levels so that
//! [`DesignSpec::apply`] produces exactly the same columns for new data, and
//! rejects levels the model has never seen instead of silently encoding them as
//! all zeros.

use std::collections::BTreeMap;

use nalgebra::DMatrix;

use crate::data::DataFrame;
use crate::error::{Error, Result};
use crate::formula::{Formula, Term};

/// The reusable encoding of a formula: terms, intercept flag, categorical levels
/// and the resulting column names.
#[derive(Clone, Debug, PartialEq)]
pub struct DesignSpec {
    /// Terms in formula order (intercept excluded).
    pub terms: Vec<Term>,
    /// Whether an intercept column is included.
    pub intercept: bool,
    /// Training levels per categorical column (sorted).
    pub levels: BTreeMap<String, Vec<String>>,
    /// Column names, in design-matrix column order.
    pub names: Vec<String>,
}

impl DesignSpec {
    /// Fit the encoding on `df`: collect categorical levels and column names.
    ///
    /// # Errors
    ///
    /// [`Error::UnknownColumn`] when a term names a missing column,
    /// [`Error::NonNumericColumn`] for a numeric term on a categorical column,
    /// [`Error::NonFinite`] for `NaN`/infinite numeric values and
    /// [`Error::InvalidValue`] when a transform is undefined.
    pub fn fit(df: &DataFrame, formula: &Formula) -> Result<Self> {
        let mut categoricals = Vec::new();
        for term in &formula.terms {
            collect_categoricals(term, &mut categoricals);
        }
        categoricals.sort();
        categoricals.dedup();

        let mut levels = BTreeMap::new();
        for name in categoricals {
            levels.insert(name.clone(), df.levels(&name)?);
        }

        let mut names = Vec::new();
        if formula.intercept {
            names.push("Intercept".to_string());
        }
        for term in &formula.terms {
            for (name, _) in expand_term(term, df, &levels)? {
                names.push(name);
            }
        }

        Ok(Self {
            terms: formula.terms.clone(),
            intercept: formula.intercept,
            levels,
            names,
        })
    }

    /// Build the design matrix for `df` using the stored encoding.
    ///
    /// # Errors
    ///
    /// As [`DesignSpec::fit`], plus [`Error::InvalidValue`] when `df` contains a
    /// categorical level that was absent from the training data.
    pub fn apply(&self, df: &DataFrame) -> Result<DMatrix<f64>> {
        let n = df.nrows();
        let mut columns: Vec<Vec<f64>> = Vec::with_capacity(self.names.len());
        if self.intercept {
            columns.push(vec![1.0; n]);
        }
        for term in &self.terms {
            for (_, values) in expand_term(term, df, &self.levels)? {
                columns.push(values);
            }
        }
        if columns.len() != self.names.len() {
            return Err(Error::InvalidValue(format!(
                "design matrix has {} columns but the spec names {}",
                columns.len(),
                self.names.len()
            )));
        }
        Ok(assemble(n, &columns))
    }

    /// Number of design-matrix columns.
    #[must_use]
    pub fn ncols(&self) -> usize {
        self.names.len()
    }
}

/// Build a design matrix and its column names in one step.
///
/// # Errors
///
/// As [`DesignSpec::fit`].
pub fn design_matrix(df: &DataFrame, formula: &Formula) -> Result<(DMatrix<f64>, DesignSpec)> {
    let spec = DesignSpec::fit(df, formula)?;
    let x = spec.apply(df)?;
    Ok((x, spec))
}

fn assemble(n: usize, columns: &[Vec<f64>]) -> DMatrix<f64> {
    let p = columns.len();
    let mut data = Vec::with_capacity(n * p);
    for row in 0..n {
        for column in columns {
            data.push(column[row]);
        }
    }
    DMatrix::from_row_slice(n, p, &data)
}

fn collect_categoricals(term: &Term, out: &mut Vec<String>) {
    match term {
        Term::Categorical(name) => out.push(name.clone()),
        Term::Interaction(parts) => {
            for part in parts {
                collect_categoricals(part, out);
            }
        }
        _ => {}
    }
}

fn numeric_checked<'a>(df: &'a DataFrame, name: &str) -> Result<&'a [f64]> {
    let values = df.numeric(name)?;
    for (row, value) in values.iter().enumerate() {
        if !value.is_finite() {
            return Err(Error::NonFinite {
                column: name.to_string(),
                row,
            });
        }
    }
    Ok(values)
}

fn expand_term(
    term: &Term,
    df: &DataFrame,
    levels: &BTreeMap<String, Vec<String>>,
) -> Result<Vec<(String, Vec<f64>)>> {
    match term {
        Term::Intercept => Ok(vec![("Intercept".to_string(), vec![1.0; df.nrows()])]),
        Term::Numeric(name) => Ok(vec![(name.clone(), numeric_checked(df, name)?.to_vec())]),
        Term::Categorical(name) => {
            let values = df.categorical(name)?;
            let known = levels
                .get(name)
                .ok_or_else(|| Error::UnknownColumn(name.clone()))?;
            for (row, value) in values.iter().enumerate() {
                if !known.contains(value) {
                    return Err(Error::InvalidValue(format!(
                        "column `{name}` has level `{value}` at row {row} that was not seen during fit"
                    )));
                }
            }
            let mut out = Vec::new();
            for level in known.iter().skip(1) {
                let indicator = values
                    .iter()
                    .map(|value| if value == level { 1.0 } else { 0.0 })
                    .collect();
                out.push((format!("C({name})[T.{level}]"), indicator));
            }
            Ok(out)
        }
        Term::Poly { name, degree } => {
            let values = numeric_checked(df, name)?;
            let mut out = Vec::with_capacity(*degree);
            for k in 1..=*degree {
                // Degrees are bounded by the parser's `u32` and realistically tiny.
                let power = i32::try_from(k)
                    .map_err(|_| Error::Formula(format!("degree {k} is too large")))?;
                let column = values.iter().map(|x| x.powi(power)).collect();
                out.push((format!("poly({name},{degree}){k}"), column));
            }
            Ok(out)
        }
        Term::Transform { kind, name } => {
            let values = numeric_checked(df, name)?;
            let mut column = Vec::with_capacity(values.len());
            for (row, x) in values.iter().enumerate() {
                let y = kind.apply(*x).ok_or_else(|| {
                    Error::InvalidValue(format!(
                        "{} is undefined for `{name}` = {x} at row {row}",
                        kind.label(name)
                    ))
                })?;
                column.push(y);
            }
            Ok(vec![(kind.label(name), column)])
        }
        Term::Interaction(parts) => {
            let mut acc: Vec<(String, Vec<f64>)> = vec![(String::new(), vec![1.0; df.nrows()])];
            for part in parts {
                let factor = expand_term(part, df, levels)?;
                let mut next = Vec::with_capacity(acc.len() * factor.len());
                for (left_name, left) in &acc {
                    for (right_name, right) in &factor {
                        let name = if left_name.is_empty() {
                            right_name.clone()
                        } else {
                            format!("{left_name}:{right_name}")
                        };
                        let values = left
                            .iter()
                            .zip(right)
                            .map(|(a, b)| a * b)
                            .collect::<Vec<_>>();
                        next.push((name, values));
                    }
                }
                acc = next;
            }
            Ok(acc)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{DesignSpec, design_matrix};
    use crate::data::{Column, DataFrame};
    use crate::formula::parse;

    fn frame() -> DataFrame {
        DataFrame::from_columns(vec![
            ("y", Column::Numeric(vec![1.0, 2.0, 3.0, 4.0])),
            ("x", Column::Numeric(vec![1.0, 2.0, 3.0, 4.0])),
            (
                "g",
                Column::Categorical(vec!["b".into(), "a".into(), "b".into(), "a".into()]),
            ),
        ])
        .unwrap()
    }

    #[test]
    fn intercept_and_numeric() {
        let df = frame();
        let f = parse("y ~ x").unwrap();
        let (x, spec) = design_matrix(&df, &f).unwrap();
        assert_eq!(spec.names, vec!["Intercept", "x"]);
        assert_eq!(x.shape(), (4, 2));
        assert!((x[(0, 0)] - 1.0).abs() < 1e-12);
        assert!((x[(3, 1)] - 4.0).abs() < 1e-12);
    }

    #[test]
    fn treatment_coding_drops_the_first_sorted_level() {
        let df = frame();
        let f = parse("y ~ C(g)").unwrap();
        let (x, spec) = design_matrix(&df, &f).unwrap();
        assert_eq!(spec.names, vec!["Intercept", "C(g)[T.b]"]);
        // Rows 0 and 2 are level "b".
        assert_eq!(x[(0, 1)], 1.0);
        assert_eq!(x[(1, 1)], 0.0);
    }

    #[test]
    fn no_intercept() {
        let df = frame();
        let f = parse("y ~ x - 1").unwrap();
        let (x, spec) = design_matrix(&df, &f).unwrap();
        assert_eq!(spec.names, vec!["x"]);
        assert_eq!(x.shape(), (4, 1));
    }

    #[test]
    fn interactions_multiply_columns() {
        let df = frame();
        let f = parse("y ~ x:C(g)").unwrap();
        let (x, spec) = design_matrix(&df, &f).unwrap();
        assert_eq!(spec.names, vec!["Intercept", "x:C(g)[T.b]"]);
        // Row 0 is x=1 with level "b"; row 1 is x=2 with level "a".
        assert!((x[(0, 1)] - 1.0).abs() < 1e-12);
        assert!(x[(1, 1)].abs() < 1e-12);
    }

    #[test]
    fn transforms_and_polynomials() {
        let df = frame();
        let f = parse("y ~ log(x) + x**2 + poly(x, 2)").unwrap();
        let (x, spec) = design_matrix(&df, &f).unwrap();
        assert_eq!(
            spec.names,
            vec!["Intercept", "log(x)", "x^2", "poly(x,2)1", "poly(x,2)2"]
        );
        assert!((x[(1, 1)] - 2.0_f64.ln()).abs() < 1e-12);
        assert!((x[(1, 2)] - 4.0).abs() < 1e-12);
        assert!((x[(1, 4)] - 4.0).abs() < 1e-12);
    }

    #[test]
    fn unseen_levels_are_rejected_at_predict_time() {
        let df = frame();
        let f = parse("y ~ C(g)").unwrap();
        let spec = DesignSpec::fit(&df, &f).unwrap();
        let new = DataFrame::from_columns(vec![
            ("y", Column::Numeric(vec![1.0])),
            ("x", Column::Numeric(vec![1.0])),
            ("g", Column::Categorical(vec!["z".into()])),
        ])
        .unwrap();
        let err = spec.apply(&new).unwrap_err();
        assert!(err.to_string().contains("not seen during fit"));
    }

    #[test]
    fn non_finite_values_are_reported_with_row() {
        let df = DataFrame::from_columns(vec![
            ("y", Column::Numeric(vec![1.0, 2.0])),
            ("x", Column::Numeric(vec![1.0, f64::NAN])),
        ])
        .unwrap();
        let err = design_matrix(&df, &parse("y ~ x").unwrap()).unwrap_err();
        assert!(err.to_string().contains("row 1"));
    }

    #[test]
    fn log_of_zero_is_an_error_not_a_nan_column() {
        let df = DataFrame::from_columns(vec![
            ("y", Column::Numeric(vec![1.0, 2.0])),
            ("x", Column::Numeric(vec![0.0, 2.0])),
        ])
        .unwrap();
        let err = design_matrix(&df, &parse("y ~ log(x)").unwrap()).unwrap_err();
        assert!(err.to_string().contains("undefined"));
    }
}
