//! Dense linear-algebra helpers with explicit singularity handling.
//!
//! `solve`, `lstsq`, `qr`, `cond` and `inv` wrap `nalgebra` and validate
//! shapes. [`Cholesky`] is a hand-written factor with a reusable buffer, so an
//! iterative solver can refactor without allocating. Nothing panics:
//!
//! ```
//! use numforge::linalg::{Cholesky, DMatrix, DVector, solve};
//!
//! let a = DMatrix::from_row_slice(2, 2, &[2.0, 1.0, 1.0, 3.0]);
//! let b = DVector::from_row_slice(&[3.0, 5.0]);
//! let x = solve(&a, &b)?;
//! assert!((x[0] - 0.8).abs() < 1e-15 && (x[1] - 1.4).abs() < 1e-15);
//! let factor = Cholesky::new(&a)?;
//! assert!((factor.solve(&b)? - x).norm() < 1e-15);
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

/// Cholesky factorisation `A = L Lᵀ` with a buffer that can be reused.
///
/// `L` is stored as its row-major lower triangle in one `Vec`. [`Cholesky::refactor`]
/// overwrites that buffer, so a solver that factors one matrix per iteration
/// allocates once for the whole solve. Only a symmetric positive-definite `A`
/// has a factor; a pivot that is not finite or falls below `1e-14` times the
/// largest diagonal entry is reported as an error.
///
/// ```
/// use numforge::linalg::{Cholesky, DMatrix, DVector};
///
/// let a = DMatrix::from_row_slice(2, 2, &[4.0, 2.0, 2.0, 3.0]);
/// let b = DVector::from_row_slice(&[1.0, 2.0]);
/// let factor = Cholesky::new(&a)?;
/// assert!((factor.solve(&b)? - DVector::from_row_slice(&[-0.125, 0.75])).norm() < 1e-15);
/// # Ok::<(), numforge::Error>(())
/// ```
#[derive(Clone, Debug)]
pub struct Cholesky {
    // Row-major `n × n`; only the lower triangle is meaningful.
    lower: Vec<f64>,
    // Zero until a factorisation succeeds, so a failed refactor is not used.
    n: usize,
}

impl Cholesky {
    /// Factor the symmetric positive-definite matrix `a`.
    ///
    /// The lower triangle of `a` is read, and a non-finite entry anywhere in
    /// `a` is rejected.
    ///
    /// # Errors
    ///
    /// [`Error::EmptyInput`] for an empty matrix, [`Error::Dimension`] for a
    /// non-square matrix or an overflowing dimension, [`Error::NonFinite`] for
    /// non-finite entries, and [`Error::Domain`] when `a` is not positive
    /// definite.
    pub fn new(a: &DMatrix<f64>) -> Result<Self> {
        check_square(a, "a")?;
        let n = a.nrows();
        let size = n.checked_mul(n).ok_or(Error::Dimension {
            what: "cholesky dimension overflows usize",
        })?;
        let mut factor = Self {
            lower: vec![0.0; size],
            n: 0,
        };
        for j in 0..n {
            for i in j..n {
                factor.lower[i * n + j] = a[(i, j)];
            }
        }
        factor_lower(&mut factor.lower, n)?;
        factor.n = n;
        Ok(factor)
    }

    /// Factor a symmetric matrix supplied as its row-major lower triangle.
    ///
    /// Entry `(i, j)` of the triangle is `triangle[i * n + j]`; only `j <= i`
    /// is read, so the upper triangle may hold anything. `triangle` has
    /// `n * n` entries. Use this instead of [`Cholesky::new`] when the caller
    /// already holds the packed cross-product of a normal-equations solve.
    ///
    /// # Errors
    ///
    /// As [`Cholesky::new`], plus [`Error::LengthMismatch`] when `triangle`
    /// does not have `n * n` entries.
    pub fn from_lower(triangle: &[f64], n: usize) -> Result<Self> {
        let mut factor = Self {
            lower: Vec::new(),
            n: 0,
        };
        factor.refactor(triangle, n)?;
        Ok(factor)
    }

    /// Allocate a factor buffer for `n × n` matrices without factorising one.
    ///
    /// [`Cholesky::refactor`] fills it. Until a refactor succeeds, the factor
    /// methods return [`Error::EmptyInput`].
    ///
    /// # Errors
    ///
    /// [`Error::Dimension`] when `n * n` does not fit in `usize`.
    pub fn workspace(n: usize) -> Result<Self> {
        let size = n.checked_mul(n).ok_or(Error::Dimension {
            what: "cholesky dimension overflows usize",
        })?;
        Ok(Self {
            lower: vec![0.0; size],
            n: 0,
        })
    }

    /// Factor a new matrix into the existing buffer.
    ///
    /// Reusing a factor of the same size allocates nothing. Entry `(i, j)` of
    /// `triangle` is `triangle[i * n + j]`; only `j <= i` is read. A failed
    /// refactor leaves the factor empty, so a caller that ignores the error
    /// cannot solve with the partial result.
    ///
    /// # Errors
    ///
    /// As [`Cholesky::from_lower`].
    pub fn refactor(&mut self, triangle: &[f64], n: usize) -> Result<()> {
        self.n = 0;
        if n == 0 {
            return Err(Error::EmptyInput { what: "cholesky" });
        }
        let size = n.checked_mul(n).ok_or(Error::Dimension {
            what: "cholesky dimension overflows usize",
        })?;
        if triangle.len() != size {
            return Err(Error::LengthMismatch {
                a: "lower triangle",
                b: "n * n",
            });
        }
        self.lower.resize(size, 0.0);
        for j in 0..n {
            for i in j..n {
                let value = triangle[i * n + j];
                if !value.is_finite() {
                    return Err(Error::NonFinite { what: "cholesky" });
                }
                self.lower[i * n + j] = value;
            }
        }
        factor_lower(&mut self.lower, n)?;
        self.n = n;
        Ok(())
    }

    /// Dimension of the factored matrix, or zero when no factor is held.
    #[must_use]
    pub fn n(&self) -> usize {
        self.n
    }

    /// The factor `L` as its row-major lower triangle, empty when no factor is
    /// held.
    #[must_use]
    pub fn lower(&self) -> &[f64] {
        if self.n == 0 { &[] } else { &self.lower }
    }

    /// Solve `A x = b` into `out`, reusing the caller's buffer.
    ///
    /// The factor is applied as `L y = b` then `Lᵀ x = y`; both passes write
    /// into `out`, so no temporary is allocated.
    ///
    /// # Errors
    ///
    /// [`Error::EmptyInput`] when no factor is held, [`Error::LengthMismatch`]
    /// for a right-hand side or output of the wrong length, and
    /// [`Error::NonFinite`] for a non-finite right-hand side.
    pub fn solve_into(&self, rhs: &[f64], out: &mut [f64]) -> Result<()> {
        let n = self.n;
        if n == 0 {
            return Err(Error::EmptyInput { what: "cholesky" });
        }
        if rhs.len() != n {
            return Err(Error::LengthMismatch {
                a: "cholesky dimension",
                b: "right-hand side",
            });
        }
        if out.len() != n {
            return Err(Error::LengthMismatch {
                a: "cholesky dimension",
                b: "solution",
            });
        }
        if rhs.iter().any(|v| !v.is_finite()) {
            return Err(Error::NonFinite { what: "b" });
        }
        let lower = &self.lower;
        for i in 0..n {
            let mut value = rhs[i];
            for k in 0..i {
                value -= lower[i * n + k] * out[k];
            }
            out[i] = value / lower[i * n + i];
        }
        for i in (0..n).rev() {
            let mut value = out[i];
            for k in (i + 1)..n {
                value -= lower[k * n + i] * out[k];
            }
            out[i] = value / lower[i * n + i];
        }
        Ok(())
    }

    /// Solve `A x = b` with the factor.
    ///
    /// # Errors
    ///
    /// As [`Cholesky::solve_into`].
    pub fn solve(&self, rhs: &DVector<f64>) -> Result<DVector<f64>> {
        let mut out = DVector::zeros(self.n);
        self.solve_into(rhs.as_slice(), out.as_mut_slice())?;
        Ok(out)
    }

    /// `L⁻¹` for `A = L Lᵀ`, by forward substitution on each unit column.
    ///
    /// # Errors
    ///
    /// [`Error::EmptyInput`] when no factor is held, or [`Error::Domain`] if
    /// the factor's diagonal is not positive and finite.
    pub fn inverse_lower(&self) -> Result<DMatrix<f64>> {
        let n = self.n;
        if n == 0 {
            return Err(Error::EmptyInput { what: "cholesky" });
        }
        let lower = &self.lower;
        for j in 0..n {
            let diagonal = lower[j * n + j];
            if !diagonal.is_finite() || diagonal <= 0.0 {
                return Err(Error::Domain {
                    what: "cholesky inverse",
                    value: diagonal,
                });
            }
        }
        let mut inverse = DMatrix::<f64>::zeros(n, n);
        for column in 0..n {
            inverse[(column, column)] = 1.0 / lower[column * n + column];
            for i in (column + 1)..n {
                let mut value = 0.0;
                for k in column..i {
                    value += lower[i * n + k] * inverse[(k, column)];
                }
                inverse[(i, column)] = -value / lower[i * n + i];
            }
        }
        Ok(inverse)
    }
}

/// Factor `lower` in place, with the pivot floor relative to the largest
/// diagonal entry.
fn factor_lower(lower: &mut [f64], n: usize) -> Result<()> {
    let mut scale = 0.0_f64;
    for j in 0..n {
        let diagonal = lower[j * n + j];
        if !diagonal.is_finite() {
            return Err(Error::NonFinite { what: "cholesky" });
        }
        scale = scale.max(diagonal.abs());
    }
    let floor = 1e-14 * scale;
    for j in 0..n {
        let mut pivot = lower[j * n + j];
        for k in 0..j {
            pivot -= lower[j * n + k] * lower[j * n + k];
        }
        if !pivot.is_finite() || pivot <= floor {
            return Err(Error::Domain {
                what: "cholesky (matrix not positive definite)",
                value: pivot,
            });
        }
        let diagonal = pivot.sqrt();
        lower[j * n + j] = diagonal;
        for i in (j + 1)..n {
            let mut value = lower[i * n + j];
            for k in 0..j {
                value -= lower[i * n + k] * lower[j * n + k];
            }
            lower[i * n + j] = value / diagonal;
        }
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
/// The lower triangle of `a` is read. A pivot below `1e-14` times the largest
/// diagonal entry is treated as not positive definite, so a matrix whose
/// diagonal spans more than about 14 orders of magnitude is rejected even when
/// it is positive definite in exact arithmetic. For the reusable factor behind
/// this function, see [`Cholesky`].
///
/// # Errors
///
/// [`Error::Domain`] when the matrix is not positive definite to that floor.
pub fn cholesky(a: &DMatrix<f64>) -> Result<DMatrix<f64>> {
    let factor = Cholesky::new(a)?;
    let n = factor.n();
    let lower = factor.lower();
    let mut l = DMatrix::<f64>::zeros(n, n);
    for j in 0..n {
        for i in j..n {
            l[(i, j)] = lower[i * n + j];
        }
    }
    Ok(l)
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

    /// Pack the lower triangle of a symmetric matrix the way `Cholesky` reads
    /// it.
    fn lower_triangle(a: &DMatrix<f64>) -> Vec<f64> {
        let n = a.nrows();
        let mut packed = vec![0.0; n * n];
        for j in 0..n {
            for i in j..n {
                packed[i * n + j] = a[(i, j)];
            }
        }
        packed
    }

    #[test]
    fn cholesky_factor_solves_and_inverts() {
        let a = DMatrix::from_row_slice(3, 3, &[4.0, 1.0, 0.0, 1.0, 3.0, 1.0, 0.0, 1.0, 2.0]);
        let factor = Cholesky::new(&a).unwrap();
        let l = cholesky(&a).unwrap();
        assert!((&l * l.transpose() - &a).norm() < 1e-12);
        let b = DVector::from_row_slice(&[1.0, 2.0, 3.0]);
        let x = factor.solve(&b).unwrap();
        assert!((&a * &x - &b).norm() < 1e-12);
        let inverse = factor.inverse_lower().unwrap();
        assert!((&inverse * l - DMatrix::identity(3, 3)).norm() < 1e-12);
    }

    #[test]
    fn cholesky_refactor_reuses_the_factor() {
        let first = DMatrix::from_row_slice(2, 2, &[4.0, 2.0, 2.0, 3.0]);
        let second = DMatrix::from_row_slice(2, 2, &[9.0, 3.0, 3.0, 5.0]);
        let triangle = lower_triangle(&second);
        let mut factor = Cholesky::workspace(2).unwrap();
        assert!(factor.solve(&DVector::zeros(2)).is_err());
        factor.refactor(&triangle, 2).unwrap();
        let fresh = Cholesky::from_lower(&triangle, 2).unwrap();
        assert_eq!(factor.lower(), fresh.lower());
        let b = DVector::from_row_slice(&[1.0, 2.0]);
        assert!((factor.solve(&b).unwrap() - fresh.solve(&b).unwrap()).norm() < 1e-15);
        // Refactoring a different matrix must not read stale entries.
        factor.refactor(&lower_triangle(&first), 2).unwrap();
        assert_eq!(factor.lower(), Cholesky::new(&first).unwrap().lower());
    }

    #[test]
    fn a_failed_refactor_leaves_no_usable_factor() {
        let good = DMatrix::from_row_slice(2, 2, &[4.0, 2.0, 2.0, 3.0]);
        let indefinite = DMatrix::from_row_slice(2, 2, &[1.0, 2.0, 2.0, 1.0]);
        let mut factor = Cholesky::new(&good).unwrap();
        assert!(factor.refactor(&lower_triangle(&indefinite), 2).is_err());
        assert!(factor.solve(&DVector::from_row_slice(&[1.0, 2.0])).is_err());
        assert!(factor.inverse_lower().is_err());
        assert_eq!(factor.lower(), [0.0_f64; 0]);
        factor.refactor(&lower_triangle(&good), 2).unwrap();
        assert!(factor.solve(&DVector::from_row_slice(&[1.0, 2.0])).is_ok());
    }

    #[test]
    fn the_pivot_floor_is_relative_to_the_diagonal_scale() {
        // Each diagonal entry is far below the absolute 1e-14 floor, but the
        // matrix is 1e-20 times the identity and is perfectly conditioned.
        let tiny = DMatrix::from_row_slice(2, 2, &[1e-20, 0.0, 0.0, 1e-20]);
        assert!(Cholesky::new(&tiny).is_ok());
        let accepted = DMatrix::from_row_slice(2, 2, &[1e-13, 0.0, 0.0, 1.0]);
        assert!(Cholesky::new(&accepted).is_ok());
        let rejected = DMatrix::from_row_slice(2, 2, &[1e-15, 0.0, 0.0, 1.0]);
        assert!(Cholesky::new(&rejected).is_err());
    }

    #[test]
    fn cholesky_rejects_bad_input_without_panicking() {
        let indefinite = DMatrix::from_row_slice(2, 2, &[1.0, 2.0, 2.0, 1.0]);
        assert!(Cholesky::new(&indefinite).is_err());
        assert!(Cholesky::from_lower(&[1.0, 0.0, 0.0], 2).is_err());
        assert!(Cholesky::from_lower(&[], 0).is_err());
        assert!(Cholesky::from_lower(&[], usize::MAX).is_err());
        assert!(Cholesky::workspace(usize::MAX).is_err());
        let nan = DMatrix::from_row_slice(2, 2, &[f64::NAN, 0.0, 0.0, 1.0]);
        assert!(Cholesky::new(&nan).is_err());
        // A non-finite off-diagonal entry must be reported as non-finite, not
        // as a domain error from the pivot that sees it.
        let nan_off = [1.0, 0.0, f64::NAN, 1.0];
        assert_eq!(
            Cholesky::from_lower(&nan_off, 2).unwrap_err(),
            Error::NonFinite { what: "cholesky" }
        );
        let factor = Cholesky::new(&DMatrix::from_row_slice(1, 1, &[4.0])).unwrap();
        assert!(factor.solve(&DVector::zeros(2)).is_err());
        assert!(factor.solve_into(&[1.0], &mut [0.0, 0.0]).is_err());
        assert!(factor.solve_into(&[f64::NAN], &mut [0.0]).is_err());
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
