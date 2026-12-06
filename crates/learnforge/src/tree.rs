//! CART decision trees with deterministic tie-breaking.

use std::cmp::Ordering;

use rand::rngs::StdRng;
use rand::{RngExt, SeedableRng};

use crate::error::{Error, Result};
use crate::pipeline::{Classifier, Regressor};
use crate::table::Table;

/// Splitting criterion.
///
/// `Gini` and `Entropy` apply to classification; `SquaredError` applies to
/// regression.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Criterion {
    /// Gini impurity (classification).
    #[default]
    Gini,
    /// Shannon entropy in nats (classification).
    Entropy,
    /// Mean squared error (regression).
    SquaredError,
}

#[derive(Clone, Debug)]
enum Node {
    Leaf {
        value: f64,
        proba: Vec<f64>,
    },
    Split {
        feature: usize,
        threshold: f64,
        left: Box<Node>,
        right: Box<Node>,
    },
}

impl Node {
    fn predict(&self, row: &[f64]) -> (f64, &[f64]) {
        match self {
            Self::Leaf { value, proba } => (*value, proba),
            Self::Split {
                feature,
                threshold,
                left,
                right,
            } => {
                if row[*feature] <= *threshold {
                    left.predict(row)
                } else {
                    right.predict(row)
                }
            }
        }
    }

    fn depth(&self) -> usize {
        match self {
            Self::Leaf { .. } => 1,
            Self::Split { left, right, .. } => 1 + left.depth().max(right.depth()),
        }
    }
}

/// Hard recursion cap so a pathological split sequence cannot overflow the
/// stack. Trees that hit it stop growing.
const HARD_MAX_DEPTH: usize = 128;

fn gini(counts: &[f64], total: f64) -> f64 {
    if total <= 0.0 {
        return 0.0;
    }
    let mut sum = 0.0;
    for &count in counts {
        let probability = count / total;
        sum += probability * probability;
    }
    1.0 - sum
}

fn entropy(counts: &[f64], total: f64) -> f64 {
    if total <= 0.0 {
        return 0.0;
    }
    let mut sum = 0.0;
    for &count in counts {
        if count > 0.0 {
            let probability = count / total;
            sum -= probability * probability.ln();
        }
    }
    sum
}

fn class_impurity(criterion: Criterion, counts: &[f64], total: f64) -> f64 {
    match criterion {
        Criterion::Entropy => entropy(counts, total),
        _ => gini(counts, total),
    }
}

fn sort_orders(values: &[Vec<f64>], n_rows: usize) -> Vec<Vec<usize>> {
    values
        .iter()
        .map(|column| {
            let mut order: Vec<usize> = (0..n_rows).collect();
            order.sort_by(|&a, &b| {
                column[a]
                    .partial_cmp(&column[b])
                    .unwrap_or(Ordering::Equal)
                    .then(a.cmp(&b))
            });
            order
        })
        .collect()
}

fn feature_subset(features: usize, limit: Option<usize>, rng: &mut StdRng) -> Vec<usize> {
    let mut all: Vec<usize> = (0..features).collect();
    let take = limit.unwrap_or(features).min(features);
    for index in 0..take {
        let swap_with = rng.random_range(index..features);
        all.swap(index, swap_with);
    }
    all.truncate(take);
    all.sort_unstable();
    all
}

struct Split {
    feature: usize,
    threshold: f64,
    impurity: f64,
}

fn midpoint(low: f64, high: f64) -> f64 {
    low + (high - low) * 0.5
}

/// Shared hyper-parameters for both tree variants.
#[derive(Clone, Debug)]
struct TreeParams {
    max_depth: Option<usize>,
    min_samples_leaf: usize,
    min_samples_split: usize,
    max_features: Option<usize>,
    seed: u64,
}

fn validate_params(params: &TreeParams) -> Result<()> {
    if params.min_samples_leaf == 0 {
        return Err(Error::InvalidParameter(
            "min_samples_leaf must be at least 1".to_string(),
        ));
    }
    if params.min_samples_split < 2 {
        return Err(Error::InvalidParameter(
            "min_samples_split must be at least 2".to_string(),
        ));
    }
    Ok(())
}

/// A CART classification tree.
#[derive(Clone, Debug)]
pub struct DecisionTreeClassifier {
    params: TreeParams,
    criterion: Criterion,
    root: Option<Node>,
    n_classes: usize,
    n_features: usize,
}

impl Default for DecisionTreeClassifier {
    fn default() -> Self {
        Self {
            params: TreeParams {
                max_depth: None,
                min_samples_leaf: 1,
                min_samples_split: 2,
                max_features: None,
                seed: 0,
            },
            criterion: Criterion::Gini,
            root: None,
            n_classes: 0,
            n_features: 0,
        }
    }
}

impl DecisionTreeClassifier {
    /// Creates an unlimited-depth tree using Gini impurity.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Limits the tree depth.
    #[must_use]
    pub fn max_depth(mut self, depth: usize) -> Self {
        self.params.max_depth = Some(depth.max(1));
        self
    }

    /// Sets the minimum number of samples in a leaf.
    #[must_use]
    pub fn min_samples_leaf(mut self, minimum: usize) -> Self {
        self.params.min_samples_leaf = minimum.max(1);
        self
    }

    /// Sets the minimum number of samples required to consider a split.
    #[must_use]
    pub fn min_samples_split(mut self, minimum: usize) -> Self {
        self.params.min_samples_split = minimum.max(2);
        self
    }

    /// Considers at most `count` randomly chosen features at each split.
    #[must_use]
    pub fn max_features(mut self, count: usize) -> Self {
        self.params.max_features = Some(count.max(1));
        self
    }

    /// Sets the splitting criterion (`Gini` or `Entropy`).
    #[must_use]
    pub fn criterion(mut self, criterion: Criterion) -> Self {
        self.criterion = criterion;
        self
    }

    /// Sets the RNG seed used for feature subsampling.
    #[must_use]
    pub fn random_state(mut self, seed: u64) -> Self {
        self.params.seed = seed;
        self
    }

    /// Depth of the fitted tree (0 before fitting).
    #[must_use]
    pub fn depth(&self) -> usize {
        self.root.as_ref().map_or(0, Node::depth)
    }

    /// Number of leaves in the fitted tree.
    #[must_use]
    pub fn n_leaves(&self) -> usize {
        fn count(node: &Node) -> usize {
            match node {
                Node::Leaf { .. } => 1,
                Node::Split { left, right, .. } => count(left) + count(right),
            }
        }
        self.root.as_ref().map_or(0, count)
    }
}

type FeatureValues = Vec<Vec<f64>>;

#[allow(clippy::too_many_arguments)]
fn best_split_classifier(
    orders: &[Vec<usize>],
    columns: &FeatureValues,
    in_node: &[bool],
    y: &[usize],
    n_classes: usize,
    criterion: Criterion,
    min_samples_leaf: usize,
    features: &[usize],
) -> Option<Split> {
    let mut total_count = 0_usize;
    let mut totals = vec![0.0; n_classes];
    for (row, &flag) in in_node.iter().enumerate() {
        if flag {
            total_count += 1;
            totals[y[row]] += 1.0;
        }
    }
    if total_count < 2 * min_samples_leaf {
        return None;
    }
    let parent_impurity = class_impurity(criterion, &totals, total_count as f64);
    let mut best: Option<Split> = None;
    let mut left_counts = vec![0.0; n_classes];
    let mut sequence: Vec<usize> = Vec::with_capacity(total_count);
    for &feature in features {
        sequence.clear();
        sequence.extend(orders[feature].iter().copied().filter(|&row| in_node[row]));
        if sequence.len() < 2 * min_samples_leaf {
            continue;
        }
        left_counts.fill(0.0);
        for (position, &row) in sequence.iter().enumerate() {
            left_counts[y[row]] += 1.0;
            let left_total = position + 1;
            if left_total < min_samples_leaf || total_count - left_total < min_samples_leaf {
                continue;
            }
            let current_value = columns[feature][row];
            let next_row = sequence[position + 1];
            let next_value = columns[feature][next_row];
            if current_value >= next_value {
                continue;
            }
            let left_impurity = class_impurity(criterion, &left_counts, left_total as f64);
            let right_counts: Vec<f64> = totals
                .iter()
                .zip(&left_counts)
                .map(|(total, left)| total - left)
                .collect();
            let right_total = total_count - left_total;
            let right_impurity = class_impurity(criterion, &right_counts, right_total as f64);
            let impurity = (left_total as f64 * left_impurity
                + right_total as f64 * right_impurity)
                / total_count as f64;
            let threshold = midpoint(current_value, next_value);
            let better = match &best {
                None => impurity < parent_impurity - 1e-12,
                Some(current) => {
                    impurity < current.impurity - 1e-12
                        || ((impurity - current.impurity).abs() <= 1e-12
                            && (feature, threshold) < (current.feature, current.threshold))
                }
            };
            if better {
                best = Some(Split {
                    feature,
                    threshold,
                    impurity,
                });
            }
        }
    }
    best
}

#[allow(clippy::too_many_arguments)]
fn build_classifier(
    columns: &FeatureValues,
    orders: &[Vec<usize>],
    y: &[usize],
    n_classes: usize,
    indices: &[usize],
    depth: usize,
    criterion: Criterion,
    params: &TreeParams,
    rng: &mut StdRng,
    in_node: &mut [bool],
) -> Node {
    let mut counts = vec![0.0; n_classes];
    for &row in indices {
        counts[y[row]] += 1.0;
    }
    let total = indices.len() as f64;
    let impurity = class_impurity(criterion, &counts, total);
    let pure = counts.iter().filter(|&&count| count > 0.0).count() == 1;
    let depth_limit = params
        .max_depth
        .unwrap_or(HARD_MAX_DEPTH)
        .min(HARD_MAX_DEPTH);
    if pure
        || indices.len() < params.min_samples_split
        || indices.len() < 2 * params.min_samples_leaf
        || depth >= depth_limit
    {
        let proba: Vec<f64> = counts.iter().map(|count| count / total).collect();
        return Node::Leaf {
            value: argmax(&proba) as f64,
            proba,
        };
    }
    for &row in indices {
        in_node[row] = true;
    }
    let features = feature_subset(columns.len(), params.max_features, rng);
    let split = best_split_classifier(
        orders,
        columns,
        in_node,
        y,
        n_classes,
        criterion,
        params.min_samples_leaf,
        &features,
    );
    for &row in indices {
        in_node[row] = false;
    }
    let Some(split) = split else {
        let proba: Vec<f64> = counts.iter().map(|count| count / total).collect();
        return Node::Leaf {
            value: argmax(&proba) as f64,
            proba,
        };
    };
    let mut left_indices = Vec::new();
    let mut right_indices = Vec::new();
    for &row in indices {
        if columns[split.feature][row] <= split.threshold {
            left_indices.push(row);
        } else {
            right_indices.push(row);
        }
    }
    if left_indices.is_empty() || right_indices.is_empty() || impurity <= split.impurity {
        return Node::Leaf {
            value: argmax(&counts) as f64,
            proba: counts.iter().map(|count| count / total).collect(),
        };
    }
    Node::Split {
        feature: split.feature,
        threshold: split.threshold,
        left: Box::new(build_classifier(
            columns,
            orders,
            y,
            n_classes,
            &left_indices,
            depth + 1,
            criterion,
            params,
            rng,
            in_node,
        )),
        right: Box::new(build_classifier(
            columns,
            orders,
            y,
            n_classes,
            &right_indices,
            depth + 1,
            criterion,
            params,
            rng,
            in_node,
        )),
    }
}

fn argmax(values: &[f64]) -> usize {
    let mut best = 0;
    for (index, value) in values.iter().enumerate() {
        if *value > values[best] {
            best = index;
        }
    }
    best
}

impl Classifier for DecisionTreeClassifier {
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
        validate_params(&self.params)?;
        if self.criterion == Criterion::SquaredError {
            return Err(Error::InvalidParameter(
                "SquaredError is a regression criterion".to_string(),
            ));
        }
        let n_classes = y.iter().copied().max().map_or(0, |max| max + 1);
        let mut seen = vec![false; n_classes];
        for &label in y {
            seen[label] = true;
        }
        if seen.iter().filter(|flag| **flag).count() != n_classes || n_classes < 2 {
            return Err(Error::NotEnoughClasses {
                found: seen.iter().filter(|flag| **flag).count(),
            });
        }
        let columns: FeatureValues = (0..x.n_cols())
            .map(|index| x.column_at(index).map(<[f64]>::to_vec))
            .collect::<Result<_>>()?;
        let orders = sort_orders(&columns, x.n_rows());
        let indices: Vec<usize> = (0..x.n_rows()).collect();
        let mut rng = StdRng::seed_from_u64(self.params.seed);
        let mut in_node = vec![false; x.n_rows()];
        self.root = Some(build_classifier(
            &columns,
            &orders,
            y,
            n_classes,
            &indices,
            0,
            self.criterion,
            &self.params.clone(),
            &mut rng,
            &mut in_node,
        ));
        self.n_classes = n_classes;
        self.n_features = x.n_cols();
        Ok(())
    }

    fn predict(&self, x: &Table) -> Result<Vec<usize>> {
        let root = self.root.as_ref().ok_or(Error::NotFitted)?;
        self.check_features(x)?;
        x.validate_finite()?;
        Ok((0..x.n_rows())
            .map(|row| {
                let values = x.row(row).unwrap_or_default();
                root.predict(&values).0 as usize
            })
            .collect())
    }

    fn predict_proba(&self, x: &Table) -> Result<Vec<Vec<f64>>> {
        let root = self.root.as_ref().ok_or(Error::NotFitted)?;
        self.check_features(x)?;
        x.validate_finite()?;
        Ok((0..x.n_rows())
            .map(|row| {
                let values = x.row(row).unwrap_or_default();
                root.predict(&values).1.to_vec()
            })
            .collect())
    }

    fn n_classes(&self) -> usize {
        self.n_classes
    }

    fn name(&self) -> &'static str {
        "DecisionTreeClassifier"
    }
}

impl DecisionTreeClassifier {
    fn check_features(&self, x: &Table) -> Result<()> {
        if x.n_cols() != self.n_features {
            return Err(Error::DimensionMismatch {
                expected: self.n_features,
                found: x.n_cols(),
            });
        }
        Ok(())
    }
}

/// A CART regression tree minimising squared error.
#[derive(Clone, Debug)]
pub struct DecisionTreeRegressor {
    params: TreeParams,
    root: Option<Node>,
    n_features: usize,
}

impl Default for DecisionTreeRegressor {
    fn default() -> Self {
        Self {
            params: TreeParams {
                max_depth: None,
                min_samples_leaf: 1,
                min_samples_split: 2,
                max_features: None,
                seed: 0,
            },
            root: None,
            n_features: 0,
        }
    }
}

impl DecisionTreeRegressor {
    /// Creates an unlimited-depth regression tree.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Limits the tree depth.
    #[must_use]
    pub fn max_depth(mut self, depth: usize) -> Self {
        self.params.max_depth = Some(depth.max(1));
        self
    }

    /// Sets the minimum number of samples in a leaf.
    #[must_use]
    pub fn min_samples_leaf(mut self, minimum: usize) -> Self {
        self.params.min_samples_leaf = minimum.max(1);
        self
    }

    /// Sets the minimum number of samples required to consider a split.
    #[must_use]
    pub fn min_samples_split(mut self, minimum: usize) -> Self {
        self.params.min_samples_split = minimum.max(2);
        self
    }

    /// Considers at most `count` randomly chosen features at each split.
    #[must_use]
    pub fn max_features(mut self, count: usize) -> Self {
        self.params.max_features = Some(count.max(1));
        self
    }

    /// Sets the RNG seed used for feature subsampling.
    #[must_use]
    pub fn random_state(mut self, seed: u64) -> Self {
        self.params.seed = seed;
        self
    }

    /// Depth of the fitted tree (0 before fitting).
    #[must_use]
    pub fn depth(&self) -> usize {
        self.root.as_ref().map_or(0, Node::depth)
    }
}

#[allow(clippy::too_many_arguments)]
fn best_split_regressor(
    orders: &[Vec<usize>],
    columns: &FeatureValues,
    in_node: &[bool],
    y: &[f64],
    min_samples_leaf: usize,
    features: &[usize],
) -> Option<Split> {
    let mut total_count = 0_usize;
    let mut total_sum = 0.0;
    let mut total_squares = 0.0;
    for (row, &flag) in in_node.iter().enumerate() {
        if flag {
            total_count += 1;
            total_sum += y[row];
            total_squares += y[row] * y[row];
        }
    }
    if total_count < 2 * min_samples_leaf {
        return None;
    }
    let total = total_count as f64;
    let parent_variance = (total_squares - total_sum * total_sum / total) / total;
    let mut best: Option<Split> = None;
    let mut sequence: Vec<usize> = Vec::with_capacity(total_count);
    for &feature in features {
        sequence.clear();
        sequence.extend(orders[feature].iter().copied().filter(|&row| in_node[row]));
        if sequence.len() < 2 * min_samples_leaf {
            continue;
        }
        let mut left_sum = 0.0;
        let mut left_squares = 0.0;
        for (position, &row) in sequence.iter().enumerate() {
            left_sum += y[row];
            left_squares += y[row] * y[row];
            let left_total = position + 1;
            if left_total < min_samples_leaf || total_count - left_total < min_samples_leaf {
                continue;
            }
            let current_value = columns[feature][row];
            let next_value = columns[feature][sequence[position + 1]];
            if current_value >= next_value {
                continue;
            }
            let left_count = left_total as f64;
            let right_count = (total_count - left_total) as f64;
            let left_variance = (left_squares - left_sum * left_sum / left_count) / left_count;
            let right_sum = total_sum - left_sum;
            let right_squares = total_squares - left_squares;
            let right_variance =
                (right_squares - right_sum * right_sum / right_count) / right_count;
            let impurity = (left_count * left_variance.max(0.0)
                + right_count * right_variance.max(0.0))
                / total;
            let threshold = midpoint(current_value, next_value);
            let better = match &best {
                None => impurity < parent_variance - 1e-12,
                Some(current) => {
                    impurity < current.impurity - 1e-12
                        || ((impurity - current.impurity).abs() <= 1e-12
                            && (feature, threshold) < (current.feature, current.threshold))
                }
            };
            if better {
                best = Some(Split {
                    feature,
                    threshold,
                    impurity,
                });
            }
        }
    }
    best
}

#[allow(clippy::too_many_arguments)]
fn build_regressor(
    columns: &FeatureValues,
    orders: &[Vec<usize>],
    y: &[f64],
    indices: &[usize],
    depth: usize,
    params: &TreeParams,
    rng: &mut StdRng,
    in_node: &mut [bool],
) -> Node {
    let total = indices.len() as f64;
    let mean = indices.iter().map(|&row| y[row]).sum::<f64>() / total.max(1.0);
    let depth_limit = params
        .max_depth
        .unwrap_or(HARD_MAX_DEPTH)
        .min(HARD_MAX_DEPTH);
    let variance = indices
        .iter()
        .map(|&row| {
            let delta = y[row] - mean;
            delta * delta
        })
        .sum::<f64>()
        / total.max(1.0);
    if variance <= 1e-24
        || indices.len() < params.min_samples_split
        || indices.len() < 2 * params.min_samples_leaf
        || depth >= depth_limit
    {
        return Node::Leaf {
            value: mean,
            proba: Vec::new(),
        };
    }
    for &row in indices {
        in_node[row] = true;
    }
    let features = feature_subset(columns.len(), params.max_features, rng);
    let split = best_split_regressor(
        orders,
        columns,
        in_node,
        y,
        params.min_samples_leaf,
        &features,
    );
    for &row in indices {
        in_node[row] = false;
    }
    let Some(split) = split else {
        return Node::Leaf {
            value: mean,
            proba: Vec::new(),
        };
    };
    let mut left_indices = Vec::new();
    let mut right_indices = Vec::new();
    for &row in indices {
        if columns[split.feature][row] <= split.threshold {
            left_indices.push(row);
        } else {
            right_indices.push(row);
        }
    }
    if left_indices.is_empty() || right_indices.is_empty() {
        return Node::Leaf {
            value: mean,
            proba: Vec::new(),
        };
    }
    Node::Split {
        feature: split.feature,
        threshold: split.threshold,
        left: Box::new(build_regressor(
            columns,
            orders,
            y,
            &left_indices,
            depth + 1,
            params,
            rng,
            in_node,
        )),
        right: Box::new(build_regressor(
            columns,
            orders,
            y,
            &right_indices,
            depth + 1,
            params,
            rng,
            in_node,
        )),
    }
}

impl Regressor for DecisionTreeRegressor {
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
        validate_params(&self.params)?;
        let columns: FeatureValues = (0..x.n_cols())
            .map(|index| x.column_at(index).map(<[f64]>::to_vec))
            .collect::<Result<_>>()?;
        let orders = sort_orders(&columns, x.n_rows());
        let indices: Vec<usize> = (0..x.n_rows()).collect();
        let mut rng = StdRng::seed_from_u64(self.params.seed);
        let mut in_node = vec![false; x.n_rows()];
        self.root = Some(build_regressor(
            &columns,
            &orders,
            y,
            &indices,
            0,
            &self.params.clone(),
            &mut rng,
            &mut in_node,
        ));
        self.n_features = x.n_cols();
        Ok(())
    }

    fn predict(&self, x: &Table) -> Result<Vec<f64>> {
        let root = self.root.as_ref().ok_or(Error::NotFitted)?;
        if x.n_cols() != self.n_features {
            return Err(Error::DimensionMismatch {
                expected: self.n_features,
                found: x.n_cols(),
            });
        }
        x.validate_finite()?;
        Ok((0..x.n_rows())
            .map(|row| {
                let values = x.row(row).unwrap_or_default();
                root.predict(&values).0
            })
            .collect())
    }

    fn name(&self) -> &'static str {
        "DecisionTreeRegressor"
    }
}
