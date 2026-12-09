//! Design-matrix construction from a parsed [`Formula`].
//!
//! Categorical predictors use reduced-rank **contrast coding**: levels are
//! sorted, then [`Coding`] maps them to `levels - 1` columns. Treatment (the
//! default) drops the first level (`C(g)[T.b]`), Sum makes the last level the
//! negative sum of the others (`C(g, Sum)[S.a]`), Helmert compares each level with
//! the mean of the levels before it (`C(g, Helmert)[H.b]`), and Poly uses
//! orthonormal polynomial scores (`C(g, Poly).Linear`). The reduced-rank
//! matrices and default names match `patsy` 1.0, the encoder under
//! `statsmodels`. Sorting rather than
//! order-of-appearance is what makes the design matrix — and therefore every
//! coefficient — reproducible.
//!
//! [`DesignSpec`] is the fitted encoding: it stores the training levels so that
//! [`DesignSpec::apply`] produces exactly the same columns for new data, and
//! rejects levels the model has never seen instead of silently encoding them as
//! all zeros.

use std::collections::BTreeMap;

use nalgebra::DMatrix;

use crate::data::DataFrame;
use crate::error::{Error, Result};
use crate::formula::{Coding, Formula, Term};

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
        Term::Categorical { name, .. } => out.push(name.clone()),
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
        Term::Categorical { name, coding } => {
            let values = df.categorical(name)?;
            let known = levels
                .get(name)
                .ok_or_else(|| Error::UnknownColumn(name.clone()))?;
            let index: BTreeMap<&str, usize> = known
                .iter()
                .enumerate()
                .map(|(row, level)| (level.as_str(), row))
                .collect();
            let (column_names, matrix) = contrast(*coding, name, known);
            let mut columns: Vec<Vec<f64>> =
                vec![Vec::with_capacity(values.len()); column_names.len()];
            for (row, value) in values.iter().enumerate() {
                let Some(&level) = index.get(value.as_str()) else {
                    return Err(Error::InvalidValue(format!(
                        "column `{name}` has level `{value}` at row {row} that was not seen during fit"
                    )));
                };
                for (column, cell) in columns.iter_mut().zip(&matrix[level]) {
                    column.push(*cell);
                }
            }
            Ok(column_names.into_iter().zip(columns).collect())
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

/// Column names and a row-major contrast matrix for `coding` on `levels`.
///
/// Every coding is reduced rank, so the matrix has `levels - 1` columns (none
/// for a single level). The values follow `patsy.contrasts` 1.0 so a fit here
/// and a fit in `statsmodels` produce the same coefficients.
fn contrast(coding: Coding, name: &str, levels: &[String]) -> (Vec<String>, Vec<Vec<f64>>) {
    let k = levels.len();
    let p = k.saturating_sub(1);
    let mut values = vec![vec![0.0; p]; k];
    let mut names = Vec::with_capacity(p);
    match coding {
        Coding::Treatment => {
            for (index, level) in levels.iter().enumerate().skip(1) {
                values[index][index - 1] = 1.0;
                names.push(format!("C({name})[T.{level}]"));
            }
        }
        Coding::Sum => {
            for (index, level) in levels.iter().enumerate().take(p) {
                values[index][index] = 1.0;
                names.push(format!("C({name}, Sum)[S.{level}]"));
            }
            if let Some(last) = values.last_mut() {
                last.fill(-1.0);
            }
        }
        Coding::Helmert => {
            for (index, row) in values.iter_mut().enumerate() {
                for (column, value) in row.iter_mut().enumerate() {
                    *value = if index == 0 {
                        -1.0
                    } else if column + 1 == index {
                        index as f64
                    } else if column + 1 > index {
                        -1.0
                    } else {
                        0.0
                    };
                }
                if index >= 1 {
                    names.push(format!("C({name}, Helmert)[H.{}]", levels[index]));
                }
            }
        }
        Coding::Poly => {
            let matrix = poly_contrast(k);
            let suffixes = [".Linear", ".Quadratic", ".Cubic"];
            for column in 0..p {
                for (row, value) in values.iter_mut().enumerate() {
                    value[column] = matrix[row][column + 1];
                }
                let suffix = suffixes
                    .get(column)
                    .copied()
                    .map_or_else(|| format!("^{}", column + 1), ToString::to_string);
                names.push(format!("C({name}, Poly){suffix}"));
            }
        }
    }
    (names, values)
}

/// Rows of the orthonormal polynomial basis for `k` equally spaced levels.
///
/// This equals the positive-diagonal QR basis `patsy` computes, which is R's
/// `contr.poly`. Modified Gram-Schmidt produces it directly: column 0 is the
/// constant, and the positive diagonal fixes the sign of every later column.
fn poly_contrast(k: usize) -> Vec<Vec<f64>> {
    let center = (k as f64 - 1.0) / 2.0;
    let mut columns: Vec<Vec<f64>> = (0..k)
        .map(|power| {
            let exponent = i32::try_from(power).unwrap_or(i32::MAX);
            (0..k)
                .map(|level| (level as f64 - center).powi(exponent))
                .collect()
        })
        .collect();
    for j in 0..k {
        let (left, right) = columns.split_at_mut(j);
        let column = &mut right[0];
        for basis in left {
            let dot: f64 = basis.iter().zip(column.iter()).map(|(a, b)| a * b).sum();
            for (value, q) in column.iter_mut().zip(basis) {
                *value -= dot * *q;
            }
        }
        let norm = column.iter().map(|value| value * value).sum::<f64>().sqrt();
        if norm > 0.0 {
            for value in column.iter_mut() {
                *value /= norm;
            }
        }
    }
    (0..k)
        .map(|row| columns.iter().map(|column| column[row]).collect())
        .collect()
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

    fn four_level_frame() -> DataFrame {
        DataFrame::from_columns(vec![
            ("y", Column::Numeric(vec![1.0, 2.0, 3.0, 4.0])),
            (
                "g",
                Column::Categorical(vec!["a".into(), "b".into(), "c".into(), "d".into()]),
            ),
        ])
        .unwrap()
    }

    fn assert_contrast(x: &nalgebra::DMatrix<f64>, expected: &[&[f64]], label: &str) {
        for (row, want) in expected.iter().enumerate() {
            for (column, value) in want.iter().enumerate() {
                let got = x[(row, column + 1)];
                assert!(
                    (got - value).abs() < 1e-12,
                    "{label} row {row} column {column}: {got} vs {value}"
                );
            }
        }
    }

    #[test]
    fn sum_coding_makes_the_last_level_the_negative_sum() {
        let df = four_level_frame();
        let (x, spec) = design_matrix(&df, &parse("y ~ C(g, Sum)").unwrap()).unwrap();
        assert_eq!(
            spec.names,
            vec![
                "Intercept",
                "C(g, Sum)[S.a]",
                "C(g, Sum)[S.b]",
                "C(g, Sum)[S.c]"
            ]
        );
        assert_eq!(
            x.row(3).iter().copied().collect::<Vec<_>>(),
            [1.0, -1.0, -1.0, -1.0]
        );
        assert_eq!(
            x.row(1).iter().copied().collect::<Vec<_>>(),
            [1.0, 0.0, 1.0, 0.0]
        );
        for column in 1..4 {
            let total: f64 = x.column(column).iter().sum();
            assert!(
                total.abs() < 1e-12,
                "sum coding column {column} sums to {total}"
            );
        }
    }

    #[test]
    fn helmert_coding_matches_patsy() {
        let df = four_level_frame();
        let (x, spec) = design_matrix(&df, &parse("y ~ C(g, Helmert)").unwrap()).unwrap();
        assert_eq!(
            spec.names,
            vec![
                "Intercept",
                "C(g, Helmert)[H.b]",
                "C(g, Helmert)[H.c]",
                "C(g, Helmert)[H.d]"
            ]
        );
        // patsy.contrasts.Helmert().code_without_intercept(["a", "b", "c", "d"])
        let expected = [
            [-1.0, -1.0, -1.0],
            [1.0, -1.0, -1.0],
            [0.0, 2.0, -1.0],
            [0.0, 0.0, 3.0],
        ];
        for row in 0..4 {
            for column in 0..3 {
                assert!(
                    (x[(row, column + 1)] - expected[row][column]).abs() < 1e-12,
                    "row {row} column {column}"
                );
            }
        }
    }

    #[test]
    fn polynomial_coding_matches_r_contr_poly() {
        let df = four_level_frame();
        let (x, spec) = design_matrix(&df, &parse("y ~ C(g, Poly)").unwrap()).unwrap();
        assert_eq!(
            spec.names,
            vec![
                "Intercept",
                "C(g, Poly).Linear",
                "C(g, Poly).Quadratic",
                "C(g, Poly).Cubic"
            ]
        );
        // R `options(digits=15); contr.poly(4)`; patsy produces the same values.
        assert_contrast(
            &x,
            &[
                &[-0.670_820_393_249_936_9, 0.5, -0.223_606_797_749_978_96],
                &[-0.223_606_797_749_978_96, -0.5, 0.670_820_393_249_936_9],
                &[0.223_606_797_749_978_96, -0.5, -0.670_820_393_249_936_9],
                &[0.670_820_393_249_936_9, 0.5, 0.223_606_797_749_978_96],
            ],
            "4-level",
        );
        // Orthonormal columns are what makes the coefficients independent.
        for left in 1..4 {
            for right in 1..4 {
                let dot: f64 = x
                    .column(left)
                    .iter()
                    .zip(x.column(right))
                    .map(|(a, b)| a * b)
                    .sum();
                let want = if left == right { 1.0 } else { 0.0 };
                assert!(
                    (dot - want).abs() < 1e-12,
                    "columns {left}/{right} dot {dot}"
                );
            }
        }

        // Two levels: one unit-norm linear column.
        let two = DataFrame::from_columns(vec![
            ("y", Column::Numeric(vec![1.0, 2.0])),
            ("g", Column::Categorical(vec!["a".into(), "b".into()])),
        ])
        .unwrap();
        let (x, spec) = design_matrix(&two, &parse("y ~ C(g, Poly)").unwrap()).unwrap();
        assert_eq!(spec.names, vec!["Intercept", "C(g, Poly).Linear"]);
        assert!((x[(0, 1)] + std::f64::consts::FRAC_1_SQRT_2).abs() < 1e-12);
        assert!((x[(1, 1)] - std::f64::consts::FRAC_1_SQRT_2).abs() < 1e-12);

        // Five levels: above the cubic, patsy names the column by its power.
        let five = DataFrame::from_columns(vec![
            ("y", Column::Numeric(vec![1.0; 5])),
            (
                "g",
                Column::Categorical(
                    ["a", "b", "c", "d", "e"]
                        .iter()
                        .map(ToString::to_string)
                        .collect(),
                ),
            ),
        ])
        .unwrap();
        let (x, spec) = design_matrix(&five, &parse("y ~ C(g, Poly)").unwrap()).unwrap();
        assert_eq!(spec.names.last().unwrap(), "C(g, Poly)^4");
        // patsy.contrasts.Poly().code_without_intercept(["a".."e"]); the two
        // exact zeros are 1e-17 in patsy and 0 here, well inside 1e-12.
        assert_contrast(
            &x,
            &[
                &[
                    -0.632_455_532_033_675_9,
                    0.534_522_483_824_848_7,
                    -0.316_227_766_016_837_9,
                    0.119_522_860_933_439_4,
                ],
                &[
                    -0.316_227_766_016_837_8,
                    -0.267_261_241_912_424_4,
                    0.632_455_532_033_675_9,
                    -0.478_091_443_733_757_3,
                ],
                &[0.0, -0.534_522_483_824_848_7, 0.0, 0.717_137_165_600_636_2],
                &[
                    0.316_227_766_016_837_9,
                    -0.267_261_241_912_424_5,
                    -0.632_455_532_033_675_9,
                    -0.478_091_443_733_757_6,
                ],
                &[
                    0.632_455_532_033_676_1,
                    0.534_522_483_824_848_7,
                    0.316_227_766_016_837_8,
                    0.119_522_860_933_439_5,
                ],
            ],
            "5-level",
        );
    }

    #[test]
    fn apply_reuses_the_coding_on_new_rows() {
        let df = four_level_frame();
        let spec = DesignSpec::fit(&df, &parse("y ~ C(g, Sum)").unwrap()).unwrap();
        let new = DataFrame::from_columns(vec![
            ("y", Column::Numeric(vec![9.0])),
            ("g", Column::Categorical(vec!["d".into()])),
        ])
        .unwrap();
        let x = spec.apply(&new).unwrap();
        assert_eq!(
            x.row(0).iter().copied().collect::<Vec<_>>(),
            [1.0, -1.0, -1.0, -1.0]
        );
    }

    #[test]
    fn explicit_treatment_coding_sits_beside_the_default() {
        let df = four_level_frame();
        let default = design_matrix(&df, &parse("y ~ C(g)").unwrap()).unwrap();
        let explicit = design_matrix(&df, &parse("y ~ C(g, Treatment)").unwrap()).unwrap();
        assert_eq!(default.1.names, explicit.1.names);
        assert_eq!(default.0, explicit.0);
    }

    #[test]
    fn coding_applies_inside_an_interaction() {
        let mut df = four_level_frame();
        df.push_column("x", Column::Numeric(vec![1.0, 2.0, 3.0, 4.0]))
            .unwrap();
        let (x, spec) = design_matrix(&df, &parse("y ~ x:C(g, Sum)").unwrap()).unwrap();
        assert_eq!(
            spec.names,
            vec![
                "Intercept",
                "x:C(g, Sum)[S.a]",
                "x:C(g, Sum)[S.b]",
                "x:C(g, Sum)[S.c]"
            ]
        );
        // Level "a" at x=1 contributes a 1 in its column, and the last level
        // contributes -x in every column.
        assert_eq!(x[(0, 1)], 1.0);
        assert_eq!(x[(3, 1)], -4.0);
        assert_eq!(x[(3, 2)], -4.0);
        assert_eq!(x[(3, 3)], -4.0);
    }
}
