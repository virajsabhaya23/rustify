//! Naive Bayes classifiers.

use crate::error::{Error, Result};
use crate::pipeline::Classifier;
use crate::table::Table;

fn validate(x: &Table, y: &[usize]) -> Result<usize> {
    if x.n_rows() == 0 || x.n_cols() == 0 {
        return Err(Error::EmptyData);
    }
    if y.len() != x.n_rows() {
        return Err(Error::DimensionMismatch {
            expected: x.n_rows(),
            found: y.len(),
        });
    }
    x.validate_finite()?;
    let n_classes = y.iter().copied().max().map_or(0, |max| max + 1);
    let mut seen = vec![false; n_classes];
    for &label in y {
        seen[label] = true;
    }
    let distinct = seen.iter().filter(|flag| **flag).count();
    if distinct < 2 || distinct != n_classes {
        return Err(Error::NotEnoughClasses { found: distinct });
    }
    Ok(n_classes)
}

fn normalise_log_scores(scores: &mut [f64]) {
    let max = scores.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    if !max.is_finite() {
        for score in scores.iter_mut() {
            *score = 0.0;
        }
        return;
    }
    let mut total = 0.0;
    for score in scores.iter_mut() {
        *score = (*score - max).exp();
        total += *score;
    }
    if total > 0.0 {
        for score in scores.iter_mut() {
            *score /= total;
        }
    }
}

/// Gaussian naive Bayes for continuous features.
#[derive(Clone, Debug)]
pub struct GaussianNb {
    var_smoothing: f64,
    means: Vec<Vec<f64>>,
    variances: Vec<Vec<f64>>,
    priors: Vec<f64>,
    n_classes: usize,
    n_features: usize,
}

impl Default for GaussianNb {
    fn default() -> Self {
        Self {
            var_smoothing: 1e-9,
            means: Vec::new(),
            variances: Vec::new(),
            priors: Vec::new(),
            n_classes: 0,
            n_features: 0,
        }
    }
}

impl GaussianNb {
    /// Creates a Gaussian naive Bayes classifier.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets the variance smoothing added to every estimated variance.
    #[must_use]
    pub fn var_smoothing(mut self, smoothing: f64) -> Self {
        self.var_smoothing = smoothing.max(0.0);
        self
    }

    /// Per-class feature means.
    #[must_use]
    pub fn means(&self) -> &[Vec<f64>] {
        &self.means
    }
}

impl Classifier for GaussianNb {
    fn fit(&mut self, x: &Table, y: &[usize]) -> Result<()> {
        let n_classes = validate(x, y)?;
        let features = x.n_cols();
        let n = x.n_rows();
        let matrix = x.to_matrix();
        self.means = vec![vec![0.0; features]; n_classes];
        self.variances = vec![vec![0.0; features]; n_classes];
        let mut counts = vec![0.0; n_classes];
        for (row, &label) in y.iter().enumerate() {
            counts[label] += 1.0;
            for (feature, mean) in self.means[label].iter_mut().enumerate() {
                *mean += matrix[(row, feature)];
            }
        }
        for (class, mean_row) in self.means.iter_mut().enumerate() {
            if counts[class] == 0.0 {
                return Err(Error::NotEnoughClasses { found: class });
            }
            for mean in mean_row.iter_mut() {
                *mean /= counts[class];
            }
        }
        for (row, &label) in y.iter().enumerate() {
            for (feature, mean) in self.means[label].iter().enumerate() {
                let delta = matrix[(row, feature)] - mean;
                self.variances[label][feature] += delta * delta;
            }
        }
        for (class, variance_row) in self.variances.iter_mut().enumerate() {
            for variance in variance_row.iter_mut() {
                *variance /= counts[class];
            }
        }
        let max_variance = self
            .variances
            .iter()
            .flat_map(|row| row.iter())
            .copied()
            .fold(0.0_f64, f64::max);
        let epsilon = self.var_smoothing * max_variance.max(1e-12);
        for row in &mut self.variances {
            for variance in row {
                *variance += epsilon;
            }
        }
        self.priors = counts.iter().map(|count| count / n as f64).collect();
        self.n_classes = n_classes;
        self.n_features = features;
        Ok(())
    }

    fn predict(&self, x: &Table) -> Result<Vec<usize>> {
        Ok(self
            .predict_proba(x)?
            .into_iter()
            .map(|row| {
                let mut best = 0;
                for (index, value) in row.iter().enumerate() {
                    if *value > row[best] {
                        best = index;
                    }
                }
                best
            })
            .collect())
    }

    fn predict_proba(&self, x: &Table) -> Result<Vec<Vec<f64>>> {
        if self.n_classes == 0 {
            return Err(Error::NotFitted);
        }
        if x.n_cols() != self.n_features {
            return Err(Error::DimensionMismatch {
                expected: self.n_features,
                found: x.n_cols(),
            });
        }
        x.validate_finite()?;
        let mut output = Vec::with_capacity(x.n_rows());
        for row in 0..x.n_rows() {
            let values = x.row(row)?;
            let mut scores = vec![0.0; self.n_classes];
            for class in 0..self.n_classes {
                let mut score = self.priors[class].max(1e-300).ln();
                for (feature, value) in values.iter().enumerate() {
                    let variance = self.variances[class][feature];
                    let delta = value - self.means[class][feature];
                    score += -0.5 * ((2.0 * std::f64::consts::PI * variance).ln())
                        - delta * delta / (2.0 * variance);
                }
                scores[class] = score;
            }
            normalise_log_scores(&mut scores);
            output.push(scores);
        }
        Ok(output)
    }

    fn n_classes(&self) -> usize {
        self.n_classes
    }

    fn name(&self) -> &'static str {
        "GaussianNb"
    }
}

/// Multinomial naive Bayes for non-negative count features.
#[derive(Clone, Debug)]
pub struct MultinomialNb {
    alpha: f64,
    feature_log_prob: Vec<Vec<f64>>,
    class_log_prior: Vec<f64>,
    n_classes: usize,
    n_features: usize,
}

impl Default for MultinomialNb {
    fn default() -> Self {
        Self {
            alpha: 1.0,
            feature_log_prob: Vec::new(),
            class_log_prior: Vec::new(),
            n_classes: 0,
            n_features: 0,
        }
    }
}

impl MultinomialNb {
    /// Creates a multinomial naive Bayes classifier with Laplace smoothing.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets the additive (Laplace) smoothing parameter.
    #[must_use]
    pub fn alpha(mut self, alpha: f64) -> Self {
        self.alpha = alpha;
        self
    }
}

impl Classifier for MultinomialNb {
    fn fit(&mut self, x: &Table, y: &[usize]) -> Result<()> {
        let n_classes = validate(x, y)?;
        let features = x.n_cols();
        let matrix = x.to_matrix();
        if matrix.iter().any(|value| *value < 0.0) {
            return Err(Error::InvalidParameter(
                "MultinomialNb requires non-negative features".to_string(),
            ));
        }
        let alpha = self.alpha.max(1e-12);
        let mut counts = vec![vec![0.0; features]; n_classes];
        let mut class_counts = vec![0.0; n_classes];
        for (row, &label) in y.iter().enumerate() {
            class_counts[label] += 1.0;
            for feature in 0..features {
                counts[label][feature] += matrix[(row, feature)];
            }
        }
        self.feature_log_prob = vec![vec![0.0; features]; n_classes];
        for class in 0..n_classes {
            let total: f64 = counts[class].iter().sum::<f64>() + alpha * features as f64;
            for feature in 0..features {
                self.feature_log_prob[class][feature] =
                    ((counts[class][feature] + alpha) / total).ln();
            }
        }
        let n = x.n_rows() as f64;
        self.class_log_prior = class_counts
            .iter()
            .map(|count| (count / n).max(1e-300).ln())
            .collect();
        self.n_classes = n_classes;
        self.n_features = features;
        Ok(())
    }

    fn predict(&self, x: &Table) -> Result<Vec<usize>> {
        Ok(self
            .predict_proba(x)?
            .into_iter()
            .map(|row| {
                let mut best = 0;
                for (index, value) in row.iter().enumerate() {
                    if *value > row[best] {
                        best = index;
                    }
                }
                best
            })
            .collect())
    }

    fn predict_proba(&self, x: &Table) -> Result<Vec<Vec<f64>>> {
        if self.n_classes == 0 {
            return Err(Error::NotFitted);
        }
        if x.n_cols() != self.n_features {
            return Err(Error::DimensionMismatch {
                expected: self.n_features,
                found: x.n_cols(),
            });
        }
        x.validate_finite()?;
        let mut output = Vec::with_capacity(x.n_rows());
        for row in 0..x.n_rows() {
            let values = x.row(row)?;
            let mut scores = vec![0.0; self.n_classes];
            for class in 0..self.n_classes {
                let mut score = self.class_log_prior[class];
                for (feature, value) in values.iter().enumerate() {
                    score += value * self.feature_log_prob[class][feature];
                }
                scores[class] = score;
            }
            normalise_log_scores(&mut scores);
            output.push(scores);
        }
        Ok(output)
    }

    fn n_classes(&self) -> usize {
        self.n_classes
    }

    fn name(&self) -> &'static str {
        "MultinomialNb"
    }
}
