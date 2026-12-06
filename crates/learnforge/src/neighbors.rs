//! Brute-force nearest-neighbour estimators.

use crate::error::{Error, Result};
use crate::pipeline::{Classifier, Regressor};
use crate::table::Table;

/// Distance metric used by the neighbour estimators.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Metric {
    /// Euclidean (`l2`) distance.
    #[default]
    Euclidean,
    /// Manhattan (`l1`) distance.
    Manhattan,
}

/// How neighbour votes are weighted.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Weights {
    /// Every neighbour counts once.
    #[default]
    Uniform,
    /// Neighbours count `1 / distance`; an exact match dominates.
    Distance,
}

fn distance(a: &[f64], b: &[f64], metric: Metric) -> f64 {
    match metric {
        Metric::Euclidean => a
            .iter()
            .zip(b)
            .map(|(x, y)| {
                let delta = x - y;
                delta * delta
            })
            .sum::<f64>()
            .sqrt(),
        Metric::Manhattan => a.iter().zip(b).map(|(x, y)| (x - y).abs()).sum(),
    }
}

fn neighbour_order(train: &Table, row: &[f64], metric: Metric) -> Vec<(f64, usize)> {
    let mut scored: Vec<(f64, usize)> = (0..train.n_rows())
        .map(|index| {
            let candidate = train.row(index).unwrap_or_default();
            (distance(row, &candidate, metric), index)
        })
        .collect();
    scored.sort_by(|a, b| {
        a.0.partial_cmp(&b.0)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(a.1.cmp(&b.1))
    });
    scored
}

/// k-nearest-neighbours classifier.
#[derive(Clone, Debug)]
pub struct KNeighborsClassifier {
    k: usize,
    weights: Weights,
    metric: Metric,
    train: Option<Table>,
    labels: Vec<usize>,
    n_classes: usize,
}

impl Default for KNeighborsClassifier {
    fn default() -> Self {
        Self {
            k: 5,
            weights: Weights::Uniform,
            metric: Metric::Euclidean,
            train: None,
            labels: Vec::new(),
            n_classes: 0,
        }
    }
}

impl KNeighborsClassifier {
    /// Creates a 5-neighbour Euclidean classifier.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets the number of neighbours.
    #[must_use]
    pub fn n_neighbors(mut self, k: usize) -> Self {
        self.k = k.max(1);
        self
    }

    /// Sets the vote weighting.
    #[must_use]
    pub fn weights(mut self, weights: Weights) -> Self {
        self.weights = weights;
        self
    }

    /// Sets the distance metric.
    #[must_use]
    pub fn metric(mut self, metric: Metric) -> Self {
        self.metric = metric;
        self
    }
}

impl Classifier for KNeighborsClassifier {
    fn fit(&mut self, x: &Table, y: &[usize]) -> Result<()> {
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
        if distinct < 2 {
            return Err(Error::NotEnoughClasses { found: distinct });
        }
        self.train = Some(x.clone());
        self.labels = y.to_vec();
        self.n_classes = n_classes;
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
        let train = self.train.as_ref().ok_or(Error::NotFitted)?;
        if x.n_cols() != train.n_cols() {
            return Err(Error::DimensionMismatch {
                expected: train.n_cols(),
                found: x.n_cols(),
            });
        }
        if self.k > train.n_rows() {
            return Err(Error::InvalidParameter(format!(
                "n_neighbors ({}) exceeds the {} training samples",
                self.k,
                train.n_rows()
            )));
        }
        x.validate_finite()?;
        let mut output = Vec::with_capacity(x.n_rows());
        for row in 0..x.n_rows() {
            let values = x.row(row)?;
            let order = neighbour_order(train, &values, self.metric);
            let mut votes = vec![0.0; self.n_classes];
            let nearest = &order[..self.k];
            let exact_match = nearest
                .iter()
                .any(|(distance, _)| *distance <= f64::EPSILON);
            for &(distance, index) in nearest {
                let weight = match self.weights {
                    Weights::Uniform => 1.0,
                    Weights::Distance => {
                        if exact_match {
                            if distance <= f64::EPSILON { 1.0 } else { 0.0 }
                        } else {
                            1.0 / distance.max(1e-12)
                        }
                    }
                };
                votes[self.labels[index]] += weight;
            }
            let total: f64 = votes.iter().sum();
            if total > 0.0 {
                for vote in &mut votes {
                    *vote /= total;
                }
            }
            output.push(votes);
        }
        Ok(output)
    }

    fn n_classes(&self) -> usize {
        self.n_classes
    }

    fn name(&self) -> &'static str {
        "KNeighborsClassifier"
    }
}

/// k-nearest-neighbours regressor.
#[derive(Clone, Debug)]
pub struct KNeighborsRegressor {
    k: usize,
    weights: Weights,
    metric: Metric,
    train: Option<Table>,
    targets: Vec<f64>,
}

impl Default for KNeighborsRegressor {
    fn default() -> Self {
        Self {
            k: 5,
            weights: Weights::Uniform,
            metric: Metric::Euclidean,
            train: None,
            targets: Vec::new(),
        }
    }
}

impl KNeighborsRegressor {
    /// Creates a 5-neighbour Euclidean regressor.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets the number of neighbours.
    #[must_use]
    pub fn n_neighbors(mut self, k: usize) -> Self {
        self.k = k.max(1);
        self
    }

    /// Sets the weighting.
    #[must_use]
    pub fn weights(mut self, weights: Weights) -> Self {
        self.weights = weights;
        self
    }

    /// Sets the distance metric.
    #[must_use]
    pub fn metric(mut self, metric: Metric) -> Self {
        self.metric = metric;
        self
    }
}

impl Regressor for KNeighborsRegressor {
    fn fit(&mut self, x: &Table, y: &[f64]) -> Result<()> {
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
        self.train = Some(x.clone());
        self.targets = y.to_vec();
        Ok(())
    }

    fn predict(&self, x: &Table) -> Result<Vec<f64>> {
        let train = self.train.as_ref().ok_or(Error::NotFitted)?;
        if x.n_cols() != train.n_cols() {
            return Err(Error::DimensionMismatch {
                expected: train.n_cols(),
                found: x.n_cols(),
            });
        }
        if self.k > train.n_rows() {
            return Err(Error::InvalidParameter(format!(
                "n_neighbors ({}) exceeds the {} training samples",
                self.k,
                train.n_rows()
            )));
        }
        x.validate_finite()?;
        let mut output = Vec::with_capacity(x.n_rows());
        for row in 0..x.n_rows() {
            let values = x.row(row)?;
            let order = neighbour_order(train, &values, self.metric);
            let nearest = &order[..self.k];
            let exact_match = nearest
                .iter()
                .any(|(distance, _)| *distance <= f64::EPSILON);
            let mut total_weight = 0.0;
            let mut total = 0.0;
            for &(distance, index) in nearest {
                let weight = match self.weights {
                    Weights::Uniform => 1.0,
                    Weights::Distance => {
                        if exact_match {
                            if distance <= f64::EPSILON { 1.0 } else { 0.0 }
                        } else {
                            1.0 / distance.max(1e-12)
                        }
                    }
                };
                total += weight * self.targets[index];
                total_weight += weight;
            }
            output.push(if total_weight > 0.0 {
                total / total_weight
            } else {
                0.0
            });
        }
        Ok(output)
    }

    fn name(&self) -> &'static str {
        "KNeighborsRegressor"
    }
}
