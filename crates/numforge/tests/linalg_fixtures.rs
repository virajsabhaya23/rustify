#![allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]

//! Reference tests for the reusable Cholesky factor.
//!
//! `tests/golden/linalg.json` comes from `NumPy` 2.5.5, not from `numforge`:
//! `np.linalg.cholesky`, `np.linalg.solve` and `np.linalg.inv` on five
//! symmetric positive-definite matrices, including a scaled Hilbert matrix.
//! `scripts/linalg_reference.py` regenerates and checks the fixture. Each
//! comparison is `tol` relative, or absolute when the reference is below 1.
//!
//! The rows are `[name, n, matrix, rhs, lower, solve, inverse_lower, tol]`,
//! with matrices flattened row-major. Only the lower triangle of the matrix is
//! read by the factor, and only the lower triangle of each expected matrix is
//! compared.

mod common;

use common::{Json, Parser};
use numforge::linalg::{Cholesky, DMatrix, DVector};

const LINALG_JSON: &str = include_str!("golden/linalg.json");

fn numbers(value: &Json) -> Vec<f64> {
    let Json::Arr(items) = value else {
        panic!("expected an array of numbers, got {value:?}");
    };
    items
        .iter()
        .map(|item| {
            let Json::Num(number) = item else {
                panic!("expected a number, got {item:?}");
            };
            *number
        })
        .collect()
}

fn scalar(value: &Json) -> f64 {
    let Json::Num(number) = value else {
        panic!("expected a number, got {value:?}");
    };
    *number
}

fn matrix(flat: &[f64], n: usize) -> DMatrix<f64> {
    assert_eq!(flat.len(), n * n, "matrix is not n × n");
    DMatrix::from_row_slice(n, n, flat)
}

fn compare_matrix(got: &[f64], want: &[f64], n: usize, tol: f64, name: &str, what: &str) {
    assert_eq!(got.len(), n * n, "{name}: {what} has the wrong length");
    assert_eq!(
        want.len(),
        n * n,
        "{name}: reference {what} has the wrong length"
    );
    for i in 0..n {
        for j in 0..=i {
            let index = i * n + j;
            let scale = want[index].abs().max(1.0);
            assert!(
                (got[index] - want[index]).abs() <= tol * scale,
                "{name}: {what} ({i}, {j}) got {}, want {} (tol {tol:.1e})",
                got[index],
                want[index]
            );
        }
    }
}

fn compare_vector(got: &[f64], want: &[f64], tol: f64, name: &str, what: &str) {
    assert_eq!(got.len(), want.len(), "{name}: {what} has the wrong length");
    for (index, (a, b)) in got.iter().zip(want).enumerate() {
        let scale = b.abs().max(1.0);
        assert!(
            (a - b).abs() <= tol * scale,
            "{name}: {what}[{index}] got {a}, want {b} (tol {tol:.1e})"
        );
    }
}

#[test]
fn cholesky_matches_numpy_reference() {
    let Json::Arr(rows) = Parser::new(LINALG_JSON).value() else {
        panic!("linalg fixture root must be an array");
    };
    assert_eq!(rows.len(), 5, "linalg fixture count changed");
    let count = rows.len();
    for row in rows {
        let Json::Arr(items) = row else {
            panic!("linalg fixture row must be an array");
        };
        assert_eq!(
            items.len(),
            8,
            "row needs name, n, matrix, rhs, lower, solve, inverse, tolerance"
        );
        let Json::Str(name) = &items[0] else {
            panic!("row[0] must be a name");
        };
        let n = scalar(&items[1]) as usize;
        let values = numbers(&items[2]);
        let rhs = numbers(&items[3]);
        let expected_lower = numbers(&items[4]);
        let expected_solve = numbers(&items[5]);
        let expected_inverse = numbers(&items[6]);
        let tol = scalar(&items[7]);
        assert_eq!(rhs.len(), n, "{name}: right-hand side has the wrong length");

        let a = matrix(&values, n);
        let factor = Cholesky::new(&a).unwrap_or_else(|error| panic!("{name}: {error}"));
        compare_matrix(factor.lower(), &expected_lower, n, tol, name, "lower");
        let solution = factor
            .solve(&DVector::from_row_slice(&rhs))
            .unwrap_or_else(|error| panic!("{name}: {error}"));
        compare_vector(solution.as_slice(), &expected_solve, tol, name, "solve");
        let inverse = factor
            .inverse_lower()
            .unwrap_or_else(|error| panic!("{name}: {error}"));
        // `DMatrix::as_slice` is column-major; compare in row-major order.
        let mut inverse_rows = Vec::with_capacity(n * n);
        for i in 0..n {
            for j in 0..n {
                inverse_rows.push(inverse[(i, j)]);
            }
        }
        compare_matrix(
            &inverse_rows,
            &expected_inverse,
            n,
            tol,
            name,
            "inverse_lower",
        );

        // The packed entry point must agree with the matrix entry point on the
        // same bytes, and a refactor into an existing buffer must agree too.
        let mut triangle = vec![0.0; n * n];
        for j in 0..n {
            for i in j..n {
                triangle[i * n + j] = a[(i, j)];
            }
        }
        let packed = Cholesky::from_lower(&triangle, n).unwrap();
        assert_eq!(packed.lower(), factor.lower(), "{name}: packed lower");
        let mut reused = Cholesky::workspace(n).unwrap();
        reused.refactor(&triangle, n).unwrap();
        assert_eq!(reused.lower(), factor.lower(), "{name}: refactored lower");
        assert!(
            (&solution - reused.solve(&DVector::from_row_slice(&rhs)).unwrap()).norm() < tol,
            "{name}: refactored solve"
        );
    }
    println!("linalg: {count} NumPy reference cases");
}
