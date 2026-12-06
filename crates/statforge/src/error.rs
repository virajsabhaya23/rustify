//! Error type shared by every `statforge` API.

use std::fmt;

/// Result alias used throughout the crate.
pub type Result<T> = std::result::Result<T, Error>;

/// Everything that can go wrong in `statforge`.
///
/// Errors are returned, never panicked: a malformed formula, a missing column,
/// collinear predictors and non-finite data are all recoverable conditions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// A column named in the formula does not exist in the data frame.
    UnknownColumn(String),
    /// Two columns with the same name were pushed into a data frame.
    DuplicateColumn(String),
    /// A column is not numeric where a numeric column is required.
    NonNumericColumn(String),
    /// Columns of a data frame (or weights) do not share one length.
    LengthMismatch {
        /// Length the frame already had.
        expected: usize,
        /// Length of the offending input.
        found: usize,
    },
    /// The data frame has no rows or no columns.
    EmptyDataFrame,
    /// A numeric column contains `NaN` or an infinity.
    NonFinite {
        /// Column name.
        column: String,
        /// Zero-based row index.
        row: usize,
    },
    /// The formula could not be parsed.
    Formula(String),
    /// A formula term needs more observations than were supplied.
    NotEnoughObservations {
        /// Number of rows.
        n: usize,
        /// Number of design-matrix columns.
        p: usize,
    },
    /// The design matrix is rank deficient.
    Collinear {
        /// The column that became (near) linearly dependent.
        column: String,
    },
    /// A value is outside the domain of the requested model or transform.
    InvalidValue(String),
    /// CSV input is malformed.
    Csv(String),
    /// An iterative fit did not converge.
    Convergence {
        /// Iterations performed before giving up.
        iterations: usize,
    },
    /// A model comparison is invalid (not nested, different sample size, ...).
    ModelComparison(String),
    /// A requested name is not a coefficient of the fitted model.
    UnknownCoefficient(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownColumn(name) => write!(f, "unknown column `{name}`"),
            Self::DuplicateColumn(name) => write!(f, "duplicate column `{name}`"),
            Self::NonNumericColumn(name) => {
                write!(
                    f,
                    "column `{name}` is categorical, a numeric column is required"
                )
            }
            Self::LengthMismatch { expected, found } => {
                write!(f, "length mismatch: expected {expected}, found {found}")
            }
            Self::EmptyDataFrame => write!(f, "the data frame is empty"),
            Self::NonFinite { column, row } => {
                write!(f, "non-finite value in column `{column}` at row {row}")
            }
            Self::Formula(msg) => write!(f, "formula error: {msg}"),
            Self::NotEnoughObservations { n, p } => write!(
                f,
                "not enough observations: {n} rows for {p} coefficients (need n > p)"
            ),
            Self::Collinear { column } => {
                write!(f, "design matrix is rank deficient near column `{column}`")
            }
            Self::InvalidValue(msg) => write!(f, "invalid value: {msg}"),
            Self::Csv(msg) => write!(f, "csv error: {msg}"),
            Self::Convergence { iterations } => {
                write!(f, "fit did not converge after {iterations} iterations")
            }
            Self::ModelComparison(msg) => write!(f, "cannot compare models: {msg}"),
            Self::UnknownCoefficient(name) => {
                write!(f, "`{name}` is not a coefficient of this model")
            }
        }
    }
}

impl std::error::Error for Error {}

#[cfg(test)]
mod tests {
    use super::Error;

    #[test]
    fn display_mentions_the_offending_name() {
        assert_eq!(
            Error::UnknownColumn("price".into()).to_string(),
            "unknown column `price`"
        );
        assert!(
            Error::NotEnoughObservations { n: 2, p: 3 }
                .to_string()
                .contains("not enough observations")
        );
    }

    #[test]
    fn error_is_a_std_error() {
        fn assert_error<E: std::error::Error>(_: &E) {}
        assert_error(&Error::EmptyDataFrame);
    }
}
