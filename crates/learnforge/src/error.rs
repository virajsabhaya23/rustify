//! Error type shared by every `learnforge` API.

use std::fmt;

/// Errors returned by `learnforge`.
///
/// Every fallible public function returns [`Error`] inside [`Result`]; none of
/// them panic on user data.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// Two arrays or tables that must agree in length do not.
    DimensionMismatch {
        /// The length that was required.
        expected: usize,
        /// The length that was supplied.
        found: usize,
    },
    /// A column name was requested that the table does not contain.
    MissingColumn(String),
    /// A table was constructed with the same column name twice.
    DuplicateColumn(String),
    /// An operation needs at least one row or one column and got none.
    EmptyData,
    /// A column has a different length from the others.
    Ragged {
        /// Index of the offending column.
        column: usize,
        /// Length shared by the preceding columns.
        expected: usize,
        /// Length of the offending column.
        found: usize,
    },
    /// CSV input could not be parsed.
    Csv(String),
    /// A feature value is `NaN` or infinite where a finite number is required.
    NonFinite {
        /// Name of the offending column.
        column: String,
    },
    /// A hyper-parameter is outside its valid range.
    InvalidParameter(String),
    /// `transform` or `predict` was called before `fit`.
    NotFitted,
    /// An iterative optimiser did not converge within its iteration budget.
    Convergence(String),
    /// A classifier was fitted on a target with too few distinct classes.
    NotEnoughClasses {
        /// Number of classes that were found.
        found: usize,
    },
    /// A class label is outside `0..n_classes`.
    InvalidLabel(usize),
    /// A feature combination is not supported by this estimator.
    Unsupported(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DimensionMismatch { expected, found } => {
                write!(f, "dimension mismatch: expected {expected}, found {found}")
            }
            Self::MissingColumn(name) => write!(f, "missing column: {name:?}"),
            Self::DuplicateColumn(name) => write!(f, "duplicate column: {name:?}"),
            Self::EmptyData => write!(
                f,
                "empty data: at least one row and one column are required"
            ),
            Self::Ragged {
                column,
                expected,
                found,
            } => write!(
                f,
                "ragged column {column}: expected {expected} values, found {found}"
            ),
            Self::Csv(message) => write!(f, "csv error: {message}"),
            Self::NonFinite { column } => {
                write!(f, "column {column:?} contains NaN or infinite values")
            }
            Self::InvalidParameter(message) => write!(f, "invalid parameter: {message}"),
            Self::NotFitted => write!(f, "estimator is not fitted"),
            Self::Convergence(message) => write!(f, "convergence failure: {message}"),
            Self::NotEnoughClasses { found } => {
                write!(f, "at least 2 classes are required, found {found}")
            }
            Self::InvalidLabel(label) => write!(f, "label {label} is outside 0..n_classes"),
            Self::Unsupported(message) => write!(f, "unsupported: {message}"),
        }
    }
}

impl std::error::Error for Error {}

/// Convenience alias used throughout the crate.
pub type Result<T> = std::result::Result<T, Error>;
