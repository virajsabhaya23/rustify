//! Dense linear-algebra helpers with explicit singularity handling.
//!
//! Thin wrappers over `nalgebra` that validate shapes and never panic:
//!
//! ```
//! use numforge::linalg::{DMatrix, DVector, solve};
//!
//! let a = DMatrix::from_row_slice(2, 2, &[2.0, 1.0, 1.0, 3.0]);
//! let b = DVector::from_row_slice(&[3.0, 5.0]);
//! let x = solve(&a, &b)?;
//! assert!((x[0] - 0.8).abs() < 1e-15 && (x[1] - 1.4).abs() < 1e-15);
//! # Ok::<(), numforge::Error>(())
//! ```

pub use nalgebra::{DMatrix, DVector};

use crate::{Error, Result};

fn check_square(a: &DMatrix<f64>, what: &'static str) -> Result<()> {
    if a.nrows() == 0 || a.ncols() == 0 {
        return Err(Error::EmptyInput { what });
    }
    if a.nrows() != a.ncols() {
        return Err(Error::Dimension {
            what: "matrix must be square",
        });
    }
    if a.iter().any(|v| !v.is_finite()) {
        return Err(Error::NonFinite { what });
    }
    Ok(())
}

fn check_rhs(b: &DVector<f64>, n: usize) -> Result<()> {
    if b.len() != n {
        return Err(Error::LengthMismatch {
            a: "matrix rows",
            b: "right-hand side",
        });
    }
    if b.iter().any(|v| !v.is_finite()) {
        return Err(Error::NonFinite { what: "b" });
    }
    Ok(())
}

/// Solve `A x = b` with LU decomposition.
///
/// # Errors
///
/// [`Error::Singular`] when the matrix is numerically singular,
/// [`Error::Dimension`] for a non-square matrix, [`Error::NonFinite`] for
/// non-finite entries.
pub fn solve(a: &DMatrix<f64>, b: &DVector<f64>) -> Result<DVector<f64>> {
    check_square(a, "a")?;
    check_rhs(b, a.nrows())?;
    a.clone().lu().solve(b).ok_or(Error::Singular)
}

/// Least-squares solution via SVD (minimum-norm solution for rank-deficient
/// systems, with singular values below `1e-12 · σ_max` truncated).
///
/// # Errors
///
/// [`Error::EmptyInput`] for an empty matrix, [`Error::LengthMismatch`] for a
/// mismatched right-hand side, [`Error::NonFinite`] for non-finite entries.
pub fn lstsq(a: &DMatrix<f64>, b: &DVector<f64>) -> Result<DVector<f64>> {
    if a.nrows() == 0 || a.ncols() == 0 {
        return Err(Error::EmptyInput { what: "a" });
    }
    check_rhs(b, a.nrows())?;
    if a.iter().any(|v| !v.is_finite()) {
        return Err(Error::NonFinite { what: "a" });
    }
    let svd = a.clone().svd(true, true);
    svd.solve(b, 1e-12).map_err(|_| Error::Dimension {
        what: "SVD solve failed",
    })
}

/// Cholesky factor `L` with `A = L Lᵀ`, for symmetric positive-definite `A`.
///
/// # Errors
///
/// [`Error::Domain`] when the matrix is not positive definite.
pub fn cholesky(a: &DMatrix<f64>) -> Result<DMatrix<f64>> {
    check_square(a, "a")?;
    a.clone().cholesky().map(|c| c.l()).ok_or(Error::Domain {
        what: "cholesky (matrix not positive definite)",
        value: f64::NAN,
    })
}

/// Householder QR factorisation `A = Q R`.
///
/// Returns `(Q, R)` exactly as `nalgebra` produces them; `Q.ncols()` equals
/// `R.nrows()` so `Q * R` reconstructs `A`.
///
/// # Errors
///
/// [`Error::EmptyInput`] or [`Error::NonFinite`].
pub fn qr(a: &DMatrix<f64>) -> Result<(DMatrix<f64>, DMatrix<f64>)> {
    if a.nrows() == 0 || a.ncols() == 0 {
        return Err(Error::EmptyInput { what: "a" });
    }
    if a.iter().any(|v| !v.is_finite()) {
        return Err(Error::NonFinite { what: "a" });
    }
    let qr = a.clone().qr();
    Ok((qr.q(), qr.r()))
}

/// 2-norm condition number `σ_max / σ_min`.
///
/// # Errors
///
/// [`Error::Singular`] when `σ_min` is zero, plus the usual shape validation.
pub fn cond(a: &DMatrix<f64>) -> Result<f64> {
    if a.nrows() == 0 || a.ncols() == 0 {
        return Err(Error::EmptyInput { what: "a" });
    }
    if a.iter().any(|v| !v.is_finite()) {
        return Err(Error::NonFinite { what: "a" });
    }
    let svd = a.clone().svd(false, false);
    let mut max = 0.0f64;
    let mut min = f64::INFINITY;
    for &s in svd.singular_values.iter() {
        max = max.max(s);
        min = min.min(s);
    }
    if min == 0.0 || !min.is_finite() {
        return Err(Error::Singular);
    }
    Ok(max / min)
}

/// Matrix inverse.
///
/// # Errors
///
/// [`Error::Singular`] when the matrix cannot be inverted.
pub fn inv(a: &DMatrix<f64>) -> Result<DMatrix<f64>> {
    check_square(a, "a")?;
    a.clone().try_inverse().ok_or(Error::Singular)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn solve_known_system() {
        let a = DMatrix::from_row_slice(3, 3, &[3.0, 1.0, 0.0, 1.0, 2.0, 1.0, 0.0, 1.0, 3.0]);
        let b = DVector::from_row_slice(&[1.0, 2.0, 3.0]);
        let x = solve(&a, &b).unwrap();
        let residual = &a * &x - &b;
        assert!(residual.norm() < 1e-12);
    }

    #[test]
    fn singular_matrix_is_reported() {
        let a = DMatrix::from_row_slice(2, 2, &[1.0, 2.0, 2.0, 4.0]);
        let b = DVector::from_row_slice(&[1.0, 2.0]);
        assert!(solve(&a, &b).is_err());
        assert_eq!(inv(&a), Err(Error::Singular));
        assert_eq!(cond(&a), Err(Error::Singular));
    }

    #[test]
    fn lstsq_fits_a_line() {
        // y = 2 + 3x with exact data: the least-squares fit is exact.
        let a = DMatrix::from_row_slice(4, 2, &[1.0, 0.0, 1.0, 1.0, 1.0, 2.0, 1.0, 3.0]);
        let b = DVector::from_row_slice(&[2.0, 5.0, 8.0, 11.0]);
        let x = lstsq(&a, &b).unwrap();
        assert!((x[0] - 2.0).abs() < 1e-12);
        assert!((x[1] - 3.0).abs() < 1e-12);
    }

    #[test]
    fn cholesky_reconstructs() {
        let a = DMatrix::from_row_slice(2, 2, &[4.0, 2.0, 2.0, 3.0]);
        let l = cholesky(&a).unwrap();
        assert!((&l * l.transpose() - &a).norm() < 1e-12);
        let indefinite = DMatrix::from_row_slice(2, 2, &[1.0, 2.0, 2.0, 1.0]);
        assert!(cholesky(&indefinite).is_err());
    }

    #[test]
    fn qr_reconstructs() {
        let a = DMatrix::from_row_slice(3, 2, &[1.0, 2.0, 3.0, 4.0, 5.0, 7.0]);
        let (q, r) = qr(&a).unwrap();
        let rebuilt = q * r;
        assert!((rebuilt - a).norm() < 1e-12);
    }

    #[test]
    fn condition_number_of_identity_is_one() {
        let a = DMatrix::identity(4, 4);
        assert!((cond(&a).unwrap() - 1.0).abs() < 1e-14);
    }

    #[test]
    fn shape_errors() {
        let a = DMatrix::from_row_slice(2, 3, &[1.0, 0.0, 0.0, 0.0, 1.0, 0.0]);
        let b = DVector::from_row_slice(&[1.0, 2.0]);
        assert!(solve(&a, &b).is_err());
        let empty = DMatrix::zeros(0, 0);
        assert!(solve(&empty, &DVector::zeros(0)).is_err());
    }
}
