//! A small, deterministic data frame: named numeric and categorical columns.
//!
//! `statforge` deliberately ships its own frame instead of depending on a
//! data-frame crate. The requirements are narrow (columnar `f64`, categorical
//! levels with a *deterministic* order, CSV in) and the dependency-free version
//! keeps the crate usable from WASM and from a `PyO3` extension without pulling
//! in an Arrow stack.

use std::collections::BTreeSet;

use crate::error::{Error, Result};

/// One column of a [`DataFrame`].
#[derive(Debug, Clone, PartialEq)]
pub enum Column {
    /// Numeric data. May contain `NaN`, which models reject explicitly.
    Numeric(Vec<f64>),
    /// String data, used for categorical predictors.
    Categorical(Vec<String>),
}

impl Column {
    /// Number of values in the column.
    #[must_use]
    pub fn len(&self) -> usize {
        match self {
            Self::Numeric(v) => v.len(),
            Self::Categorical(v) => v.len(),
        }
    }

    /// True when the column has no values.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Borrow the values as `f64` when this is a numeric column.
    #[must_use]
    pub fn as_numeric(&self) -> Option<&[f64]> {
        match self {
            Self::Numeric(v) => Some(v),
            Self::Categorical(_) => None,
        }
    }

    /// Borrow the values as strings when this is a categorical column.
    #[must_use]
    pub fn as_categorical(&self) -> Option<&[String]> {
        match self {
            Self::Categorical(v) => Some(v),
            Self::Numeric(_) => None,
        }
    }

    /// Whether the column is numeric.
    #[must_use]
    pub fn is_numeric(&self) -> bool {
        matches!(self, Self::Numeric(_))
    }
}

impl From<Vec<f64>> for Column {
    fn from(v: Vec<f64>) -> Self {
        Self::Numeric(v)
    }
}

impl From<Vec<String>> for Column {
    fn from(v: Vec<String>) -> Self {
        Self::Categorical(v)
    }
}

/// An ordered collection of equal-length named columns.
///
/// Column order is preserved and never silently re-sorted, so coefficient tables
/// are reproducible across runs and platforms.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DataFrame {
    names: Vec<String>,
    columns: Vec<Column>,
}

impl DataFrame {
    /// Create an empty frame.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Build a frame from `(name, column)` pairs.
    ///
    /// # Errors
    ///
    /// Returns [`Error::EmptyDataFrame`] when `columns` is empty,
    /// [`Error::DuplicateColumn`] for repeated names and
    /// [`Error::LengthMismatch`] when columns differ in length.
    pub fn from_columns(columns: Vec<(&str, Column)>) -> Result<Self> {
        let mut frame = Self::new();
        for (name, column) in columns {
            frame.push_column(name, column)?;
        }
        if frame.names.is_empty() {
            return Err(Error::EmptyDataFrame);
        }
        Ok(frame)
    }

    /// Append a column, checking name uniqueness and length agreement.
    ///
    /// # Errors
    ///
    /// See [`DataFrame::from_columns`].
    pub fn push_column(&mut self, name: &str, column: Column) -> Result<()> {
        if name.trim().is_empty() {
            return Err(Error::InvalidValue("column name is empty".into()));
        }
        if self.names.iter().any(|n| n == name) {
            return Err(Error::DuplicateColumn(name.to_string()));
        }
        if let Some(first) = self.columns.first() {
            if first.len() != column.len() {
                return Err(Error::LengthMismatch {
                    expected: first.len(),
                    found: column.len(),
                });
            }
        }
        if column.is_empty() {
            return Err(Error::EmptyDataFrame);
        }
        self.names.push(name.to_string());
        self.columns.push(column);
        Ok(())
    }

    /// Parse a CSV document with a header row.
    ///
    /// Quoted fields are supported, including embedded commas and doubled quotes
    /// (`""`). A column is numeric when every non-empty field parses as `f64`;
    /// empty numeric fields become `NaN` and are rejected later by the model
    /// builder with the exact column and row. Categorical values are trimmed.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Csv`] for malformed input (unterminated quote, ragged
    /// rows, missing header).
    pub fn from_csv_str(csv: &str) -> Result<Self> {
        let records = parse_csv(csv)?;
        let mut records = records.into_iter();
        let header = records
            .next()
            .ok_or_else(|| Error::Csv("missing header".into()))?;
        if header.is_empty() {
            return Err(Error::Csv("missing header".into()));
        }
        for (i, name) in header.iter().enumerate() {
            if name.trim().is_empty() {
                return Err(Error::Csv(format!("empty column name at position {i}")));
            }
        }

        let width = header.len();
        let mut rows: Vec<Vec<String>> = Vec::new();
        for (line, record) in records.enumerate() {
            if record.len() != width {
                return Err(Error::Csv(format!(
                    "row {} has {} fields, expected {width}",
                    line + 1,
                    record.len()
                )));
            }
            rows.push(record);
        }
        if rows.is_empty() {
            return Err(Error::Csv("no data rows".into()));
        }

        let mut frame = Self::new();
        for (j, name) in header.iter().enumerate() {
            let values: Vec<&str> = rows.iter().map(|r| r[j].trim()).collect();
            let numeric = values
                .iter()
                .all(|v| v.is_empty() || v.parse::<f64>().is_ok());
            let column = if numeric {
                Column::Numeric(
                    values
                        .iter()
                        .map(|v| {
                            if v.is_empty() {
                                f64::NAN
                            } else {
                                // Validated by the `numeric` check above.
                                v.parse::<f64>().unwrap_or(f64::NAN)
                            }
                        })
                        .collect(),
                )
            } else {
                Column::Categorical(values.iter().map(|v| (*v).to_string()).collect())
            };
            frame.push_column(name.trim(), column)?;
        }
        Ok(frame)
    }

    /// Column names, in insertion order.
    #[must_use]
    pub fn names(&self) -> &[String] {
        &self.names
    }

    /// Number of rows.
    #[must_use]
    pub fn nrows(&self) -> usize {
        self.columns.first().map_or(0, Column::len)
    }

    /// Number of columns.
    #[must_use]
    pub fn ncols(&self) -> usize {
        self.columns.len()
    }

    /// True when the frame has no columns.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.columns.is_empty()
    }

    /// Borrow a column by name.
    ///
    /// # Errors
    ///
    /// Returns [`Error::UnknownColumn`] when no such column exists.
    pub fn column(&self, name: &str) -> Result<&Column> {
        let index = self
            .names
            .iter()
            .position(|n| n == name)
            .ok_or_else(|| Error::UnknownColumn(name.to_string()))?;
        Ok(&self.columns[index])
    }

    /// Borrow a numeric column.
    ///
    /// # Errors
    ///
    /// [`Error::UnknownColumn`] or [`Error::NonNumericColumn`].
    pub fn numeric(&self, name: &str) -> Result<&[f64]> {
        let column = self.column(name)?;
        column
            .as_numeric()
            .ok_or_else(|| Error::NonNumericColumn(name.to_string()))
    }

    /// Borrow a categorical column.
    ///
    /// # Errors
    ///
    /// [`Error::UnknownColumn`] or [`Error::NonNumericColumn`] when the column
    /// holds numbers.
    pub fn categorical(&self, name: &str) -> Result<&[String]> {
        let column = self.column(name)?;
        column.as_categorical().ok_or_else(|| {
            Error::InvalidValue(format!("column `{name}` is numeric, expected categorical"))
        })
    }

    /// Sorted, de-duplicated levels of a categorical column.
    ///
    /// Sorting (rather than order of appearance) is what makes the design matrix
    /// and therefore every summary reproducible.
    ///
    /// # Errors
    ///
    /// [`Error::UnknownColumn`] when the column is missing.
    pub fn levels(&self, name: &str) -> Result<Vec<String>> {
        let values = self.categorical(name)?;
        let set: BTreeSet<&str> = values.iter().map(String::as_str).collect();
        Ok(set.into_iter().map(str::to_string).collect())
    }

    /// A new frame with the requested columns, in the requested order.
    ///
    /// # Errors
    ///
    /// [`Error::UnknownColumn`] for any missing name.
    pub fn select(&self, names: &[&str]) -> Result<Self> {
        let mut frame = Self::new();
        for name in names {
            frame.push_column(name, self.column(name)?.clone())?;
        }
        Ok(frame)
    }
}

/// Split CSV text into records, honouring quotes and doubled quotes.
fn parse_csv(input: &str) -> Result<Vec<Vec<String>>> {
    let mut records: Vec<Vec<String>> = Vec::new();
    let mut record: Vec<String> = Vec::new();
    let mut field = String::new();
    let mut in_quotes = false;
    let mut chars = input.chars().peekable();

    while let Some(c) = chars.next() {
        if in_quotes {
            if c == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    field.push('"');
                } else {
                    in_quotes = false;
                }
            } else {
                field.push(c);
            }
            continue;
        }
        match c {
            '"' => in_quotes = true,
            ',' => record.push(std::mem::take(&mut field)),
            '\r' => {
                if chars.peek() == Some(&'\n') {
                    chars.next();
                }
            }
            '\n' => {
                record.push(std::mem::take(&mut field));
                records.push(std::mem::take(&mut record));
            }
            other => field.push(other),
        }
    }
    if in_quotes {
        return Err(Error::Csv("unterminated quoted field".into()));
    }
    if !field.is_empty() || !record.is_empty() {
        record.push(field);
        records.push(record);
    }
    // Drop a single trailing blank line.
    if records
        .last()
        .is_some_and(|r| r.len() == 1 && r[0].trim().is_empty())
    {
        records.pop();
    }
    Ok(records)
}

#[cfg(test)]
mod tests {
    use super::{Column, DataFrame};

    #[test]
    fn csv_infers_types_and_levels() {
        let csv = "y,x,g\n1,2.5,b\n2,3.5,a\n3,4.5,b\n";
        let df = DataFrame::from_csv_str(csv).unwrap();
        assert_eq!(df.nrows(), 3);
        assert_eq!(df.ncols(), 3);
        assert_eq!(df.numeric("x").unwrap(), &[2.5, 3.5, 4.5]);
        assert_eq!(
            df.levels("g").unwrap(),
            vec!["a".to_string(), "b".to_string()]
        );
    }

    #[test]
    fn csv_handles_quoted_fields() {
        let csv = "name,v\n\"a, b\",1\n\"say \"\"hi\"\"\",2\n";
        let df = DataFrame::from_csv_str(csv).unwrap();
        assert_eq!(
            df.categorical("name").unwrap(),
            &["a, b".to_string(), "say \"hi\"".to_string()]
        );
    }

    #[test]
    fn csv_rejects_ragged_rows() {
        let err = DataFrame::from_csv_str("a,b\n1,2\n3\n").unwrap_err();
        assert!(err.to_string().contains("expected 2"));
    }

    #[test]
    fn duplicate_columns_are_rejected() {
        let mut df = DataFrame::from_columns(vec![("a", Column::Numeric(vec![1.0]))]).unwrap();
        let err = df.push_column("a", Column::Numeric(vec![2.0])).unwrap_err();
        assert!(matches!(err, crate::Error::DuplicateColumn(_)));
    }

    #[test]
    fn select_reorders() {
        let df = DataFrame::from_columns(vec![
            ("a", Column::Numeric(vec![1.0, 2.0])),
            ("b", Column::Numeric(vec![3.0, 4.0])),
        ])
        .unwrap();
        let picked = df.select(&["b", "a"]).unwrap();
        assert_eq!(picked.names(), &["b".to_string(), "a".to_string()]);
    }
}
