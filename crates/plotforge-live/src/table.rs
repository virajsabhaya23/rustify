//! Columnar data frames for dashboard documents.
//!
//! A [`Table`] is intentionally small: named, equal-length columns of `f64` or
//! `String` values, plus slicing and equality filtering. That is all a
//! server-rendered dashboard needs, and it keeps the crate free of a dataframe
//! dependency.

use crate::{Error, Result};

/// A single named column.
#[derive(Clone, Debug, PartialEq)]
pub enum Column {
    /// Numeric column.
    Float(Vec<f64>),
    /// Text column, used for categories and labels.
    Text(Vec<String>),
}

impl Column {
    /// Number of values in the column.
    #[must_use]
    pub fn len(&self) -> usize {
        match self {
            Column::Float(values) => values.len(),
            Column::Text(values) => values.len(),
        }
    }

    /// Whether the column holds no values.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// `"float"` or `"text"`, for error messages.
    #[must_use]
    pub fn kind(&self) -> &'static str {
        match self {
            Column::Float(_) => "float",
            Column::Text(_) => "text",
        }
    }

    /// Borrow the column as numbers, or explain why it is not numeric.
    ///
    /// # Errors
    ///
    /// Fails with [`Error::ColumnType`] when the column holds text.
    pub fn as_float(&self, name: &str) -> Result<&[f64]> {
        match self {
            Column::Float(values) => Ok(values),
            Column::Text(_) => Err(Error::ColumnType {
                column: name.to_string(),
                expected: "float",
                found: "text",
            }),
        }
    }

    /// Borrow the column as text, or explain why it is not text.
    ///
    /// # Errors
    ///
    /// Fails with [`Error::ColumnType`] when the column holds numbers.
    pub fn as_text(&self, name: &str) -> Result<&[String]> {
        match self {
            Column::Text(values) => Ok(values),
            Column::Float(_) => Err(Error::ColumnType {
                column: name.to_string(),
                expected: "text",
                found: "float",
            }),
        }
    }

    fn value_as_string(&self, index: usize) -> String {
        match self {
            Column::Float(values) => crate::spec::format_number(values[index]),
            Column::Text(values) => values[index].clone(),
        }
    }
}

/// An immutable table of named columns.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Table {
    names: Vec<String>,
    columns: Vec<Column>,
}

impl Table {
    /// An empty table.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Build a table from `(name, column)` pairs, validating lengths.
    ///
    /// # Errors
    ///
    /// Fails with [`Error::LengthMismatch`] when a column's length differs from
    /// the first, or [`Error::DuplicateColumn`] when a name repeats.
    pub fn from_columns(columns: Vec<(String, Column)>) -> Result<Self> {
        let mut table = Self::new();
        for (name, column) in columns {
            table.push_column(name, column)?;
        }
        Ok(table)
    }

    /// Add a numeric column, returning the table for chaining.
    ///
    /// # Errors
    ///
    /// Fails when the length differs from the existing columns or the name is
    /// already present.
    pub fn with_float(mut self, name: &str, values: Vec<f64>) -> Result<Self> {
        self.push_column(name.to_string(), Column::Float(values))?;
        Ok(self)
    }

    /// Add a text column, returning the table for chaining.
    ///
    /// # Errors
    ///
    /// Fails when the length differs from the existing columns or the name is
    /// already present.
    pub fn with_text(mut self, name: &str, values: Vec<String>) -> Result<Self> {
        self.push_column(name.to_string(), Column::Text(values))?;
        Ok(self)
    }

    /// Append a column in place.
    ///
    /// # Errors
    ///
    /// Rejects duplicate names and columns whose length differs from the
    /// existing columns.
    pub fn push_column(&mut self, name: String, column: Column) -> Result<()> {
        if self.names.iter().any(|existing| existing == &name) {
            return Err(Error::DuplicateColumn(name));
        }
        if let Some(first) = self.columns.first() {
            if first.len() != column.len() {
                return Err(Error::LengthMismatch {
                    expected: first.len(),
                    found: column.len(),
                });
            }
        }
        self.names.push(name);
        self.columns.push(column);
        Ok(())
    }

    /// Number of rows.
    #[must_use]
    pub fn len(&self) -> usize {
        self.columns.first().map_or(0, Column::len)
    }

    /// Whether the table has no rows or no columns.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Column names in insertion order.
    #[must_use]
    pub fn names(&self) -> &[String] {
        &self.names
    }

    /// Look up a column by name.
    #[must_use]
    pub fn column(&self, name: &str) -> Option<&Column> {
        self.names
            .iter()
            .position(|n| n == name)
            .map(|index| &self.columns[index])
    }

    /// Borrow a numeric column.
    ///
    /// # Errors
    ///
    /// Fails with [`Error::UnknownColumn`] when the name is absent, or
    /// [`Error::ColumnType`] when the column holds text.
    pub fn float(&self, name: &str) -> Result<&[f64]> {
        let column = self.column(name).ok_or_else(|| Error::UnknownColumn {
            column: name.to_string(),
            table: String::new(),
        })?;
        column.as_float(name)
    }

    /// Borrow a text column.
    ///
    /// # Errors
    ///
    /// Fails with [`Error::UnknownColumn`] when the name is absent, or
    /// [`Error::ColumnType`] when the column holds numbers.
    pub fn text(&self, name: &str) -> Result<&[String]> {
        let column = self.column(name).ok_or_else(|| Error::UnknownColumn {
            column: name.to_string(),
            table: String::new(),
        })?;
        column.as_text(name)
    }

    /// Borrow any column, with the table name attached to the error.
    pub(crate) fn column_in(&self, table: &str, name: &str) -> Result<&Column> {
        self.column(name).ok_or_else(|| Error::UnknownColumn {
            column: name.to_string(),
            table: table.to_string(),
        })
    }

    /// Values of a column rendered as strings, for categorical axes.
    pub(crate) fn labels_in(&self, table: &str, name: &str) -> Result<Vec<String>> {
        let column = self.column_in(table, name)?;
        Ok((0..column.len())
            .map(|i| column.value_as_string(i))
            .collect())
    }

    /// Rows `start..end`, clamped to the table bounds.
    ///
    /// # Errors
    ///
    /// Fails only if the resulting row count would be inconsistent; the range
    /// itself is clamped rather than rejected.
    pub fn slice(&self, start: usize, end: usize) -> Result<Self> {
        let len = self.len();
        let start = start.min(len);
        let end = end.clamp(start, len);
        let columns = self
            .columns
            .iter()
            .zip(&self.names)
            .map(|(column, name)| {
                let sliced = match column {
                    Column::Float(values) => Column::Float(values[start..end].to_vec()),
                    Column::Text(values) => Column::Text(values[start..end].to_vec()),
                };
                (name.clone(), sliced)
            })
            .collect();
        Self::from_columns(columns)
    }

    /// Rows whose column equals `value` (numeric or textual equality).
    ///
    /// # Errors
    ///
    /// Fails when the column does not exist.
    pub fn filter_eq(&self, name: &str, value: &str) -> Result<Self> {
        let column = self.column_in("", name)?;
        let keep: Vec<usize> = match column {
            Column::Text(values) => (0..values.len()).filter(|i| values[*i] == value).collect(),
            Column::Float(values) => match value.parse::<f64>() {
                Ok(target) => (0..values.len()).filter(|i| values[*i] == target).collect(),
                Err(_) => Vec::new(),
            },
        };
        let columns = self
            .columns
            .iter()
            .zip(&self.names)
            .map(|(column, name)| {
                let filtered = match column {
                    Column::Float(values) => {
                        Column::Float(keep.iter().map(|i| values[*i]).collect())
                    }
                    Column::Text(values) => {
                        Column::Text(keep.iter().map(|i| values[*i].clone()).collect())
                    }
                };
                (name.clone(), filtered)
            })
            .collect();
        Self::from_columns(columns)
    }

    /// Distinct values of a text column, in first-appearance order.
    ///
    /// # Errors
    ///
    /// Fails when the column does not exist or is numeric.
    pub fn unique(&self, name: &str) -> Result<Vec<String>> {
        let column = self.column_in("", name)?;
        let values = column.as_text(name)?;
        let mut seen = Vec::new();
        for value in values {
            if !seen.contains(value) {
                seen.push(value.clone());
            }
        }
        Ok(seen)
    }

    /// Sum a numeric column per distinct value of a text column.
    ///
    /// Groups appear in first-appearance order, so a bar chart keeps a stable
    /// axis instead of inheriting a hash map's order. NaN propagates: a group
    /// containing NaN sums to NaN, and the bar renderer skips non-finite values
    /// both when drawing and when computing limits, so that group is absent
    /// from the chart rather than drawn at a wrong height.
    ///
    /// # Errors
    ///
    /// Fails when either column is missing or has the wrong type.
    pub fn group_sum(&self, by: &str, value: &str) -> Result<Self> {
        let labels = self.text(by)?;
        let values = self.float(value)?;
        let mut groups: Vec<String> = Vec::new();
        let mut sums: Vec<f64> = Vec::new();
        for (label, sample) in labels.iter().zip(values) {
            if let Some(index) = groups.iter().position(|group| group == label) {
                sums[index] += sample;
            } else {
                groups.push(label.clone());
                sums.push(*sample);
            }
        }
        Self::from_columns(vec![
            (by.to_string(), Column::Text(groups)),
            (value.to_string(), Column::Float(sums)),
        ])
    }

    /// Minimum and maximum of a numeric column, ignoring NaN.
    ///
    /// # Errors
    ///
    /// Fails when the column does not exist or is not numeric.
    pub fn extent(&self, name: &str) -> Result<(f64, f64)> {
        let values = self.float(name)?;
        let mut min = f64::INFINITY;
        let mut max = f64::NEG_INFINITY;
        for value in values {
            if value.is_finite() {
                min = min.min(*value);
                max = max.max(*value);
            }
        }
        if min.is_finite() && max.is_finite() {
            Ok((min, max))
        } else {
            Err(Error::EmptyColumn(name.to_string()))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Table {
        Table::new()
            .with_float("x", vec![1.0, 2.0, 3.0])
            .unwrap()
            .with_text("g", vec!["a".into(), "b".into(), "a".into()])
            .unwrap()
    }

    #[test]
    fn lengths_are_enforced() {
        let err = Table::new()
            .with_float("x", vec![1.0, 2.0])
            .unwrap()
            .with_text("g", vec!["a".into()])
            .unwrap_err();
        assert!(matches!(
            err,
            Error::LengthMismatch {
                expected: 2,
                found: 1
            }
        ));
    }

    #[test]
    fn duplicate_columns_are_rejected() {
        let err = Table::new()
            .with_float("x", vec![1.0])
            .unwrap()
            .with_float("x", vec![2.0])
            .unwrap_err();
        assert!(matches!(err, Error::DuplicateColumn(_)));
    }

    #[test]
    fn slice_clamps() {
        let table = sample();
        let sliced = table.slice(1, 99).unwrap();
        assert_eq!(sliced.len(), 2);
        assert_eq!(sliced.float("x").unwrap(), &[2.0, 3.0]);
        assert_eq!(table.slice(5, 9).unwrap().len(), 0);
    }

    #[test]
    fn filter_by_text() {
        let filtered = sample().filter_eq("g", "a").unwrap();
        assert_eq!(filtered.len(), 2);
        assert_eq!(filtered.float("x").unwrap(), &[1.0, 3.0]);
    }

    #[test]
    fn filter_by_number() {
        let filtered = sample().filter_eq("x", "2").unwrap();
        assert_eq!(filtered.len(), 1);
        assert_eq!(filtered.text("g").unwrap(), &["b".to_string()]);
    }

    #[test]
    fn unique_preserves_order() {
        assert_eq!(sample().unique("g").unwrap(), vec!["a", "b"]);
    }

    #[test]
    fn extent_ignores_nan() {
        let table = Table::new()
            .with_float("x", vec![f64::NAN, 1.0, 5.0])
            .unwrap();
        assert_eq!(table.extent("x").unwrap(), (1.0, 5.0));
    }

    #[test]
    fn extent_of_empty_column_errors() {
        let table = Table::new().with_float("x", vec![]).unwrap();
        assert!(matches!(table.extent("x"), Err(Error::EmptyColumn(_))));
    }

    #[test]
    fn wrong_type_errors() {
        let table = sample();
        assert!(matches!(table.float("g"), Err(Error::ColumnType { .. })));
        assert!(matches!(table.text("x"), Err(Error::ColumnType { .. })));
    }

    #[test]
    fn group_sum_aggregates_in_first_seen_order() {
        let table = Table::new()
            .with_text("g", vec!["b".into(), "a".into(), "b".into()])
            .unwrap()
            .with_float("x", vec![1.0, 2.0, 3.0])
            .unwrap();
        let grouped = table.group_sum("g", "x").unwrap();
        assert_eq!(grouped.len(), 2);
        assert_eq!(
            grouped.text("g").unwrap(),
            &["b".to_string(), "a".to_string()]
        );
        assert_eq!(grouped.float("x").unwrap(), &[4.0, 2.0]);
    }

    #[test]
    fn group_sum_on_missing_column_errors() {
        assert!(sample().group_sum("nope", "x").is_err());
    }
}
