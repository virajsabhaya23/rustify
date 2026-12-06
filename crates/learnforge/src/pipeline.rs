//! Estimator traits and the `Pipeline` composition layer.

use crate::error::{Error, Result};
use crate::table::Table;

pub use crate::transform::Transformer;

/// Placeholder type parameter for a [`Pipeline`] that has no final estimator yet.
#[derive(Clone, Copy, Debug, Default)]
pub struct Unset;

/// A supervised classifier over `usize` labels in `0..n_classes`.
pub trait Classifier: Clone {
    /// Fits the model.
    ///
    /// # Errors
    ///
    /// Returns an error for empty input, mismatched lengths, non-finite values
    /// or a target with too few classes.
    fn fit(&mut self, x: &Table, y: &[usize]) -> Result<()>;

    /// Predicts class labels.
    ///
    /// # Errors
    ///
    /// Returns [`Error::NotFitted`] or a shape error.
    fn predict(&self, x: &Table) -> Result<Vec<usize>>;

    /// Predicts class probabilities, one row per sample.
    ///
    /// # Errors
    ///
    /// Returns [`Error::NotFitted`] or a shape error.
    fn predict_proba(&self, x: &Table) -> Result<Vec<Vec<f64>>>;

    /// Number of classes seen during `fit` (0 before fitting).
    fn n_classes(&self) -> usize;

    /// A stable, human-readable name.
    fn name(&self) -> &'static str;
}

/// A supervised regressor over continuous targets.
pub trait Regressor: Clone {
    /// Fits the model.
    ///
    /// # Errors
    ///
    /// Returns an error for empty input, mismatched lengths or non-finite values.
    fn fit(&mut self, x: &Table, y: &[f64]) -> Result<()>;

    /// Predicts continuous targets.
    ///
    /// # Errors
    ///
    /// Returns [`Error::NotFitted`] or a shape error.
    fn predict(&self, x: &Table) -> Result<Vec<f64>>;

    /// A stable, human-readable name.
    fn name(&self) -> &'static str;
}

/// A chain of transformers followed by a classifier.
///
/// Build one with [`Pipeline::new`], [`Pipeline::transform`] and
/// [`Pipeline::classify`]. Every transformer is fitted on the training fold only,
/// which is what makes [`crate::cross_val_score`] leakage-free.
///
/// # Examples
///
/// ```
/// use learnforge::prelude::*;
///
/// let table = Table::from_csv_str("x,y\n0,0\n1,0\n10,1\n11,1").unwrap();
/// let (x, y) = table.split_target("y").unwrap();
/// let mut model = Pipeline::new()
///     .transform(StandardScaler::default())
///     .classify(LogisticRegression::default());
/// model.fit(&x, &y).unwrap();
/// assert!(learnforge::metrics::accuracy(&y, &model.predict(&x).unwrap()) >= 0.99);
/// ```
#[derive(Clone)]
pub struct Pipeline<E = Unset> {
    steps: Vec<Box<dyn Transformer>>,
    estimator: E,
}

impl<E> std::fmt::Debug for Pipeline<E> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Pipeline")
            .field("steps", &self.step_names())
            .finish_non_exhaustive()
    }
}

impl Pipeline<Unset> {
    /// Creates an empty pipeline.
    #[must_use]
    pub fn new() -> Self {
        Self {
            steps: Vec::new(),
            estimator: Unset,
        }
    }

    /// Appends a transformer.
    #[must_use]
    pub fn transform<T: Transformer + 'static>(mut self, transformer: T) -> Self {
        self.steps.push(Box::new(transformer));
        self
    }

    /// Terminates the pipeline with a classifier.
    #[must_use]
    pub fn classify<C: Classifier + 'static>(self, estimator: C) -> Pipeline<C> {
        Pipeline {
            steps: self.steps,
            estimator,
        }
    }

    /// Terminates the pipeline with a regressor.
    #[must_use]
    pub fn regress<R: Regressor + 'static>(self, estimator: R) -> RegPipeline<R> {
        RegPipeline {
            steps: self.steps,
            estimator,
        }
    }
}

impl Default for Pipeline<Unset> {
    fn default() -> Self {
        Self::new()
    }
}

impl<E> Pipeline<E> {
    /// Names of the transformer steps, in order.
    #[must_use]
    pub fn step_names(&self) -> Vec<&'static str> {
        self.steps.iter().map(|step| step.name()).collect()
    }

    /// Number of transformer steps.
    #[must_use]
    pub fn n_steps(&self) -> usize {
        self.steps.len()
    }
}

impl<E: Classifier> Pipeline<E> {
    /// Fits every transformer, then the final estimator.
    ///
    /// # Errors
    ///
    /// Propagates transformer and estimator errors.
    pub fn fit(&mut self, x: &Table, y: &[usize]) -> Result<()> {
        if y.len() != x.n_rows() {
            return Err(Error::DimensionMismatch {
                expected: x.n_rows(),
                found: y.len(),
            });
        }
        let mut current = x.clone();
        for step in &mut self.steps {
            current = step.fit_transform(&current)?;
        }
        self.estimator.fit(&current, y)
    }

    /// Applies every fitted transformer, then predicts.
    ///
    /// # Errors
    ///
    /// Propagates transformer and estimator errors.
    pub fn predict(&self, x: &Table) -> Result<Vec<usize>> {
        let transformed = self.apply(x)?;
        self.estimator.predict(&transformed)
    }

    /// Applies every fitted transformer, then predicts probabilities.
    ///
    /// # Errors
    ///
    /// Propagates transformer and estimator errors.
    pub fn predict_proba(&self, x: &Table) -> Result<Vec<Vec<f64>>> {
        let transformed = self.apply(x)?;
        self.estimator.predict_proba(&transformed)
    }

    /// The final estimator, once fitted.
    #[must_use]
    pub fn estimator(&self) -> &E {
        &self.estimator
    }

    fn apply(&self, x: &Table) -> Result<Table> {
        let mut current = x.clone();
        for step in &self.steps {
            current = step.transform(&current)?;
        }
        Ok(current)
    }
}

impl<E: Classifier> Classifier for Pipeline<E> {
    fn fit(&mut self, x: &Table, y: &[usize]) -> Result<()> {
        Self::fit(self, x, y)
    }

    fn predict(&self, x: &Table) -> Result<Vec<usize>> {
        Self::predict(self, x)
    }

    fn predict_proba(&self, x: &Table) -> Result<Vec<Vec<f64>>> {
        Self::predict_proba(self, x)
    }

    fn n_classes(&self) -> usize {
        self.estimator.n_classes()
    }

    fn name(&self) -> &'static str {
        "Pipeline"
    }
}

/// A chain of transformers followed by a regressor.
#[derive(Clone)]
pub struct RegPipeline<R> {
    steps: Vec<Box<dyn Transformer>>,
    estimator: R,
}

impl<R> std::fmt::Debug for RegPipeline<R> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RegPipeline")
            .field(
                "steps",
                &self
                    .steps
                    .iter()
                    .map(|step| step.name())
                    .collect::<Vec<_>>(),
            )
            .finish_non_exhaustive()
    }
}

impl<R> RegPipeline<R> {
    /// Names of the transformer steps, in order.
    #[must_use]
    pub fn step_names(&self) -> Vec<&'static str> {
        self.steps.iter().map(|step| step.name()).collect()
    }
}

impl<R: Regressor> RegPipeline<R> {
    /// Fits every transformer, then the final estimator.
    ///
    /// # Errors
    ///
    /// Propagates transformer and estimator errors.
    pub fn fit(&mut self, x: &Table, y: &[f64]) -> Result<()> {
        if y.len() != x.n_rows() {
            return Err(Error::DimensionMismatch {
                expected: x.n_rows(),
                found: y.len(),
            });
        }
        let mut current = x.clone();
        for step in &mut self.steps {
            current = step.fit_transform(&current)?;
        }
        self.estimator.fit(&current, y)
    }

    /// Applies every fitted transformer, then predicts.
    ///
    /// # Errors
    ///
    /// Propagates transformer and estimator errors.
    pub fn predict(&self, x: &Table) -> Result<Vec<f64>> {
        let mut current = x.clone();
        for step in &self.steps {
            current = step.transform(&current)?;
        }
        self.estimator.predict(&current)
    }

    /// The final estimator.
    #[must_use]
    pub fn estimator(&self) -> &R {
        &self.estimator
    }
}

impl<R: Regressor> Regressor for RegPipeline<R> {
    fn fit(&mut self, x: &Table, y: &[f64]) -> Result<()> {
        Self::fit(self, x, y)
    }

    fn predict(&self, x: &Table) -> Result<Vec<f64>> {
        Self::predict(self, x)
    }

    fn name(&self) -> &'static str {
        "RegPipeline"
    }
}
