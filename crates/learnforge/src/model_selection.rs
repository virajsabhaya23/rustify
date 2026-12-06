//! Cross-validation, train/test splitting and grid search.

use rand::rngs::StdRng;
use rand::{RngExt, SeedableRng};

use crate::error::{Error, Result};
use crate::pipeline::Classifier;
use crate::table::Table;

/// A strategy that partitions `n` samples into train/test index pairs.
pub trait Splitter {
    /// Returns `(train_indices, test_indices)` for every fold.
    ///
    /// # Errors
    ///
    /// Returns an error when the requested number of folds cannot be formed.
    fn split(&self, y: &[usize]) -> Result<Vec<(Vec<usize>, Vec<usize>)>>;

    /// Number of folds the splitter produces.
    fn n_splits(&self) -> usize;
}

fn shuffled(n: usize, seed: u64) -> Vec<usize> {
    let mut indices: Vec<usize> = (0..n).collect();
    let mut rng = StdRng::seed_from_u64(seed);
    for index in (1..n).rev() {
        let swap_with = rng.random_range(0..=index);
        indices.swap(index, swap_with);
    }
    indices
}

fn fold_sizes(n: usize, k: usize) -> Vec<usize> {
    let base = n / k;
    let remainder = n % k;
    (0..k)
        .map(|fold| if fold < remainder { base + 1 } else { base })
        .collect()
}

/// k-fold cross-validation over shuffled or sequential indices.
#[derive(Clone, Debug)]
pub struct KFold {
    k: usize,
    shuffle: bool,
    seed: u64,
}

impl KFold {
    /// Creates a splitter with `k` folds over sequential indices.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidParameter`] when `k < 2`.
    pub fn new(k: usize) -> Result<Self> {
        if k < 2 {
            return Err(Error::InvalidParameter("k must be at least 2".to_string()));
        }
        Ok(Self {
            k,
            shuffle: false,
            seed: 42,
        })
    }

    /// Shuffles the indices before splitting.
    #[must_use]
    pub fn shuffle(mut self, shuffle: bool) -> Self {
        self.shuffle = shuffle;
        self
    }

    /// Sets the shuffle seed.
    #[must_use]
    pub fn random_state(mut self, seed: u64) -> Self {
        self.seed = seed;
        self
    }
}

impl Splitter for KFold {
    fn split(&self, y: &[usize]) -> Result<Vec<(Vec<usize>, Vec<usize>)>> {
        let n = y.len();
        if self.k > n {
            return Err(Error::InvalidParameter(format!(
                "k ({}) exceeds the {} samples",
                self.k, n
            )));
        }
        let order = if self.shuffle {
            shuffled(n, self.seed)
        } else {
            (0..n).collect()
        };
        let mut folds = Vec::with_capacity(self.k);
        let mut start = 0;
        for size in fold_sizes(n, self.k) {
            let test: Vec<usize> = order[start..start + size].to_vec();
            let train: Vec<usize> = order[..start]
                .iter()
                .chain(&order[start + size..])
                .copied()
                .collect();
            folds.push((train, test));
            start += size;
        }
        Ok(folds)
    }

    fn n_splits(&self) -> usize {
        self.k
    }
}

/// Stratified k-fold: each fold keeps roughly the class proportions of the data.
#[derive(Clone, Debug)]
pub struct StratifiedKFold {
    k: usize,
    shuffle: bool,
    seed: u64,
}

impl StratifiedKFold {
    /// Creates a stratified splitter with `k` folds.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidParameter`] when `k < 2`.
    pub fn new(k: usize) -> Result<Self> {
        if k < 2 {
            return Err(Error::InvalidParameter("k must be at least 2".to_string()));
        }
        Ok(Self {
            k,
            shuffle: true,
            seed: 42,
        })
    }

    /// Shuffles within each class before assigning folds.
    #[must_use]
    pub fn shuffle(mut self, shuffle: bool) -> Self {
        self.shuffle = shuffle;
        self
    }

    /// Sets the shuffle seed.
    #[must_use]
    pub fn random_state(mut self, seed: u64) -> Self {
        self.seed = seed;
        self
    }
}

impl Splitter for StratifiedKFold {
    fn split(&self, y: &[usize]) -> Result<Vec<(Vec<usize>, Vec<usize>)>> {
        let n = y.len();
        if self.k > n {
            return Err(Error::InvalidParameter(format!(
                "k ({}) exceeds the {} samples",
                self.k, n
            )));
        }
        let n_classes = y.iter().copied().max().map_or(0, |max| max + 1);
        let mut by_class: Vec<Vec<usize>> = vec![Vec::new(); n_classes];
        for (index, &label) in y.iter().enumerate() {
            by_class[label].push(index);
        }
        if self.shuffle {
            for (class, indices) in by_class.iter_mut().enumerate() {
                let order = shuffled(indices.len(), self.seed ^ (class as u64 + 1));
                let reordered: Vec<usize> =
                    order.iter().map(|&position| indices[position]).collect();
                *indices = reordered;
            }
        }
        let mut folds: Vec<Vec<usize>> = vec![Vec::new(); self.k];
        for indices in &by_class {
            for (position, &index) in indices.iter().enumerate() {
                folds[position % self.k].push(index);
            }
        }
        let mut output = Vec::with_capacity(self.k);
        for fold in 0..self.k {
            let mut test = folds[fold].clone();
            test.sort_unstable();
            let mut train = Vec::with_capacity(n - test.len());
            for (other, indices) in folds.iter().enumerate() {
                if other != fold {
                    train.extend_from_slice(indices);
                }
            }
            train.sort_unstable();
            output.push((train, test));
        }
        Ok(output)
    }

    fn n_splits(&self) -> usize {
        self.k
    }
}

/// Result of [`train_test_split`].
#[derive(Clone, Debug)]
pub struct TrainTestSplit {
    /// Training features.
    pub x_train: Table,
    /// Training labels.
    pub y_train: Vec<usize>,
    /// Test features.
    pub x_test: Table,
    /// Test labels.
    pub y_test: Vec<usize>,
}

/// Splits features and labels into train and test sets.
///
/// # Errors
///
/// Returns [`Error::InvalidParameter`] for a test size outside `(0, 1)` or a
/// dataset too small to split, and [`Error::DimensionMismatch`] when `x` and `y`
/// disagree in length.
pub fn train_test_split(
    x: &Table,
    y: &[usize],
    test_size: f64,
    seed: u64,
    stratify: bool,
) -> Result<TrainTestSplit> {
    if y.len() != x.n_rows() {
        return Err(Error::DimensionMismatch {
            expected: x.n_rows(),
            found: y.len(),
        });
    }
    if !(0.0 < test_size && test_size < 1.0) {
        return Err(Error::InvalidParameter(format!(
            "test_size must be in (0, 1), got {test_size}"
        )));
    }
    let n = x.n_rows();
    if n < 2 {
        return Err(Error::EmptyData);
    }
    let n_test = ((n as f64 * test_size).round() as usize).clamp(1, n - 1);
    let test_indices: Vec<usize> = if stratify {
        let n_classes = y.iter().copied().max().map_or(0, |max| max + 1);
        let mut by_class: Vec<Vec<usize>> = vec![Vec::new(); n_classes];
        for (index, &label) in y.iter().enumerate() {
            by_class[label].push(index);
        }
        let mut chosen = Vec::new();
        for (class, indices) in by_class.iter().enumerate() {
            let order = shuffled(indices.len(), seed ^ (class as u64 + 1));
            let quota =
                ((indices.len() as f64 * test_size).round() as usize).clamp(0, indices.len());
            for &position in order.iter().take(quota) {
                chosen.push(indices[position]);
            }
        }
        chosen.sort_unstable();
        chosen.truncate(n_test);
        while chosen.len() < n_test {
            for index in 0..n {
                if !chosen.contains(&index) {
                    chosen.push(index);
                    if chosen.len() == n_test {
                        break;
                    }
                }
            }
        }
        chosen
    } else {
        shuffled(n, seed).into_iter().take(n_test).collect()
    };
    let mut train_indices = Vec::with_capacity(n - test_indices.len());
    for index in 0..n {
        if !test_indices.contains(&index) {
            train_indices.push(index);
        }
    }
    Ok(TrainTestSplit {
        x_train: x.take_rows(&train_indices)?,
        y_train: train_indices.iter().map(|&index| y[index]).collect(),
        x_test: x.take_rows(&test_indices)?,
        y_test: test_indices.iter().map(|&index| y[index]).collect(),
    })
}

fn subsets(x: &Table, y: &[usize], indices: &[usize]) -> Result<(Table, Vec<usize>)> {
    Ok((
        x.take_rows(indices)?,
        indices.iter().map(|&index| y[index]).collect(),
    ))
}

/// Fits `model` on each training fold and scores its predictions.
///
/// The model is cloned per fold, so no fitted state (for example a scaler's mean)
/// leaks from one fold into another.
///
/// # Errors
///
/// Returns [`Error::DimensionMismatch`] when `x` and `y` disagree, or an error
/// from fitting or predicting.
pub fn cross_val_score<M, S, V>(
    model: &M,
    x: &Table,
    y: &[usize],
    cv: &V,
    scorer: S,
) -> Result<Vec<f64>>
where
    M: Classifier,
    S: Fn(&[usize], &[usize]) -> f64,
    V: Splitter + ?Sized,
{
    if y.len() != x.n_rows() {
        return Err(Error::DimensionMismatch {
            expected: x.n_rows(),
            found: y.len(),
        });
    }
    let folds = cv.split(y)?;
    let mut fold_scores = Vec::with_capacity(folds.len());
    for (train, test) in &folds {
        if train.is_empty() || test.is_empty() {
            return Err(Error::InvalidParameter(
                "every fold needs at least one train and one test sample".to_string(),
            ));
        }
        let mut candidate = model.clone();
        let (x_train, y_train) = subsets(x, y, train)?;
        candidate.fit(&x_train, &y_train)?;
        let (x_test, _) = subsets(x, y, test)?;
        let predictions = candidate.predict(&x_test)?;
        let truth: Vec<usize> = test.iter().map(|&index| y[index]).collect();
        fold_scores.push(scorer(&truth, &predictions));
    }
    Ok(fold_scores)
}

/// Out-of-fold predictions, in the original row order.
///
/// # Errors
///
/// Propagates splitter, fit and predict errors, and returns
/// [`Error::InvalidParameter`] when a fold is empty or a row is never tested.
pub fn cross_val_predict<M, V>(model: &M, x: &Table, y: &[usize], cv: &V) -> Result<Vec<usize>>
where
    M: Classifier,
    V: Splitter + ?Sized,
{
    if y.len() != x.n_rows() {
        return Err(Error::DimensionMismatch {
            expected: x.n_rows(),
            found: y.len(),
        });
    }
    let folds = cv.split(y)?;
    let mut predictions = vec![usize::MAX; x.n_rows()];
    for (train, test) in &folds {
        if train.is_empty() || test.is_empty() {
            return Err(Error::InvalidParameter(
                "every fold needs at least one train and one test sample".to_string(),
            ));
        }
        let mut candidate = model.clone();
        let (x_train, y_train) = subsets(x, y, train)?;
        candidate.fit(&x_train, &y_train)?;
        let (x_test, _) = subsets(x, y, test)?;
        let fold_predictions = candidate.predict(&x_test)?;
        for (&index, prediction) in test.iter().zip(fold_predictions) {
            predictions[index] = prediction;
        }
    }
    if predictions.contains(&usize::MAX) {
        return Err(Error::InvalidParameter(
            "some rows were never part of a test fold".to_string(),
        ));
    }
    Ok(predictions)
}

/// A named hyper-parameter with the values to try.
#[derive(Clone, Debug, Default)]
pub struct ParamGrid {
    entries: Vec<(String, Vec<f64>)>,
}

impl ParamGrid {
    /// Creates an empty grid (a single candidate with no parameters).
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a parameter and its candidate values.
    #[must_use]
    pub fn add(mut self, name: impl Into<String>, values: impl Into<Vec<f64>>) -> Self {
        self.entries.push((name.into(), values.into()));
        self
    }

    /// Number of declared parameters.
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// True when no parameter is declared.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Cartesian product of all parameter values, in declared order.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidParameter`] when a parameter has no values.
    pub fn combos(&self) -> Result<Vec<ParamSet>> {
        let mut combos = vec![ParamSet {
            entries: Vec::new(),
        }];
        for (name, values) in &self.entries {
            if values.is_empty() {
                return Err(Error::InvalidParameter(format!(
                    "parameter {name:?} has no candidate values"
                )));
            }
            let mut next = Vec::with_capacity(combos.len() * values.len());
            for combo in &combos {
                for &value in values {
                    let mut entries = combo.entries.clone();
                    entries.push((name.clone(), value));
                    next.push(ParamSet { entries });
                }
            }
            combos = next;
        }
        Ok(combos)
    }
}

/// One concrete combination of hyper-parameter values.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ParamSet {
    entries: Vec<(String, f64)>,
}

impl ParamSet {
    /// Looks up a parameter by name.
    #[must_use]
    pub fn get(&self, name: &str) -> Option<f64> {
        self.entries
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| *value)
    }

    /// Looks up a parameter, falling back to `default`.
    #[must_use]
    pub fn get_or(&self, name: &str, default: f64) -> f64 {
        self.get(name).unwrap_or(default)
    }

    /// All `(name, value)` pairs, in grid order.
    #[must_use]
    pub fn entries(&self) -> &[(String, f64)] {
        &self.entries
    }
}

/// Outcome of [`GridSearch::fit`].
#[derive(Clone, Debug)]
pub struct SearchResult {
    /// Parameters of the best candidate.
    pub best_params: ParamSet,
    /// Mean cross-validated score of the best candidate.
    pub best_score: f64,
    /// Every candidate with its mean score, in grid order.
    pub candidates: Vec<(ParamSet, f64)>,
}

impl SearchResult {
    /// Number of candidates evaluated.
    #[must_use]
    pub fn n_candidates(&self) -> usize {
        self.candidates.len()
    }
}

/// Exhaustive search over a [`ParamGrid`], evaluated with cross-validation.
///
/// Candidates are evaluated in a deterministic order and ties keep the first
/// candidate, so the result never depends on thread scheduling.
#[derive(Clone, Debug)]
pub struct GridSearch {
    grid: ParamGrid,
}

impl GridSearch {
    /// Creates a search over `grid`.
    #[must_use]
    pub fn new(grid: ParamGrid) -> Self {
        Self { grid }
    }

    /// Evaluates every candidate and returns the best one.
    ///
    /// `factory` builds a fresh, unfitted model from a parameter set, which is
    /// what keeps the search free of fitted-state leakage.
    ///
    /// # Errors
    ///
    /// Returns [`Error::DimensionMismatch`] for misaligned data, or any error
    /// from the splitter, the factory's model, or the scorer's inputs.
    pub fn fit<M, F, S, V>(
        &self,
        factory: F,
        x: &Table,
        y: &[usize],
        cv: &V,
        scorer: S,
    ) -> Result<SearchResult>
    where
        M: Classifier + Send,
        F: Fn(&ParamSet) -> M + Sync,
        S: Fn(&[usize], &[usize]) -> f64 + Sync,
        V: Splitter + Sync,
    {
        if y.len() != x.n_rows() {
            return Err(Error::DimensionMismatch {
                expected: x.n_rows(),
                found: y.len(),
            });
        }
        let combos = self.grid.combos()?;
        let folds = cv.split(y)?;
        if folds.is_empty() {
            return Err(Error::InvalidParameter(
                "the splitter produced no folds".to_string(),
            ));
        }
        let evaluate = |params: &ParamSet| -> Result<f64> {
            let mut total = 0.0;
            for (train, test) in &folds {
                if train.is_empty() || test.is_empty() {
                    return Err(Error::InvalidParameter(
                        "every fold needs at least one train and one test sample".to_string(),
                    ));
                }
                let mut model = factory(params);
                let (x_train, y_train) = subsets(x, y, train)?;
                model.fit(&x_train, &y_train)?;
                let (x_test, _) = subsets(x, y, test)?;
                let predictions = model.predict(&x_test)?;
                let truth: Vec<usize> = test.iter().map(|&index| y[index]).collect();
                total += scorer(&truth, &predictions);
            }
            Ok(total / folds.len() as f64)
        };

        #[cfg(feature = "parallel")]
        let candidates: Vec<(ParamSet, f64)> = {
            use rayon::prelude::*;
            combos
                .par_iter()
                .map(|params| evaluate(params).map(|score| (params.clone(), score)))
                .collect::<Result<Vec<_>>>()?
        };
        #[cfg(not(feature = "parallel"))]
        let candidates: Vec<(ParamSet, f64)> = {
            let mut scored = Vec::with_capacity(combos.len());
            for params in &combos {
                scored.push((params.clone(), evaluate(params)?));
            }
            scored
        };

        let mut best_index = 0;
        for (index, (_, score)) in candidates.iter().enumerate() {
            if *score > candidates[best_index].1 + 1e-12 {
                best_index = index;
            }
        }
        Ok(SearchResult {
            best_params: candidates[best_index].0.clone(),
            best_score: candidates[best_index].1,
            candidates,
        })
    }
}

/// Builds a [`ParamGrid`] from `name => [values]` pairs.
///
/// ```
/// use learnforge::{param_grid, GridSearch};
///
/// let grid = param_grid! { "c" => [0.1, 1.0, 10.0], "depth" => [3.0, 6.0] };
/// assert_eq!(grid.combos().unwrap().len(), 6);
/// let _search = GridSearch::new(grid);
/// ```
#[macro_export]
macro_rules! param_grid {
    ($($name:expr => $values:expr),* $(,)?) => {{
        let grid = $crate::model_selection::ParamGrid::new();
        $(let grid = grid.add($name, $values);)*
        grid
    }};
}
