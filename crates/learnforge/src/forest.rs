//! Random forests: bagged CART trees with per-split feature subsampling.

use rand::rngs::StdRng;
use rand::{RngExt, SeedableRng};

use crate::error::{Error, Result};
use crate::pipeline::{Classifier, Regressor};
use crate::table::Table;
use crate::tree::{DecisionTreeClassifier, DecisionTreeRegressor};

const GOLDEN_RATIO: u64 = 0x9E37_79B9_7F4A_7C15;

fn default_classifier_features(features: usize) -> usize {
    let root = (features as f64).sqrt().round() as usize;
    root.max(1).min(features)
}

fn bootstrap_rows(n: usize, rng: &mut StdRng) -> Vec<usize> {
    (0..n).map(|_| rng.random_range(0..n)).collect()
}

/// A bagged forest of classification trees.
///
/// Bootstrap sampling and feature subsampling are seeded, so two forests with
/// the same seed produce identical trees — including when the `parallel` feature
/// spreads training over `rayon` threads (results are collected in tree order).
///
/// # Examples
///
/// ```
/// use learnforge::prelude::*;
///
/// let table = Table::from_csv_str(
///     "x,y\n0,0\n1,0\n2,0\n3,0\n10,1\n11,1\n12,1\n13,1",
/// )
/// .unwrap();
/// let (x, y) = table.split_target("y").unwrap();
/// let mut forest = RandomForestClassifier::new()
///     .n_estimators(25)
///     .random_state(42);
/// forest.fit(&x, &y).unwrap();
/// assert!(metrics::accuracy(&y, &forest.predict(&x).unwrap()) > 0.99);
/// ```
#[derive(Clone, Debug)]
pub struct RandomForestClassifier {
    n_estimators: usize,
    max_depth: Option<usize>,
    min_samples_leaf: usize,
    max_features: Option<usize>,
    seed: u64,
    trees: Vec<DecisionTreeClassifier>,
    n_classes: usize,
    n_features: usize,
}

impl Default for RandomForestClassifier {
    fn default() -> Self {
        Self {
            n_estimators: 100,
            max_depth: None,
            min_samples_leaf: 1,
            max_features: None,
            seed: 42,
            trees: Vec::new(),
            n_classes: 0,
            n_features: 0,
        }
    }
}

impl RandomForestClassifier {
    /// Creates a forest with 100 trees.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Number of trees.
    #[must_use]
    pub fn n_estimators(mut self, count: usize) -> Self {
        self.n_estimators = count.max(1);
        self
    }

    /// Limits each tree's depth.
    #[must_use]
    pub fn max_depth(mut self, depth: usize) -> Self {
        self.max_depth = Some(depth.max(1));
        self
    }

    /// Minimum samples per leaf.
    #[must_use]
    pub fn min_samples_leaf(mut self, minimum: usize) -> Self {
        self.min_samples_leaf = minimum.max(1);
        self
    }

    /// Features considered per split (defaults to `sqrt(n_features)`).
    #[must_use]
    pub fn max_features(mut self, count: usize) -> Self {
        self.max_features = Some(count.max(1));
        self
    }

    /// Seed for bootstrap sampling and feature subsampling.
    #[must_use]
    pub fn random_state(mut self, seed: u64) -> Self {
        self.seed = seed;
        self
    }

    fn grow(
        &self,
        x: &Table,
        y: &[usize],
        index: usize,
        limit: usize,
    ) -> Result<DecisionTreeClassifier> {
        let n = x.n_rows();
        let mut rng = StdRng::seed_from_u64(
            self.seed
                .wrapping_add((index as u64 + 1).wrapping_mul(GOLDEN_RATIO)),
        );
        for _ in 0..10 {
            let rows = bootstrap_rows(n, &mut rng);
            let x_boot = x.take_rows(&rows)?;
            let y_boot: Vec<usize> = rows.iter().map(|&row| y[row]).collect();
            let mut tree = DecisionTreeClassifier::new()
                .min_samples_leaf(self.min_samples_leaf)
                .max_features(limit)
                .random_state(self.seed ^ (index as u64));
            if let Some(depth) = self.max_depth {
                tree = tree.max_depth(depth);
            }
            match tree.fit(&x_boot, &y_boot) {
                Ok(()) => return Ok(tree),
                // A single-class bootstrap happens with tiny datasets; retry.
                Err(Error::NotEnoughClasses { .. }) => {}
                Err(other) => return Err(other),
            }
        }
        // Degenerate bootstrap (a single class many times in a row): fall back to
        // the full training set so the tree is still defined.
        let mut tree = DecisionTreeClassifier::new()
            .min_samples_leaf(self.min_samples_leaf)
            .max_features(limit)
            .random_state(self.seed ^ (index as u64));
        if let Some(depth) = self.max_depth {
            tree = tree.max_depth(depth);
        }
        tree.fit(x, y)?;
        Ok(tree)
    }
}

impl Classifier for RandomForestClassifier {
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
        if distinct < 2 || distinct != n_classes {
            return Err(Error::NotEnoughClasses { found: distinct });
        }
        let limit = self
            .max_features
            .unwrap_or_else(|| default_classifier_features(x.n_cols()))
            .min(x.n_cols());

        #[cfg(feature = "parallel")]
        let trees: Vec<DecisionTreeClassifier> = {
            use rayon::prelude::*;
            (0..self.n_estimators)
                .into_par_iter()
                .map(|index| self.grow(x, y, index, limit))
                .collect::<Result<Vec<_>>>()?
        };
        #[cfg(not(feature = "parallel"))]
        let trees: Vec<DecisionTreeClassifier> = {
            let mut grown = Vec::with_capacity(self.n_estimators);
            for index in 0..self.n_estimators {
                grown.push(self.grow(x, y, index, limit)?);
            }
            grown
        };

        self.trees = trees;
        self.n_classes = n_classes;
        self.n_features = x.n_cols();
        Ok(())
    }

    fn predict(&self, x: &Table) -> Result<Vec<usize>> {
        let probabilities = self.predict_proba(x)?;
        Ok(probabilities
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
        if self.trees.is_empty() {
            return Err(Error::NotFitted);
        }
        if x.n_cols() != self.n_features {
            return Err(Error::DimensionMismatch {
                expected: self.n_features,
                found: x.n_cols(),
            });
        }
        let mut totals = vec![vec![0.0; self.n_classes]; x.n_rows()];
        for tree in &self.trees {
            let probabilities = tree.predict_proba(x)?;
            for (row, values) in probabilities.iter().enumerate() {
                for (class, value) in values.iter().enumerate() {
                    totals[row][class] += value;
                }
            }
        }
        let count = self.trees.len() as f64;
        for row in &mut totals {
            for value in row.iter_mut() {
                *value /= count;
            }
        }
        Ok(totals)
    }

    fn n_classes(&self) -> usize {
        self.n_classes
    }

    fn name(&self) -> &'static str {
        "RandomForestClassifier"
    }
}

/// A bagged forest of regression trees.
#[derive(Clone, Debug)]
pub struct RandomForestRegressor {
    n_estimators: usize,
    max_depth: Option<usize>,
    min_samples_leaf: usize,
    max_features: Option<usize>,
    seed: u64,
    trees: Vec<DecisionTreeRegressor>,
    n_features: usize,
}

impl Default for RandomForestRegressor {
    fn default() -> Self {
        Self {
            n_estimators: 100,
            max_depth: None,
            min_samples_leaf: 1,
            max_features: None,
            seed: 42,
            trees: Vec::new(),
            n_features: 0,
        }
    }
}

impl RandomForestRegressor {
    /// Creates a forest with 100 trees.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Number of trees.
    #[must_use]
    pub fn n_estimators(mut self, count: usize) -> Self {
        self.n_estimators = count.max(1);
        self
    }

    /// Limits each tree's depth.
    #[must_use]
    pub fn max_depth(mut self, depth: usize) -> Self {
        self.max_depth = Some(depth.max(1));
        self
    }

    /// Minimum samples per leaf.
    #[must_use]
    pub fn min_samples_leaf(mut self, minimum: usize) -> Self {
        self.min_samples_leaf = minimum.max(1);
        self
    }

    /// Features considered per split (defaults to all).
    #[must_use]
    pub fn max_features(mut self, count: usize) -> Self {
        self.max_features = Some(count.max(1));
        self
    }

    /// Seed for bootstrap sampling and feature subsampling.
    #[must_use]
    pub fn random_state(mut self, seed: u64) -> Self {
        self.seed = seed;
        self
    }

    fn grow(
        &self,
        x: &Table,
        y: &[f64],
        index: usize,
        limit: usize,
    ) -> Result<DecisionTreeRegressor> {
        let n = x.n_rows();
        let mut rng = StdRng::seed_from_u64(
            self.seed
                .wrapping_add((index as u64 + 1).wrapping_mul(GOLDEN_RATIO)),
        );
        let rows = bootstrap_rows(n, &mut rng);
        let x_boot = x.take_rows(&rows)?;
        let y_boot: Vec<f64> = rows.iter().map(|&row| y[row]).collect();
        let mut tree = DecisionTreeRegressor::new()
            .min_samples_leaf(self.min_samples_leaf)
            .max_features(limit)
            .random_state(self.seed ^ (index as u64));
        if let Some(depth) = self.max_depth {
            tree = tree.max_depth(depth);
        }
        tree.fit(&x_boot, &y_boot)?;
        Ok(tree)
    }
}

impl Regressor for RandomForestRegressor {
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
        let limit = self.max_features.unwrap_or(x.n_cols()).min(x.n_cols());

        #[cfg(feature = "parallel")]
        let trees: Vec<DecisionTreeRegressor> = {
            use rayon::prelude::*;
            (0..self.n_estimators)
                .into_par_iter()
                .map(|index| self.grow(x, y, index, limit))
                .collect::<Result<Vec<_>>>()?
        };
        #[cfg(not(feature = "parallel"))]
        let trees: Vec<DecisionTreeRegressor> = {
            let mut grown = Vec::with_capacity(self.n_estimators);
            for index in 0..self.n_estimators {
                grown.push(self.grow(x, y, index, limit)?);
            }
            grown
        };

        self.trees = trees;
        self.n_features = x.n_cols();
        Ok(())
    }

    fn predict(&self, x: &Table) -> Result<Vec<f64>> {
        if self.trees.is_empty() {
            return Err(Error::NotFitted);
        }
        if x.n_cols() != self.n_features {
            return Err(Error::DimensionMismatch {
                expected: self.n_features,
                found: x.n_cols(),
            });
        }
        let mut predictions = vec![0.0; x.n_rows()];
        for tree in &self.trees {
            let values = tree.predict(x)?;
            for (row, value) in values.iter().enumerate() {
                predictions[row] += value;
            }
        }
        let count = self.trees.len() as f64;
        for value in &mut predictions {
            *value /= count;
        }
        Ok(predictions)
    }

    fn name(&self) -> &'static str {
        "RandomForestRegressor"
    }
}
