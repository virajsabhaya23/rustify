//! The shared data primitive: a column-major table of named `f64` columns.

use std::cmp::Ordering;

use nalgebra::DMatrix;

use crate::error::{Error, Result};

/// A column-major table of named numeric columns.
///
/// `Table` is deliberately small: it is the common currency between
/// transformers, estimators and metrics, and it must be cheap to move across a
/// `PyO3` boundary without a C data interface. It is not a dataframe: there is
/// no index, no dtype system and no join.
///
/// # Examples
///
/// ```
/// use learnforge::Table;
///
/// let table = Table::from_csv_str("x,y\n1,2\n3,4").unwrap();
/// assert_eq!(table.n_rows(), 2);
/// assert_eq!(table.column("y").unwrap(), &[2.0, 4.0]);
/// ```
#[derive(Clone, Debug, PartialEq)]
pub struct Table {
    names: Vec<String>,
    columns: Vec<Vec<f64>>,
    n_rows: usize,
}

impl Table {
    /// Builds a table from column names and column-major data.
    ///
    /// # Errors
    ///
    /// Returns [`Error::EmptyData`] when there is no column, [`Error::DimensionMismatch`]
    /// when names and columns disagree, [`Error::Ragged`] when a column has the
    /// wrong length and [`Error::DuplicateColumn`] on repeated names.
    pub fn new(names: Vec<String>, columns: Vec<Vec<f64>>) -> Result<Self> {
        if names.is_empty() || columns.is_empty() {
            return Err(Error::EmptyData);
        }
        if names.len() != columns.len() {
            return Err(Error::DimensionMismatch {
                expected: names.len(),
                found: columns.len(),
            });
        }
        let n_rows = columns[0].len();
        for (i, column) in columns.iter().enumerate() {
            if column.len() != n_rows {
                return Err(Error::Ragged {
                    column: i,
                    expected: n_rows,
                    found: column.len(),
                });
            }
        }
        let mut seen = std::collections::BTreeSet::new();
        for name in &names {
            if !seen.insert(name.clone()) {
                return Err(Error::DuplicateColumn(name.clone()));
            }
        }
        Ok(Self {
            names,
            columns,
            n_rows,
        })
    }

    /// Builds a table with generated column names (`0`, `1`, ...).
    ///
    /// # Errors
    ///
    /// Propagates [`Table::new`]'s validation errors.
    pub fn from_columns(columns: Vec<Vec<f64>>) -> Result<Self> {
        let names = (0..columns.len()).map(|i| i.to_string()).collect();
        Self::new(names, columns)
    }

    /// Parses a CSV string with a header row and numeric fields.
    ///
    /// Blank lines are ignored. Fields are trimmed; surrounding double quotes on
    /// the header are stripped. Values must parse as `f64`.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Csv`] for malformed input and [`Error::Ragged`] when a
    /// row has the wrong number of fields.
    pub fn from_csv_str(input: &str) -> Result<Self> {
        let mut lines = input.lines().filter(|line| !line.trim().is_empty());
        let header = lines
            .next()
            .ok_or_else(|| Error::Csv("empty input".to_string()))?;
        let names: Vec<String> = header
            .split(',')
            .map(|field| field.trim().trim_matches('"').to_string())
            .collect();
        if names.is_empty() {
            return Err(Error::Csv("empty header".to_string()));
        }
        let mut columns = vec![Vec::new(); names.len()];
        for (offset, line) in lines.enumerate() {
            let row = offset + 2; // 1-based line number, header is line 1
            let fields: Vec<&str> = line.split(',').map(str::trim).collect();
            if fields.len() != names.len() {
                return Err(Error::Ragged {
                    column: fields.len(),
                    expected: names.len(),
                    found: fields.len(),
                });
            }
            for (index, field) in fields.iter().enumerate() {
                let value = field.parse::<f64>().map_err(|_| {
                    Error::Csv(format!(
                        "line {row}, column {:?}: cannot parse {field:?} as a number",
                        names[index]
                    ))
                })?;
                columns[index].push(value);
            }
        }
        Self::new(names, columns)
    }

    /// Number of rows.
    #[must_use]
    pub fn n_rows(&self) -> usize {
        self.n_rows
    }

    /// Number of columns.
    #[must_use]
    pub fn n_cols(&self) -> usize {
        self.names.len()
    }

    /// Column names, in order.
    #[must_use]
    pub fn names(&self) -> &[String] {
        &self.names
    }

    /// Returns the position of `name`.
    ///
    /// # Errors
    ///
    /// Returns [`Error::MissingColumn`] when the column does not exist.
    pub fn column_index(&self, name: &str) -> Result<usize> {
        self.names
            .iter()
            .position(|candidate| candidate == name)
            .ok_or_else(|| Error::MissingColumn(name.to_string()))
    }

    /// Returns the values of a column.
    ///
    /// # Errors
    ///
    /// Returns [`Error::MissingColumn`] when the column does not exist.
    pub fn column(&self, name: &str) -> Result<&[f64]> {
        let index = self.column_index(name)?;
        Ok(&self.columns[index])
    }

    /// Returns the values at a column position.
    ///
    /// # Errors
    ///
    /// Returns [`Error::MissingColumn`] when `index` is out of bounds.
    pub fn column_at(&self, index: usize) -> Result<&[f64]> {
        self.columns
            .get(index)
            .map(Vec::as_slice)
            .ok_or_else(|| Error::MissingColumn(index.to_string()))
    }

    /// Returns row `index` as a fresh vector.
    ///
    /// # Errors
    ///
    /// Returns [`Error::DimensionMismatch`] when the row is out of bounds.
    pub fn row(&self, index: usize) -> Result<Vec<f64>> {
        if index >= self.n_rows {
            return Err(Error::DimensionMismatch {
                expected: self.n_rows,
                found: index,
            });
        }
        Ok(self.columns.iter().map(|column| column[index]).collect())
    }

    /// Returns a new table containing only `names`, in the given order.
    ///
    /// # Errors
    ///
    /// Returns [`Error::MissingColumn`] for an unknown name.
    pub fn select(&self, names: &[&str]) -> Result<Self> {
        let mut columns = Vec::with_capacity(names.len());
        let mut selected = Vec::with_capacity(names.len());
        for name in names {
            columns.push(self.column(name)?.to_vec());
            selected.push((*name).to_string());
        }
        Self::new(selected, columns)
    }

    /// Returns a new table with `name` set to `values`, replacing or appending.
    ///
    /// # Errors
    ///
    /// Returns [`Error::DimensionMismatch`] when `values` has the wrong length.
    pub fn with_column(&self, name: &str, values: &[f64]) -> Result<Self> {
        if values.len() != self.n_rows {
            return Err(Error::DimensionMismatch {
                expected: self.n_rows,
                found: values.len(),
            });
        }
        let mut names = self.names.clone();
        let mut columns = self.columns.clone();
        if let Some(index) = self.names.iter().position(|candidate| candidate == name) {
            columns[index] = values.to_vec();
        } else {
            names.push(name.to_string());
            columns.push(values.to_vec());
        }
        Self::new(names, columns)
    }

    /// Returns a new table without the column `name`.
    ///
    /// # Errors
    ///
    /// Returns [`Error::MissingColumn`] for an unknown name.
    pub fn without(&self, name: &str) -> Result<Self> {
        let index = self.column_index(name)?;
        self.without_index(index)
    }

    fn without_index(&self, index: usize) -> Result<Self> {
        let names = self
            .names
            .iter()
            .enumerate()
            .filter(|(i, _)| *i != index)
            .map(|(_, name)| name.clone())
            .collect::<Vec<_>>();
        let columns = self
            .columns
            .iter()
            .enumerate()
            .filter(|(i, _)| *i != index)
            .map(|(_, column)| column.clone())
            .collect::<Vec<_>>();
        Self::new(names, columns)
    }

    /// Splits a numeric class column off as `usize` labels.
    ///
    /// Distinct values are sorted and mapped to `0..k`, so the encoding is
    /// deterministic and independent of row order.
    ///
    /// # Errors
    ///
    /// Returns [`Error::MissingColumn`] for an unknown name and
    /// [`Error::NonFinite`] when the target contains `NaN` or infinity.
    pub fn split_target(&self, name: &str) -> Result<(Self, Vec<usize>)> {
        let index = self.column_index(name)?;
        let target = &self.columns[index];
        let mut unique: Vec<f64> = target.clone();
        unique.sort_by(|a, b| a.partial_cmp(b).unwrap_or(Ordering::Equal));
        if unique.iter().any(|value| !value.is_finite()) {
            return Err(Error::NonFinite {
                column: name.to_string(),
            });
        }
        unique.dedup();
        let mut labels = Vec::with_capacity(target.len());
        for value in target {
            let position = unique
                .binary_search_by(|probe| probe.partial_cmp(value).unwrap_or(Ordering::Equal))
                .map_err(|_| Error::NonFinite {
                    column: name.to_string(),
                })?;
            labels.push(position);
        }
        Ok((self.without_index(index)?, labels))
    }

    /// Splits a numeric target column off as continuous values.
    ///
    /// # Errors
    ///
    /// Returns [`Error::MissingColumn`] for an unknown name.
    pub fn split_target_continuous(&self, name: &str) -> Result<(Self, Vec<f64>)> {
        let index = self.column_index(name)?;
        let target = self.columns[index].clone();
        Ok((self.without_index(index)?, target))
    }

    /// Returns a new table with the selected rows, in the given order.
    ///
    /// # Errors
    ///
    /// Returns [`Error::DimensionMismatch`] when a row index is out of bounds.
    pub fn take_rows(&self, rows: &[usize]) -> Result<Self> {
        for &row in rows {
            if row >= self.n_rows {
                return Err(Error::DimensionMismatch {
                    expected: self.n_rows,
                    found: row,
                });
            }
        }
        let columns = self
            .columns
            .iter()
            .map(|column| rows.iter().map(|&row| column[row]).collect())
            .collect();
        Self::new(self.names.clone(), columns)
    }

    /// Replaces every column with `mapper(column_name, value)`.
    #[must_use]
    pub fn map(&self, mut mapper: impl FnMut(&str, f64) -> f64) -> Self {
        let columns = self
            .columns
            .iter()
            .zip(&self.names)
            .map(|(column, name)| column.iter().map(|&value| mapper(name, value)).collect())
            .collect();
        Self {
            names: self.names.clone(),
            columns,
            n_rows: self.n_rows,
        }
    }

    /// Checks that every value is finite.
    ///
    /// # Errors
    ///
    /// Returns [`Error::NonFinite`] naming the first offending column.
    pub fn validate_finite(&self) -> Result<()> {
        for (column, name) in self.columns.iter().zip(&self.names) {
            if column.iter().any(|value| !value.is_finite()) {
                return Err(Error::NonFinite {
                    column: name.clone(),
                });
            }
        }
        Ok(())
    }

    /// Column-major matrix view of the table, for linear-algebra backends.
    #[must_use]
    pub fn to_matrix(&self) -> DMatrix<f64> {
        let mut flat = Vec::with_capacity(self.n_rows * self.n_cols());
        for column in &self.columns {
            flat.extend_from_slice(column);
        }
        DMatrix::from_column_slice(self.n_rows, self.n_cols(), &flat)
    }

    /// Iterator over `(name, values)` pairs.
    pub fn iter(&self) -> impl Iterator<Item = (&str, &[f64])> {
        self.names
            .iter()
            .map(String::as_str)
            .zip(self.columns.iter().map(Vec::as_slice))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn csv_round_trip() {
        let table = Table::from_csv_str("a,b\n1,2\n3,4\n").unwrap();
        assert_eq!(table.n_rows(), 2);
        assert_eq!(table.n_cols(), 2);
        assert_eq!(table.column("a").unwrap(), &[1.0, 3.0]);
        assert_eq!(table.column("b").unwrap(), &[2.0, 4.0]);
    }

    #[test]
    fn csv_rejects_ragged_rows() {
        let error = Table::from_csv_str("a,b\n1,2\n3").unwrap_err();
        assert!(matches!(error, Error::Ragged { .. }));
    }

    #[test]
    fn csv_rejects_non_numeric_fields() {
        let error = Table::from_csv_str("a\n1\nnope").unwrap_err();
        assert!(matches!(error, Error::Csv(_)));
    }

    #[test]
    fn target_encoding_is_sorted_and_deterministic() {
        let table = Table::from_csv_str("x,y\n1,10\n2,5\n3,10").unwrap();
        let (features, labels) = table.split_target("y").unwrap();
        assert_eq!(features.names(), &["x".to_string()]);
        assert_eq!(labels, vec![1, 0, 1]);
    }

    #[test]
    fn duplicate_names_are_rejected() {
        let error =
            Table::new(vec!["a".into(), "a".into()], vec![vec![1.0], vec![2.0]]).unwrap_err();
        assert!(matches!(error, Error::DuplicateColumn(_)));
    }

    #[test]
    fn matrix_is_column_major() {
        let table = Table::from_csv_str("a,b\n1,2\n3,4").unwrap();
        let matrix = table.to_matrix();
        assert_eq!(matrix[(0, 0)], 1.0);
        assert_eq!(matrix[(1, 1)], 4.0);
    }
}
