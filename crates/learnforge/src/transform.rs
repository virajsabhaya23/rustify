//! Transformers: the `fit`/`transform` half of the scikit-learn shape.

use std::cmp::Ordering;

use nalgebra::DMatrix;

use crate::error::{Error, Result};
use crate::table::Table;

/// A fitted data transformation.
///
/// Implementors learn their state in [`Transformer::fit`] and apply it in
/// [`Transformer::transform`]. `transform` must be pure: calling it twice on the
/// same input yields the same output, and it never mutates the fitted state.
///
/// `Send + Sync` is part of the contract so a fitted pipeline can be cloned into
/// worker threads by [`crate::GridSearch`].
pub trait Transformer: Send + Sync {
    /// Learns the transformation from `table`.
    ///
    /// # Errors
    ///
    /// Returns an error for empty input, non-finite values or invalid state.
    fn fit(&mut self, table: &Table) -> Result<()>;

    /// Applies the learned transformation.
    ///
    /// # Errors
    ///
    /// Returns [`Error::NotFitted`] before `fit`, or a shape error when the
    /// table's columns do not match the fitted state.
    fn transform(&self, table: &Table) -> Result<Table>;

    /// Fits and transforms in one step.
    ///
    /// # Errors
    ///
    /// Propagates [`Transformer::fit`] and [`Transformer::transform`] errors.
    fn fit_transform(&mut self, table: &Table) -> Result<Table> {
        self.fit(table)?;
        self.transform(table)
    }

    /// Clones the transformer into a boxed trait object.
    fn clone_box(&self) -> Box<dyn Transformer>;

    /// A stable, human-readable name used in diagnostics and grid search.
    fn name(&self) -> &'static str;
}

impl Clone for Box<dyn Transformer> {
    fn clone(&self) -> Self {
        self.clone_box()
    }
}

fn validate_shape(table: &Table, expected_columns: usize) -> Result<()> {
    if table.n_cols() != expected_columns {
        return Err(Error::DimensionMismatch {
            expected: expected_columns,
            found: table.n_cols(),
        });
    }
    Ok(())
}

fn median(values: &[f64]) -> f64 {
    if values.is_empty() {
        return 0.0;
    }
    let mut sorted = values.to_vec();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(Ordering::Equal));
    let middle = sorted.len() / 2;
    if sorted.len() % 2 == 0 {
        f64::midpoint(sorted[middle - 1], sorted[middle])
    } else {
        sorted[middle]
    }
}

/// Standardises each feature to zero mean and unit variance.
///
/// # Examples
///
/// ```
/// use learnforge::{StandardScaler, Table, Transformer};
///
/// let table = Table::from_csv_str("x\n1\n2\n3").unwrap();
/// let mut scaler = StandardScaler::default();
/// let scaled = scaler.fit_transform(&table).unwrap();
/// assert!((scaled.column("x").unwrap()[1]).abs() < 1e-12);
/// ```
#[derive(Clone, Debug)]
pub struct StandardScaler {
    with_mean: bool,
    with_std: bool,
    mean: Vec<f64>,
    scale: Vec<f64>,
    fitted: bool,
}

impl Default for StandardScaler {
    fn default() -> Self {
        Self {
            with_mean: true,
            with_std: true,
            mean: Vec::new(),
            scale: Vec::new(),
            fitted: false,
        }
    }
}

impl StandardScaler {
    /// Creates a scaler that centres and scales.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Enables or disables centring.
    #[must_use]
    pub fn with_mean(mut self, enabled: bool) -> Self {
        self.with_mean = enabled;
        self
    }

    /// Enables or disables scaling to unit variance.
    #[must_use]
    pub fn with_std(mut self, enabled: bool) -> Self {
        self.with_std = enabled;
        self
    }

    /// Per-feature means learned during `fit`.
    #[must_use]
    pub fn mean(&self) -> &[f64] {
        &self.mean
    }

    /// Per-feature divisors learned during `fit` (never zero).
    #[must_use]
    pub fn scale(&self) -> &[f64] {
        &self.scale
    }

    /// Undoes [`Transformer::transform`].
    ///
    /// # Errors
    ///
    /// Returns [`Error::NotFitted`] or a shape error.
    pub fn inverse_transform(&self, table: &Table) -> Result<Table> {
        if !self.fitted {
            return Err(Error::NotFitted);
        }
        validate_shape(table, self.mean.len())?;
        let columns = table
            .iter()
            .enumerate()
            .map(|(index, (_, column))| {
                column
                    .iter()
                    .map(|value| value * self.scale[index] + self.mean[index])
                    .collect()
            })
            .collect();
        Table::new(table.names().to_vec(), columns)
    }
}

impl Transformer for StandardScaler {
    fn fit(&mut self, table: &Table) -> Result<()> {
        if table.n_rows() == 0 {
            return Err(Error::EmptyData);
        }
        table.validate_finite()?;
        let n = table.n_rows() as f64;
        self.mean = Vec::with_capacity(table.n_cols());
        self.scale = Vec::with_capacity(table.n_cols());
        for (_, column) in table.iter() {
            let mean = column.iter().sum::<f64>() / n;
            let variance = column
                .iter()
                .map(|value| {
                    let delta = value - mean;
                    delta * delta
                })
                .sum::<f64>()
                / n;
            let std_dev = variance.sqrt();
            self.mean.push(if self.with_mean { mean } else { 0.0 });
            self.scale.push(if self.with_std && std_dev > 0.0 {
                std_dev
            } else {
                1.0
            });
        }
        self.fitted = true;
        Ok(())
    }

    fn transform(&self, table: &Table) -> Result<Table> {
        if !self.fitted {
            return Err(Error::NotFitted);
        }
        validate_shape(table, self.mean.len())?;
        table.validate_finite()?;
        let columns = table
            .iter()
            .enumerate()
            .map(|(index, (_, column))| {
                column
                    .iter()
                    .map(|value| (value - self.mean[index]) / self.scale[index])
                    .collect()
            })
            .collect();
        Table::new(table.names().to_vec(), columns)
    }

    fn clone_box(&self) -> Box<dyn Transformer> {
        Box::new(self.clone())
    }

    fn name(&self) -> &'static str {
        "StandardScaler"
    }
}

/// Scales each feature to a fixed range, `[0, 1]` by default.
#[derive(Clone, Debug)]
pub struct MinMaxScaler {
    range_min: f64,
    range_max: f64,
    data_min: Vec<f64>,
    scale: Vec<f64>,
    offset: Vec<f64>,
    fitted: bool,
}

impl Default for MinMaxScaler {
    fn default() -> Self {
        Self {
            range_min: 0.0,
            range_max: 1.0,
            data_min: Vec::new(),
            scale: Vec::new(),
            offset: Vec::new(),
            fitted: false,
        }
    }
}

impl MinMaxScaler {
    /// Creates a scaler targeting `[0, 1]`.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Targets `[range_min, range_max]`.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidParameter`] when the range is empty or reversed.
    pub fn with_range(range_min: f64, range_max: f64) -> Result<Self> {
        if !(range_min.is_finite() && range_max.is_finite()) || range_min >= range_max {
            return Err(Error::InvalidParameter(format!(
                "feature range must satisfy min < max, got [{range_min}, {range_max}]"
            )));
        }
        Ok(Self {
            range_min,
            range_max,
            ..Self::default()
        })
    }

    /// Per-feature minima observed during `fit`.
    #[must_use]
    pub fn data_min(&self) -> &[f64] {
        &self.data_min
    }

    /// Undoes [`Transformer::transform`].
    ///
    /// # Errors
    ///
    /// Returns [`Error::NotFitted`] or a shape error.
    pub fn inverse_transform(&self, table: &Table) -> Result<Table> {
        if !self.fitted {
            return Err(Error::NotFitted);
        }
        validate_shape(table, self.data_min.len())?;
        let columns = table
            .iter()
            .enumerate()
            .map(|(index, (_, column))| {
                column
                    .iter()
                    .map(|value| (value - self.offset[index]) / self.scale[index])
                    .collect()
            })
            .collect();
        Table::new(table.names().to_vec(), columns)
    }
}

impl Transformer for MinMaxScaler {
    fn fit(&mut self, table: &Table) -> Result<()> {
        if table.n_rows() == 0 {
            return Err(Error::EmptyData);
        }
        table.validate_finite()?;
        let span = self.range_max - self.range_min;
        self.data_min.clear();
        self.scale.clear();
        self.offset.clear();
        for (_, column) in table.iter() {
            let mut low = f64::INFINITY;
            let mut high = f64::NEG_INFINITY;
            for &value in column {
                low = low.min(value);
                high = high.max(value);
            }
            let width = high - low;
            let scale = if width > 0.0 { span / width } else { 1.0 };
            self.data_min.push(low);
            self.scale.push(scale);
            self.offset.push(self.range_min - low * scale);
        }
        self.fitted = true;
        Ok(())
    }

    fn transform(&self, table: &Table) -> Result<Table> {
        if !self.fitted {
            return Err(Error::NotFitted);
        }
        validate_shape(table, self.data_min.len())?;
        let columns = table
            .iter()
            .enumerate()
            .map(|(index, (_, column))| {
                column
                    .iter()
                    .map(|value| value * self.scale[index] + self.offset[index])
                    .collect()
            })
            .collect();
        Table::new(table.names().to_vec(), columns)
    }

    fn clone_box(&self) -> Box<dyn Transformer> {
        Box::new(self.clone())
    }

    fn name(&self) -> &'static str {
        "MinMaxScaler"
    }
}

/// Scales features using the median and inter-quartile range, which is robust to
/// outliers.
#[derive(Clone, Debug, Default)]
pub struct RobustScaler {
    center: Vec<f64>,
    scale: Vec<f64>,
    fitted: bool,
}

impl RobustScaler {
    /// Creates a robust scaler.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Per-feature medians learned during `fit`.
    #[must_use]
    pub fn center(&self) -> &[f64] {
        &self.center
    }

    /// Per-feature inter-quartile ranges learned during `fit` (never zero).
    #[must_use]
    pub fn scale(&self) -> &[f64] {
        &self.scale
    }
}

fn quantile(sorted: &[f64], q: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let position = q * (sorted.len() - 1) as f64;
    let lower = position.floor() as usize;
    let upper = position.ceil() as usize;
    let weight = position - lower as f64;
    sorted[lower] * (1.0 - weight) + sorted[upper] * weight
}

impl Transformer for RobustScaler {
    fn fit(&mut self, table: &Table) -> Result<()> {
        if table.n_rows() == 0 {
            return Err(Error::EmptyData);
        }
        table.validate_finite()?;
        self.center.clear();
        self.scale.clear();
        for (_, column) in table.iter() {
            let mut sorted = column.to_vec();
            sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(Ordering::Equal));
            let q1 = quantile(&sorted, 0.25);
            let q3 = quantile(&sorted, 0.75);
            let iqr = q3 - q1;
            self.center.push(median(column));
            self.scale.push(if iqr > 0.0 { iqr } else { 1.0 });
        }
        self.fitted = true;
        Ok(())
    }

    fn transform(&self, table: &Table) -> Result<Table> {
        if !self.fitted {
            return Err(Error::NotFitted);
        }
        validate_shape(table, self.center.len())?;
        let columns = table
            .iter()
            .enumerate()
            .map(|(index, (_, column))| {
                column
                    .iter()
                    .map(|value| (value - self.center[index]) / self.scale[index])
                    .collect()
            })
            .collect();
        Table::new(table.names().to_vec(), columns)
    }

    fn clone_box(&self) -> Box<dyn Transformer> {
        Box::new(self.clone())
    }

    fn name(&self) -> &'static str {
        "RobustScaler"
    }
}

/// Expands categorical numeric codes into indicator columns.
///
/// Every category gets a column named `feature=value`; there is no dropped
/// reference level in 0.1.
#[derive(Clone, Debug, Default)]
pub struct OneHotEncoder {
    categories: Vec<Vec<f64>>,
    feature_names: Vec<String>,
    fitted: bool,
}

impl OneHotEncoder {
    /// Creates an encoder.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Categories learned per input column.
    #[must_use]
    pub fn categories(&self) -> &[Vec<f64>] {
        &self.categories
    }
}

impl Transformer for OneHotEncoder {
    fn fit(&mut self, table: &Table) -> Result<()> {
        if table.n_rows() == 0 {
            return Err(Error::EmptyData);
        }
        table.validate_finite()?;
        self.categories.clear();
        self.feature_names = table.names().to_vec();
        for (_, column) in table.iter() {
            let mut unique = column.to_vec();
            unique.sort_by(|a, b| a.partial_cmp(b).unwrap_or(Ordering::Equal));
            unique.dedup();
            self.categories.push(unique);
        }
        self.fitted = true;
        Ok(())
    }

    fn transform(&self, table: &Table) -> Result<Table> {
        if !self.fitted {
            return Err(Error::NotFitted);
        }
        validate_shape(table, self.categories.len())?;
        let mut names = Vec::new();
        let mut columns: Vec<Vec<f64>> = Vec::new();
        for (feature, categories) in self.categories.iter().enumerate() {
            for &category in categories {
                names.push(format!("{}={category}", self.feature_names[feature]));
                columns.push(vec![0.0; table.n_rows()]);
            }
        }
        let mut cursor = 0;
        for (feature, categories) in self.categories.iter().enumerate() {
            let source = table.column_at(feature)?;
            for row in 0..table.n_rows() {
                let position = categories
                    .binary_search_by(|probe| {
                        probe.partial_cmp(&source[row]).unwrap_or(Ordering::Equal)
                    })
                    .map_err(|_| {
                        Error::InvalidParameter(format!(
                            "column {:?} contains unseen category {}",
                            self.feature_names[feature], source[row]
                        ))
                    })?;
                columns[cursor + position][row] = 1.0;
            }
            cursor += categories.len();
        }
        Table::new(names, columns)
    }

    fn clone_box(&self) -> Box<dyn Transformer> {
        Box::new(self.clone())
    }

    fn name(&self) -> &'static str {
        "OneHotEncoder"
    }
}

/// How [`SimpleImputer`] fills missing values.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ImputeStrategy {
    /// Replace with the column mean.
    #[default]
    Mean,
    /// Replace with the column median.
    Median,
    /// Replace with the most frequent value (smallest on ties).
    MostFrequent,
}

/// Replaces `NaN` and infinite values with a per-column statistic.
#[derive(Clone, Debug, Default)]
pub struct SimpleImputer {
    strategy: ImputeStrategy,
    statistics: Vec<f64>,
    fitted: bool,
}

impl SimpleImputer {
    /// Creates an imputer with the given strategy.
    #[must_use]
    pub fn new(strategy: ImputeStrategy) -> Self {
        Self {
            strategy,
            statistics: Vec::new(),
            fitted: false,
        }
    }

    /// Values learned per column.
    #[must_use]
    pub fn statistics(&self) -> &[f64] {
        &self.statistics
    }
}

impl Transformer for SimpleImputer {
    fn fit(&mut self, table: &Table) -> Result<()> {
        if table.n_rows() == 0 {
            return Err(Error::EmptyData);
        }
        self.statistics.clear();
        for (_, column) in table.iter() {
            let observed: Vec<f64> = column
                .iter()
                .copied()
                .filter(|value| value.is_finite())
                .collect();
            let statistic = if observed.is_empty() {
                0.0
            } else {
                match self.strategy {
                    ImputeStrategy::Mean => observed.iter().sum::<f64>() / observed.len() as f64,
                    ImputeStrategy::Median => median(&observed),
                    ImputeStrategy::MostFrequent => {
                        let mut sorted = observed;
                        sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(Ordering::Equal));
                        let mut best = sorted[0];
                        let mut best_count = 0_usize;
                        let mut index = 0_usize;
                        while index < sorted.len() {
                            let mut end = index + 1;
                            while end < sorted.len()
                                && sorted[end].total_cmp(&sorted[index]).is_eq()
                            {
                                end += 1;
                            }
                            if end - index > best_count {
                                best_count = end - index;
                                best = sorted[index];
                            }
                            index = end;
                        }
                        best
                    }
                }
            };
            self.statistics.push(statistic);
        }
        self.fitted = true;
        Ok(())
    }

    fn transform(&self, table: &Table) -> Result<Table> {
        if !self.fitted {
            return Err(Error::NotFitted);
        }
        validate_shape(table, self.statistics.len())?;
        let columns = table
            .iter()
            .enumerate()
            .map(|(index, (_, column))| {
                column
                    .iter()
                    .map(|&value| {
                        if value.is_finite() {
                            value
                        } else {
                            self.statistics[index]
                        }
                    })
                    .collect()
            })
            .collect();
        Table::new(table.names().to_vec(), columns)
    }

    fn clone_box(&self) -> Box<dyn Transformer> {
        Box::new(self.clone())
    }

    fn name(&self) -> &'static str {
        "SimpleImputer"
    }
}

/// Principal component analysis via the eigendecomposition of the covariance.
///
/// For `n` rows and `p` features this costs `O(n p^2)` and never allocates an
/// `n x n` matrix, which is why it is used instead of a full SVD. Components are
/// equivalent to the right singular vectors of the centred data, and their sign
/// is fixed deterministically (largest absolute loading positive).
#[derive(Clone, Debug, Default)]
pub struct Pca {
    n_components: usize,
    mean: Vec<f64>,
    components: Vec<Vec<f64>>,
    explained_variance: Vec<f64>,
    fitted: bool,
}

impl Pca {
    /// Keeps the first `n_components` principal components.
    #[must_use]
    pub fn new(n_components: usize) -> Self {
        Self {
            n_components,
            ..Self::default()
        }
    }

    /// Number of components kept.
    #[must_use]
    pub fn n_components(&self) -> usize {
        self.n_components
    }

    /// Per-feature means learned during `fit`.
    #[must_use]
    pub fn mean(&self) -> &[f64] {
        &self.mean
    }

    /// Component matrix: one row per kept component.
    #[must_use]
    pub fn components(&self) -> &[Vec<f64>] {
        &self.components
    }

    /// Variance explained by each kept component.
    #[must_use]
    pub fn explained_variance(&self) -> &[f64] {
        &self.explained_variance
    }

    /// Projects a table back into feature space.
    ///
    /// # Errors
    ///
    /// Returns [`Error::NotFitted`] or a shape error.
    pub fn inverse_transform(&self, table: &Table) -> Result<Table> {
        if !self.fitted {
            return Err(Error::NotFitted);
        }
        validate_shape(table, self.components.len())?;
        let mut columns = vec![vec![0.0; table.n_rows()]; self.mean.len()];
        for row in 0..table.n_rows() {
            let scores = table.row(row)?;
            for (feature, output) in columns.iter_mut().enumerate() {
                let mut value = self.mean[feature];
                for (component, score) in self.components.iter().zip(&scores) {
                    value += component[feature] * score;
                }
                output[row] = value;
            }
        }
        let names = (0..self.mean.len())
            .map(|index| format!("x{index}"))
            .collect();
        Table::new(names, columns)
    }
}

impl Transformer for Pca {
    fn fit(&mut self, table: &Table) -> Result<()> {
        if table.n_rows() < 2 {
            return Err(Error::EmptyData);
        }
        if self.n_components == 0 {
            return Err(Error::InvalidParameter(
                "n_components must be at least 1".to_string(),
            ));
        }
        table.validate_finite()?;
        let n = table.n_rows() as f64;
        let p = table.n_cols();
        let matrix = table.to_matrix();
        self.mean = (0..p).map(|index| matrix.column(index).sum() / n).collect();
        let mut centered = matrix.clone();
        for index in 0..p {
            let mean = self.mean[index];
            for row in 0..table.n_rows() {
                centered[(row, index)] -= mean;
            }
        }
        let covariance: DMatrix<f64> = (centered.transpose() * &centered) / (n - 1.0);
        let eigen = covariance.symmetric_eigen();
        let mut order: Vec<usize> = (0..p).collect();
        order.sort_by(|&a, &b| {
            eigen.eigenvalues[b]
                .partial_cmp(&eigen.eigenvalues[a])
                .unwrap_or(Ordering::Equal)
                .then(a.cmp(&b))
        });
        let keep = self.n_components.min(p);
        self.components = Vec::with_capacity(keep);
        self.explained_variance = Vec::with_capacity(keep);
        for &source in order.iter().take(keep) {
            let mut component: Vec<f64> = (0..p)
                .map(|row| eigen.eigenvectors[(row, source)])
                .collect();
            let pivot = component
                .iter()
                .enumerate()
                .max_by(|a, b| {
                    a.1.abs()
                        .partial_cmp(&b.1.abs())
                        .unwrap_or(Ordering::Equal)
                        .then(b.0.cmp(&a.0))
                })
                .map_or(0, |(index, _)| index);
            if component[pivot] < 0.0 {
                for value in &mut component {
                    *value = -*value;
                }
            }
            self.components.push(component);
            self.explained_variance
                .push(eigen.eigenvalues[source].max(0.0));
        }
        self.fitted = true;
        Ok(())
    }

    fn transform(&self, table: &Table) -> Result<Table> {
        if !self.fitted {
            return Err(Error::NotFitted);
        }
        validate_shape(table, self.mean.len())?;
        table.validate_finite()?;
        let rows: Vec<Vec<f64>> = (0..table.n_rows())
            .map(|row| table.row(row))
            .collect::<Result<_>>()?;
        let columns: Vec<Vec<f64>> = self
            .components
            .iter()
            .map(|component| {
                rows.iter()
                    .map(|values| {
                        let mut score = 0.0;
                        for (feature, weight) in component.iter().enumerate() {
                            score += (values[feature] - self.mean[feature]) * weight;
                        }
                        score
                    })
                    .collect()
            })
            .collect();
        let names = (1..=self.components.len())
            .map(|index| format!("PC{index}"))
            .collect();
        Table::new(names, columns)
    }

    fn clone_box(&self) -> Box<dyn Transformer> {
        Box::new(self.clone())
    }

    fn name(&self) -> &'static str {
        "Pca"
    }
}

/// Generates polynomial and interaction features up to a given degree.
#[derive(Clone, Debug)]
pub struct PolynomialFeatures {
    degree: usize,
    include_bias: bool,
    interaction_only: bool,
    output_names: Vec<String>,
    terms: Vec<Vec<usize>>,
    fitted: bool,
}

impl PolynomialFeatures {
    /// Creates a degree-2 expansion without a bias column.
    #[must_use]
    pub fn new(degree: usize) -> Self {
        Self {
            degree,
            include_bias: false,
            interaction_only: false,
            output_names: Vec::new(),
            terms: Vec::new(),
            fitted: false,
        }
    }

    /// Adds or removes the constant column.
    #[must_use]
    pub fn include_bias(mut self, include: bool) -> Self {
        self.include_bias = include;
        self
    }

    /// Restricts the expansion to products of distinct features.
    #[must_use]
    pub fn interaction_only(mut self, interaction_only: bool) -> Self {
        self.interaction_only = interaction_only;
        self
    }

    /// Names of the generated columns, in order.
    #[must_use]
    pub fn output_names(&self) -> &[String] {
        &self.output_names
    }
}

fn extend_terms(
    start: usize,
    features: usize,
    remaining: usize,
    interaction_only: bool,
    combination: &mut Vec<usize>,
    terms: &mut Vec<Vec<usize>>,
) {
    if remaining == 0 {
        terms.push(combination.clone());
        return;
    }
    for feature in start..features {
        combination.push(feature);
        let next = if interaction_only {
            feature + 1
        } else {
            feature
        };
        extend_terms(
            next,
            features,
            remaining - 1,
            interaction_only,
            combination,
            terms,
        );
        combination.pop();
    }
}

fn generate_terms(features: usize, degree: usize, interaction_only: bool) -> Vec<Vec<usize>> {
    let mut terms = Vec::new();
    for current_degree in 1..=degree {
        let mut combination = Vec::with_capacity(current_degree);
        extend_terms(
            0,
            features,
            current_degree,
            interaction_only,
            &mut combination,
            &mut terms,
        );
    }
    terms
}

fn term_name(term: &[usize], names: &[String]) -> String {
    let mut parts: Vec<String> = Vec::new();
    let mut index = 0;
    while index < term.len() {
        let mut end = index + 1;
        while end < term.len() && term[end] == term[index] {
            end += 1;
        }
        let power = end - index;
        if power == 1 {
            parts.push(names[term[index]].clone());
        } else {
            parts.push(format!("{}^{power}", names[term[index]]));
        }
        index = end;
    }
    parts.join(" ")
}

impl Transformer for PolynomialFeatures {
    fn fit(&mut self, table: &Table) -> Result<()> {
        if table.n_cols() == 0 {
            return Err(Error::EmptyData);
        }
        if self.degree == 0 {
            return Err(Error::InvalidParameter(
                "degree must be at least 1".to_string(),
            ));
        }
        let features = table.n_cols();
        self.terms = generate_terms(features, self.degree, self.interaction_only);
        self.output_names = self
            .terms
            .iter()
            .map(|term| term_name(term, table.names()))
            .collect();
        if self.include_bias {
            self.output_names.insert(0, "1".to_string());
            self.terms.insert(0, Vec::new());
        }
        self.fitted = true;
        Ok(())
    }

    fn transform(&self, table: &Table) -> Result<Table> {
        if !self.fitted {
            return Err(Error::NotFitted);
        }
        let matrix = table.to_matrix();
        let mut columns = Vec::with_capacity(self.terms.len());
        for term in &self.terms {
            let mut column = vec![1.0; table.n_rows()];
            for row in 0..table.n_rows() {
                let mut value = 1.0;
                for &feature in term {
                    value *= matrix[(row, feature)];
                }
                column[row] = value;
            }
            columns.push(column);
        }
        Table::new(self.output_names.clone(), columns)
    }

    fn clone_box(&self) -> Box<dyn Transformer> {
        Box::new(self.clone())
    }

    fn name(&self) -> &'static str {
        "PolynomialFeatures"
    }
}

/// Drops features whose variance is at or below a threshold.
#[derive(Clone, Debug, Default)]
pub struct VarianceThreshold {
    threshold: f64,
    keep: Vec<usize>,
    fitted: bool,
}

impl VarianceThreshold {
    /// Creates a selector with the given threshold (default `0.0`).
    #[must_use]
    pub fn new(threshold: f64) -> Self {
        Self {
            threshold,
            keep: Vec::new(),
            fitted: false,
        }
    }

    /// Indices of the retained columns.
    #[must_use]
    pub fn kept_indices(&self) -> &[usize] {
        &self.keep
    }
}

impl Transformer for VarianceThreshold {
    fn fit(&mut self, table: &Table) -> Result<()> {
        if table.n_rows() == 0 {
            return Err(Error::EmptyData);
        }
        table.validate_finite()?;
        let n = table.n_rows() as f64;
        self.keep.clear();
        for (index, (_, column)) in table.iter().enumerate() {
            let mean = column.iter().sum::<f64>() / n;
            let variance = column
                .iter()
                .map(|value| {
                    let delta = value - mean;
                    delta * delta
                })
                .sum::<f64>()
                / n;
            if variance > self.threshold {
                self.keep.push(index);
            }
        }
        self.fitted = true;
        Ok(())
    }

    fn transform(&self, table: &Table) -> Result<Table> {
        if !self.fitted {
            return Err(Error::NotFitted);
        }
        validate_shape(table, table.n_cols())?;
        let mut names = Vec::with_capacity(self.keep.len());
        let mut columns = Vec::with_capacity(self.keep.len());
        for &index in &self.keep {
            names.push(table.names()[index].clone());
            columns.push(table.column_at(index)?.to_vec());
        }
        Table::new(names, columns)
    }

    fn clone_box(&self) -> Box<dyn Transformer> {
        Box::new(self.clone())
    }

    fn name(&self) -> &'static str {
        "VarianceThreshold"
    }
}
