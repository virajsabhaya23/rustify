//! Linear models: least squares, ridge, lasso, logistic and softmax regression.

use nalgebra::{DMatrix, DVector};

use crate::error::{Error, Result};
use crate::pipeline::{Classifier, Regressor};
use crate::table::Table;

fn check_target(x: &Table, target_len: usize) -> Result<()> {
    if x.n_rows() == 0 || x.n_cols() == 0 {
        return Err(Error::EmptyData);
    }
    if target_len != x.n_rows() {
        return Err(Error::DimensionMismatch {
            expected: x.n_rows(),
            found: target_len,
        });
    }
    x.validate_finite()
}

fn design_matrix(x: &Table, intercept: bool) -> DMatrix<f64> {
    let matrix = x.to_matrix();
    if intercept {
        DMatrix::from_fn(x.n_rows(), x.n_cols() + 1, |row, column| {
            if column == x.n_cols() {
                1.0
            } else {
                matrix[(row, column)]
            }
        })
    } else {
        matrix
    }
}

fn solve_symmetric(a: &DMatrix<f64>, b: &DVector<f64>) -> Result<DVector<f64>> {
    if let Some(cholesky) = a.clone().cholesky() {
        return Ok(cholesky.solve(b));
    }
    let lu = a.clone().lu();
    lu.solve(b)
        .ok_or_else(|| Error::Unsupported("singular normal equations".to_string()))
}

/// Least squares by Householder QR on a row-major copy, with basic-solution
/// handling for rank-deficient columns (`nalgebra`'s `QR::solve` only accepts
/// square systems).
fn lstsq_qr(design: &DMatrix<f64>, target: &[f64]) -> Result<Vec<f64>> {
    let rows = design.nrows();
    let columns = design.ncols();
    if target.len() != rows {
        return Err(Error::DimensionMismatch {
            expected: rows,
            found: target.len(),
        });
    }
    let mut matrix: Vec<Vec<f64>> = (0..rows)
        .map(|row| (0..columns).map(|column| design[(row, column)]).collect())
        .collect();
    let mut rhs = target.to_vec();
    let rank = rows.min(columns);
    for pivot in 0..rank {
        let norm = matrix[pivot..]
            .iter()
            .map(|row| row[pivot] * row[pivot])
            .sum::<f64>()
            .sqrt();
        if norm <= f64::MIN_POSITIVE {
            continue;
        }
        let alpha = if matrix[pivot][pivot] > 0.0 {
            -norm
        } else {
            norm
        };
        let mut reflector: Vec<f64> = matrix[pivot..].iter().map(|row| row[pivot]).collect();
        reflector[0] -= alpha;
        let norm_squared: f64 = reflector.iter().map(|value| value * value).sum();
        if norm_squared <= f64::MIN_POSITIVE {
            continue;
        }
        for column in pivot..columns {
            let dot: f64 = reflector
                .iter()
                .zip(&matrix[pivot..])
                .map(|(weight, row)| weight * row[column])
                .sum();
            let factor = 2.0 * dot / norm_squared;
            for (weight, row) in reflector.iter().zip(matrix[pivot..].iter_mut()) {
                row[column] -= factor * weight;
            }
        }
        let dot: f64 = reflector
            .iter()
            .zip(&rhs[pivot..])
            .map(|(weight, value)| weight * value)
            .sum();
        let factor = 2.0 * dot / norm_squared;
        for (weight, value) in reflector.iter().zip(rhs[pivot..].iter_mut()) {
            *value -= factor * weight;
        }
    }
    let mut solution = vec![0.0; columns];
    for row in (0..rank).rev() {
        let mut sum = rhs[row];
        for column in row + 1..columns {
            sum -= matrix[row][column] * solution[column];
        }
        let diagonal = matrix[row][row];
        if diagonal.abs() <= 1e-12 {
            // Rank-deficient: leave this coefficient at zero (basic solution).
            solution[row] = 0.0;
        } else {
            solution[row] = sum / diagonal;
        }
    }
    Ok(solution)
}

fn sigmoid(value: f64) -> f64 {
    if value >= 0.0 {
        1.0 / (1.0 + (-value).exp())
    } else {
        let exp = value.exp();
        exp / (1.0 + exp)
    }
}

/// Ordinary least squares with an optional intercept, solved by QR.
#[derive(Clone, Debug)]
pub struct LinearRegression {
    fit_intercept: bool,
    coef: Vec<f64>,
    intercept: f64,
    fitted: bool,
}

impl Default for LinearRegression {
    fn default() -> Self {
        Self {
            fit_intercept: true,
            coef: Vec::new(),
            intercept: 0.0,
            fitted: false,
        }
    }
}

impl LinearRegression {
    /// Creates an ordinary least-squares model with an intercept.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Enables or disables the intercept term.
    #[must_use]
    pub fn fit_intercept(mut self, enabled: bool) -> Self {
        self.fit_intercept = enabled;
        self
    }

    /// Coefficients learned during `fit`, in column order.
    #[must_use]
    pub fn coefficients(&self) -> &[f64] {
        &self.coef
    }

    /// Intercept learned during `fit`.
    #[must_use]
    pub fn intercept(&self) -> f64 {
        self.intercept
    }
}

impl Regressor for LinearRegression {
    fn fit(&mut self, x: &Table, y: &[f64]) -> Result<()> {
        check_target(x, y.len())?;
        let design = design_matrix(x, self.fit_intercept);
        let solution = lstsq_qr(&design, y)?;
        let features = x.n_cols();
        self.coef = solution.iter().take(features).copied().collect();
        self.intercept = if self.fit_intercept {
            solution[features]
        } else {
            0.0
        };
        self.fitted = true;
        Ok(())
    }

    fn predict(&self, x: &Table) -> Result<Vec<f64>> {
        if !self.fitted {
            return Err(Error::NotFitted);
        }
        if x.n_cols() != self.coef.len() {
            return Err(Error::DimensionMismatch {
                expected: self.coef.len(),
                found: x.n_cols(),
            });
        }
        x.validate_finite()?;
        let matrix = x.to_matrix();
        Ok((0..x.n_rows())
            .map(|row| {
                let mut value = self.intercept;
                for (column, weight) in self.coef.iter().enumerate() {
                    value += matrix[(row, column)] * weight;
                }
                value
            })
            .collect())
    }

    fn name(&self) -> &'static str {
        "LinearRegression"
    }
}

/// Ridge regression with an L2 penalty on the coefficients.
#[derive(Clone, Debug)]
pub struct Ridge {
    alpha: f64,
    fit_intercept: bool,
    coef: Vec<f64>,
    intercept: f64,
    fitted: bool,
}

impl Default for Ridge {
    fn default() -> Self {
        Self {
            alpha: 1.0,
            fit_intercept: true,
            coef: Vec::new(),
            intercept: 0.0,
            fitted: false,
        }
    }
}

impl Ridge {
    /// Creates a ridge model with penalty `alpha`.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidParameter`] when `alpha` is negative or not finite.
    pub fn new(alpha: f64) -> Result<Self> {
        if !alpha.is_finite() || alpha < 0.0 {
            return Err(Error::InvalidParameter(format!(
                "alpha must be finite and non-negative, got {alpha}"
            )));
        }
        Ok(Self {
            alpha,
            ..Self::default()
        })
    }

    /// Enables or disables the intercept (the intercept is never penalised).
    #[must_use]
    pub fn fit_intercept(mut self, enabled: bool) -> Self {
        self.fit_intercept = enabled;
        self
    }

    /// Coefficients learned during `fit`.
    #[must_use]
    pub fn coefficients(&self) -> &[f64] {
        &self.coef
    }

    /// Intercept learned during `fit`.
    #[must_use]
    pub fn intercept(&self) -> f64 {
        self.intercept
    }
}

impl Regressor for Ridge {
    fn fit(&mut self, x: &Table, y: &[f64]) -> Result<()> {
        check_target(x, y.len())?;
        let n = x.n_rows() as f64;
        let features = x.n_cols();
        let matrix = x.to_matrix();
        let means: Vec<f64> = (0..features)
            .map(|column| matrix.column(column).sum() / n)
            .collect();
        let y_mean = y.iter().sum::<f64>() / n;
        let centered = if self.fit_intercept {
            DMatrix::from_fn(x.n_rows(), features, |row, column| {
                matrix[(row, column)] - means[column]
            })
        } else {
            matrix.clone()
        };
        let centered_target = if self.fit_intercept {
            DVector::from_iterator(x.n_rows(), y.iter().map(|value| value - y_mean))
        } else {
            DVector::from_column_slice(y)
        };
        let mut gram = centered.transpose() * &centered;
        for index in 0..features {
            gram[(index, index)] += self.alpha;
        }
        let rhs = centered.transpose() * &centered_target;
        let weights = solve_symmetric(&gram, &rhs)?;
        self.coef = weights.iter().copied().collect();
        self.intercept = if self.fit_intercept {
            let mut intercept = y_mean;
            for (column, weight) in self.coef.iter().enumerate() {
                intercept -= means[column] * weight;
            }
            intercept
        } else {
            0.0
        };
        self.fitted = true;
        Ok(())
    }

    fn predict(&self, x: &Table) -> Result<Vec<f64>> {
        if !self.fitted {
            return Err(Error::NotFitted);
        }
        if x.n_cols() != self.coef.len() {
            return Err(Error::DimensionMismatch {
                expected: self.coef.len(),
                found: x.n_cols(),
            });
        }
        let matrix = x.to_matrix();
        Ok((0..x.n_rows())
            .map(|row| {
                let mut value = self.intercept;
                for (column, weight) in self.coef.iter().enumerate() {
                    value += matrix[(row, column)] * weight;
                }
                value
            })
            .collect())
    }

    fn name(&self) -> &'static str {
        "Ridge"
    }
}

/// Lasso regression fitted by cyclic coordinate descent.
///
/// The objective is `1/(2n) ||y - Xw||^2 + alpha ||w||_1`, the same scaling
/// `scikit-learn` uses.
#[derive(Clone, Debug)]
pub struct Lasso {
    alpha: f64,
    max_iter: usize,
    tol: f64,
    fit_intercept: bool,
    coef: Vec<f64>,
    intercept: f64,
    n_iter: usize,
    fitted: bool,
}

impl Default for Lasso {
    fn default() -> Self {
        Self {
            alpha: 0.1,
            max_iter: 1_000,
            tol: 1e-6,
            fit_intercept: true,
            coef: Vec::new(),
            intercept: 0.0,
            n_iter: 0,
            fitted: false,
        }
    }
}

impl Lasso {
    /// Creates a lasso model with penalty `alpha`.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidParameter`] for a negative or non-finite penalty.
    pub fn new(alpha: f64) -> Result<Self> {
        if !alpha.is_finite() || alpha < 0.0 {
            return Err(Error::InvalidParameter(format!(
                "alpha must be finite and non-negative, got {alpha}"
            )));
        }
        Ok(Self {
            alpha,
            ..Self::default()
        })
    }

    /// Sets the iteration budget.
    #[must_use]
    pub fn max_iter(mut self, iterations: usize) -> Self {
        self.max_iter = iterations;
        self
    }

    /// Sets the convergence tolerance on the largest coefficient change.
    #[must_use]
    pub fn tol(mut self, tolerance: f64) -> Self {
        self.tol = tolerance;
        self
    }

    /// Coefficients learned during `fit`.
    #[must_use]
    pub fn coefficients(&self) -> &[f64] {
        &self.coef
    }

    /// Intercept learned during `fit`.
    #[must_use]
    pub fn intercept(&self) -> f64 {
        self.intercept
    }

    /// Iterations used by the last `fit`.
    #[must_use]
    pub fn n_iter(&self) -> usize {
        self.n_iter
    }
}

fn soft_threshold(value: f64, threshold: f64) -> f64 {
    if value > threshold {
        value - threshold
    } else if value < -threshold {
        value + threshold
    } else {
        0.0
    }
}

impl Regressor for Lasso {
    fn fit(&mut self, x: &Table, y: &[f64]) -> Result<()> {
        check_target(x, y.len())?;
        let n = x.n_rows();
        let features = x.n_cols();
        let matrix = x.to_matrix();
        let means: Vec<f64> = (0..features)
            .map(|column| matrix.column(column).sum() / n as f64)
            .collect();
        let y_mean = y.iter().sum::<f64>() / n as f64;
        // Centre, then scale each column to unit l2 norm so one alpha works for
        // features on different scales.
        let mut scaled = vec![vec![0.0; n]; features];
        let mut norms = vec![1.0; features];
        for feature in 0..features {
            let norm = matrix
                .column(feature)
                .iter()
                .map(|value| {
                    let delta = value - means[feature];
                    delta * delta
                })
                .sum::<f64>()
                .sqrt();
            norms[feature] = if norm > 0.0 { norm } else { 1.0 };
            for row in 0..n {
                scaled[feature][row] = (matrix[(row, feature)] - means[feature]) / norms[feature];
            }
        }
        let target: Vec<f64> = if self.fit_intercept {
            y.iter().map(|value| value - y_mean).collect()
        } else {
            y.to_vec()
        };
        let mut residual = target.clone();
        let mut theta = vec![0.0; features];
        let mut n_iter = 0;
        for iteration in 0..self.max_iter {
            let mut largest_change: f64 = 0.0;
            for feature in 0..features {
                let column = &scaled[feature];
                let mut rho = 0.0;
                for row in 0..n {
                    rho += column[row] * residual[row];
                }
                let previous = theta[feature];
                // `rho` is `z_j' r` where `r` still contains this coordinate, so the
                // partial residual correlation is `rho + theta_j`. With unit-norm
                // columns the minimiser is `soft(rho + theta_j, n * alpha)`.
                let updated = soft_threshold(rho + previous, n as f64 * self.alpha);
                let delta = updated - previous;
                if delta != 0.0 {
                    for row in 0..n {
                        residual[row] -= delta * column[row];
                    }
                }
                theta[feature] = updated;
                largest_change = largest_change.max(delta.abs());
            }
            n_iter = iteration + 1;
            if largest_change < self.tol {
                break;
            }
        }
        self.coef = theta
            .iter()
            .enumerate()
            .map(|(feature, value)| value / norms[feature])
            .collect();
        self.intercept = if self.fit_intercept {
            let mut intercept = y_mean;
            for (feature, weight) in self.coef.iter().enumerate() {
                intercept -= means[feature] * weight;
            }
            intercept
        } else {
            0.0
        };
        self.n_iter = n_iter;
        self.fitted = true;
        Ok(())
    }

    fn predict(&self, x: &Table) -> Result<Vec<f64>> {
        if !self.fitted {
            return Err(Error::NotFitted);
        }
        let matrix = x.to_matrix();
        if x.n_cols() != self.coef.len() {
            return Err(Error::DimensionMismatch {
                expected: self.coef.len(),
                found: x.n_cols(),
            });
        }
        Ok((0..x.n_rows())
            .map(|row| {
                let mut value = self.intercept;
                for (column, weight) in self.coef.iter().enumerate() {
                    value += matrix[(row, column)] * weight;
                }
                value
            })
            .collect())
    }

    fn name(&self) -> &'static str {
        "Lasso"
    }
}

/// Binary logistic regression fitted by iteratively reweighted least squares
/// with an L2 penalty of `1 / c` on the coefficients (not the intercept).
#[derive(Clone, Debug)]
pub struct LogisticRegression {
    c: f64,
    max_iter: usize,
    tol: f64,
    fit_intercept: bool,
    coef: Vec<f64>,
    intercept: f64,
    n_iter: usize,
    n_classes: usize,
    fitted: bool,
}

impl Default for LogisticRegression {
    fn default() -> Self {
        Self {
            c: 1.0,
            max_iter: 100,
            tol: 1e-8,
            fit_intercept: true,
            coef: Vec::new(),
            intercept: 0.0,
            n_iter: 0,
            n_classes: 0,
            fitted: false,
        }
    }
}

impl LogisticRegression {
    /// Creates a logistic model with inverse regularisation strength `c`.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidParameter`] when `c` is not positive and finite.
    pub fn new(c: f64) -> Result<Self> {
        if !c.is_finite() || c <= 0.0 {
            return Err(Error::InvalidParameter(format!(
                "c must be positive and finite, got {c}"
            )));
        }
        Ok(Self {
            c,
            ..Self::default()
        })
    }

    /// Sets the iteration budget.
    #[must_use]
    pub fn max_iter(mut self, iterations: usize) -> Self {
        self.max_iter = iterations;
        self
    }

    /// Enables or disables the intercept.
    #[must_use]
    pub fn fit_intercept(mut self, enabled: bool) -> Self {
        self.fit_intercept = enabled;
        self
    }

    /// Coefficients learned during `fit` (intercept excluded).
    #[must_use]
    pub fn coefficients(&self) -> &[f64] {
        &self.coef
    }

    /// Intercept learned during `fit`.
    #[must_use]
    pub fn intercept(&self) -> f64 {
        self.intercept
    }

    /// Iterations used by the last `fit`.
    #[must_use]
    pub fn n_iter(&self) -> usize {
        self.n_iter
    }
}

impl Classifier for LogisticRegression {
    fn fit(&mut self, x: &Table, y: &[usize]) -> Result<()> {
        check_target(x, y.len())?;
        let mut seen = vec![false; y.iter().copied().max().map_or(0, |max| max + 1)];
        for &label in y {
            seen[label] = true;
        }
        let n_classes = seen.iter().filter(|flag| **flag).count();
        if n_classes != 2 {
            return Err(Error::NotEnoughClasses { found: n_classes });
        }
        self.n_classes = 2;
        let n = x.n_rows();
        let design = design_matrix(x, self.fit_intercept);
        let d = design.ncols();
        let lambda = 1.0 / self.c;
        let penalized_from = if self.fit_intercept { d - 1 } else { 0 };
        let target = DVector::from_iterator(n, y.iter().map(|&label| label as f64));
        let mut weights = DVector::zeros(d);
        let mut n_iter = 0;
        for iteration in 0..self.max_iter {
            let eta = &design * &weights;
            let mut probabilities = Vec::with_capacity(n);
            let mut curvature = Vec::with_capacity(n);
            for row in 0..n {
                let probability = sigmoid(eta[row]);
                probabilities.push(probability);
                curvature.push((probability * (1.0 - probability)).max(1e-10));
            }
            let residual =
                DVector::from_iterator(n, (0..n).map(|row| probabilities[row] - target[row]));
            let mut gradient = design.transpose() * &residual / n as f64;
            let mut hessian = DMatrix::zeros(d, d);
            for (row, weight) in curvature.iter().enumerate() {
                let view = design.row(row);
                hessian += (view.transpose() * view) * (weight / n as f64);
            }
            for index in penalized_from..d {
                gradient[index] += lambda * weights[index];
                hessian[(index, index)] += lambda;
            }
            let mut step = hessian
                .clone()
                .cholesky()
                .map(|cholesky| cholesky.solve(&(-&gradient)));
            if step.is_none() {
                let mut jittered = hessian;
                for index in 0..d {
                    jittered[(index, index)] += 1e-8;
                }
                step = jittered.cholesky().map(|c| c.solve(&(-&gradient)));
            }
            let Some(delta) = step else {
                return Err(Error::Convergence(
                    "logistic Hessian is not positive definite".to_string(),
                ));
            };
            weights += &delta;
            n_iter = iteration + 1;
            if delta.amax() < self.tol {
                break;
            }
        }
        let features = x.n_cols();
        self.coef = weights.iter().take(features).copied().collect();
        self.intercept = if self.fit_intercept {
            weights[features]
        } else {
            0.0
        };
        self.n_iter = n_iter;
        self.fitted = true;
        Ok(())
    }

    fn predict(&self, x: &Table) -> Result<Vec<usize>> {
        Ok(self
            .predict_proba(x)?
            .into_iter()
            .map(|row| usize::from(row[1] >= 0.5))
            .collect())
    }

    fn predict_proba(&self, x: &Table) -> Result<Vec<Vec<f64>>> {
        if !self.fitted {
            return Err(Error::NotFitted);
        }
        if x.n_cols() != self.coef.len() {
            return Err(Error::DimensionMismatch {
                expected: self.coef.len(),
                found: x.n_cols(),
            });
        }
        x.validate_finite()?;
        let matrix = x.to_matrix();
        Ok((0..x.n_rows())
            .map(|row| {
                let mut score = self.intercept;
                for (column, weight) in self.coef.iter().enumerate() {
                    score += matrix[(row, column)] * weight;
                }
                let positive = sigmoid(score);
                vec![1.0 - positive, positive]
            })
            .collect())
    }

    fn n_classes(&self) -> usize {
        self.n_classes
    }

    fn name(&self) -> &'static str {
        "LogisticRegression"
    }
}

/// Multinomial logistic regression fitted by gradient descent with a
/// backtracking line search and an L2 penalty of `1 / c`.
#[derive(Clone, Debug)]
pub struct SoftmaxRegression {
    c: f64,
    max_iter: usize,
    tol: f64,
    weights: Vec<Vec<f64>>,
    intercepts: Vec<f64>,
    n_iter: usize,
    n_classes: usize,
    fitted: bool,
}

impl Default for SoftmaxRegression {
    fn default() -> Self {
        Self {
            c: 1.0,
            max_iter: 300,
            tol: 1e-6,
            weights: Vec::new(),
            intercepts: Vec::new(),
            n_iter: 0,
            n_classes: 0,
            fitted: false,
        }
    }
}

impl SoftmaxRegression {
    /// Creates a softmax model with inverse regularisation strength `c`.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidParameter`] when `c` is not positive and finite.
    pub fn new(c: f64) -> Result<Self> {
        if !c.is_finite() || c <= 0.0 {
            return Err(Error::InvalidParameter(format!(
                "c must be positive and finite, got {c}"
            )));
        }
        Ok(Self {
            c,
            ..Self::default()
        })
    }

    /// Sets the iteration budget.
    #[must_use]
    pub fn max_iter(mut self, iterations: usize) -> Self {
        self.max_iter = iterations;
        self
    }

    /// Iterations used by the last `fit`.
    #[must_use]
    pub fn n_iter(&self) -> usize {
        self.n_iter
    }

    /// Weight matrix: one row per class.
    #[must_use]
    pub fn weights(&self) -> &[Vec<f64>] {
        &self.weights
    }

    fn logits(&self, row: &[f64]) -> Vec<f64> {
        self.weights
            .iter()
            .zip(&self.intercepts)
            .map(|(weights, intercept)| {
                let mut value = *intercept;
                for (weight, feature) in weights.iter().zip(row) {
                    value += weight * feature;
                }
                value
            })
            .collect()
    }
}

fn softmax(logits: &[f64]) -> Vec<f64> {
    let max = logits.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let exponentials: Vec<f64> = logits.iter().map(|value| (value - max).exp()).collect();
    let total: f64 = exponentials.iter().sum();
    exponentials
        .into_iter()
        .map(|value| value / total)
        .collect()
}

impl Classifier for SoftmaxRegression {
    fn fit(&mut self, x: &Table, y: &[usize]) -> Result<()> {
        check_target(x, y.len())?;
        let n_classes = y.iter().copied().max().map_or(0, |max| max + 1);
        let distinct = {
            let mut flags = vec![false; n_classes];
            for &label in y {
                flags[label] = true;
            }
            flags.iter().filter(|flag| **flag).count()
        };
        if distinct < 2 {
            return Err(Error::NotEnoughClasses { found: distinct });
        }
        self.n_classes = n_classes;
        let n = x.n_rows();
        let features = x.n_cols();
        let matrix = x.to_matrix();
        let lambda = 1.0 / self.c;
        self.weights = vec![vec![0.0; features]; n_classes];
        self.intercepts = vec![0.0; n_classes];
        let mut loss = self.objective(&matrix, y, lambda);

        for iteration in 0..self.max_iter {
            let mut weight_gradient = vec![vec![0.0; features]; n_classes];
            let mut intercept_gradient = vec![0.0; n_classes];
            for row in 0..n {
                let values: Vec<f64> = (0..features).map(|c| matrix[(row, c)]).collect();
                let probabilities = softmax(&self.logits(&values));
                for class in 0..n_classes {
                    let error = probabilities[class] - if y[row] == class { 1.0 } else { 0.0 };
                    intercept_gradient[class] += error;
                    for feature in 0..features {
                        weight_gradient[class][feature] += error * values[feature];
                    }
                }
            }
            for class in 0..n_classes {
                for feature in 0..features {
                    weight_gradient[class][feature] = weight_gradient[class][feature] / n as f64
                        + lambda * self.weights[class][feature];
                }
                intercept_gradient[class] /= n as f64;
            }
            let mut step = 1.0;
            let mut improved = false;
            while step > 1e-12 {
                let candidate_weights: Vec<Vec<f64>> = (0..n_classes)
                    .map(|class| {
                        (0..features)
                            .map(|feature| {
                                self.weights[class][feature]
                                    - step * weight_gradient[class][feature]
                            })
                            .collect()
                    })
                    .collect();
                let candidate_intercepts: Vec<f64> = (0..n_classes)
                    .map(|class| self.intercepts[class] - step * intercept_gradient[class])
                    .collect();
                let candidate_loss = Self::evaluate(
                    &matrix,
                    y,
                    lambda,
                    &candidate_weights,
                    &candidate_intercepts,
                );
                if candidate_loss < loss {
                    self.weights = candidate_weights;
                    self.intercepts = candidate_intercepts;
                    let improvement = loss - candidate_loss;
                    loss = candidate_loss;
                    improved = true;
                    self.n_iter = iteration + 1;
                    if improvement < self.tol {
                        break;
                    }
                    break;
                }
                step *= 0.5;
            }
            if !improved {
                self.n_iter = iteration + 1;
                break;
            }
        }
        self.fitted = true;
        Ok(())
    }

    fn predict(&self, x: &Table) -> Result<Vec<usize>> {
        Ok(self
            .predict_proba(x)?
            .into_iter()
            .map(|row| {
                row.iter()
                    .enumerate()
                    .max_by(|a, b| a.1.partial_cmp(b.1).unwrap_or(std::cmp::Ordering::Equal))
                    .map_or(0, |(index, _)| index)
            })
            .collect())
    }

    fn predict_proba(&self, x: &Table) -> Result<Vec<Vec<f64>>> {
        if !self.fitted {
            return Err(Error::NotFitted);
        }
        if x.n_cols() != self.weights[0].len() {
            return Err(Error::DimensionMismatch {
                expected: self.weights[0].len(),
                found: x.n_cols(),
            });
        }
        x.validate_finite()?;
        Ok((0..x.n_rows())
            .map(|row| {
                let values = x.row(row).unwrap_or_default();
                softmax(&self.logits(&values))
            })
            .collect())
    }

    fn n_classes(&self) -> usize {
        self.n_classes
    }

    fn name(&self) -> &'static str {
        "SoftmaxRegression"
    }
}

impl SoftmaxRegression {
    fn objective(&self, matrix: &DMatrix<f64>, y: &[usize], lambda: f64) -> f64 {
        Self::evaluate(matrix, y, lambda, &self.weights, &self.intercepts)
    }

    fn evaluate(
        matrix: &DMatrix<f64>,
        y: &[usize],
        lambda: f64,
        weights: &[Vec<f64>],
        intercepts: &[f64],
    ) -> f64 {
        let n = matrix.nrows();
        let features = matrix.ncols();
        let mut loss = 0.0;
        for row in 0..n {
            let values: Vec<f64> = (0..features).map(|c| matrix[(row, c)]).collect();
            let logits: Vec<f64> = weights
                .iter()
                .zip(intercepts)
                .map(|(class_weights, intercept)| {
                    let mut value = *intercept;
                    for (weight, feature) in class_weights.iter().zip(&values) {
                        value += weight * feature;
                    }
                    value
                })
                .collect();
            let probabilities = softmax(&logits);
            loss -= probabilities[y[row]].max(1e-12).ln();
        }
        let penalty: f64 = weights
            .iter()
            .flat_map(|class| class.iter())
            .map(|weight| weight * weight)
            .sum();
        loss / n as f64 + 0.5 * lambda * penalty
    }
}
