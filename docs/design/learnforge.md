# Design: `learnforge` — scikit-learn-shaped ML in Rust

Owner: ML agent · Status: 0.1 spec, frozen · Contract: `docs/api-contracts.md` §8

## Problem

`scikit-learn` is downloaded **230M times/month** — the single most-used ML
library in existence. Rust already has good *estimators*: `linfa` (2.3M
downloads, actively released) and `smartcore` (646k). What Rust does **not**
have is the layer that makes scikit-learn pleasant:

* a `Pipeline` that chains transformers into an estimator,
* `cross_val_score` with k-fold and stratified k-fold,
* `GridSearchCV` with parallel evaluation,
* a metric suite with the right averaging modes,
* one shared `Table` type so steps compose.

Today every Rust ML project re-implements that glue, differently, with subtly
different metric definitions (macro vs weighted F1 is a classic silent bug).
`learnforge` is that glue, with parity tests against scikit-learn's numbers.

## API

```rust
use learnforge::prelude::*;

let table = Table::from_csv_str(CSV)?;              // named f64 columns
let (x, y) = table.split_target("species")?;        // y encoded as usize

let mut model = Pipeline::new()
    .transform(StandardScaler::default())
    .transform(Pca::new(2))
    .classify(LogisticRegression::default());

model.fit(&x, &y)?;
let pred = model.predict(&x)?;
let f1 = metrics::f1_macro(&y, &pred);

let cv = cross_val_score(&mut model, &x, &y, &StratifiedKFold::new(5), metrics::accuracy)?;
let best = GridSearch::new(param_grid! { "logistic.c" => [0.01, 0.1, 1.0, 10.0] })
    .fit(&mut model, &x, &y, &StratifiedKFold::new(5), metrics::accuracy)?;
```

## Architecture

| Module | Contents |
| --- | --- |
| `table` | column-major `Table` (`Vec<String>` names, `Vec<Vec<f64>>` data), `from_csv_str`, `select`, `with_column`, `split_target`, `to_matrix` |
| `transform` | `StandardScaler`, `MinMaxScaler`, `RobustScaler`, `OneHotEncoder`, `SimpleImputer` (mean/median/most-frequent), `Pca`, `PolynomialFeatures`, `VarianceThreshold` — all fit/transform, all store their learned state |
| `linear` | `LinearRegression` (QR), `Ridge` (closed form), `Lasso` (coordinate descent), `LogisticRegression` (IRLS with L2), `SoftmaxRegression` |
| `tree` | `DecisionTreeClassifier`/`Regressor` (CART, gini/entropy/mse, `max_depth`, `min_samples_leaf`, `max_features`), deterministic tie-breaking |
| `forest` | `RandomForestClassifier`/`Regressor` (bootstrap + feature subsampling, seeded `StdRng`, optional `rayon`) |
| `neighbors` | `KNeighborsClassifier`/`Regressor` (brute force, euclidean/manhattan) |
| `naive_bayes` | `GaussianNb`, `MultinomialNb` |
| `cluster` | `KMeans` (k-means++ init, seeded, n_init restarts, inertia) |
| `pipeline` | `Pipeline`: ordered transformers + final estimator; `Box<dyn Transformer>` |
| `metrics` | `accuracy`, `confusion_matrix`, `precision/recall/f1` (macro/micro/weighted/binary), `roc_auc` (rank-based), `log_loss`, `mse`, `rmse`, `mae`, `r2`, `silhouette` |
| `model_selection` | `KFold`, `StratifiedKFold`, `train_test_split`, `cross_val_score`, `cross_val_predict`, `GridSearch` |

`Table` is intentionally simple (no arrow, no polars dependency): the crate must
stay usable from a `no_std`-adjacent WASM build and from PyO3 without a C data
interface.

## Why it is differentiated

1. **The glue is the product.** Parity numbers (accuracy, F1, AUC) match
   scikit-learn on identical splits; the crate exists so those numbers are
   computed the same way twice.
2. **Determinism by default.** Every stochastic estimator takes a seed and
   defaults to a fixed one; `GridSearch` results are reproducible, unlike a
   default `n_jobs=-1` scikit-learn run racing on RNG state.
3. **Honest reuse.** The design borrows linfa's estimator trait shape; a
   `linfa` adapter is a roadmap item rather than a rewrite of `linfa`'s solvers.

## Non-goals for 0.1

Gradient boosting, SVMs, neural networks (use `burn`/`candle`), sparse inputs,
`partial_fit`/online learning, multi-output regression, and pipeline
serialisation (`serde` support is roadmap). Not stubbed, not faked.

## Python interop

`bindings/python` exposes `learnforge.Pipeline` with `fit/predict/predict_proba`
and `cross_val_score`, accepting `numpy.ndarray` (C-contiguous `f64`) and
returning `numpy.ndarray`. This lets a Python team move one hot path (grid
search, which is embarrassingly parallel via `rayon`) to Rust without rewriting
the model.

## WASM / native

No I/O, no threads required (`rayon` is a default feature; `--no-default-features`
gives a single-threaded build that compiles to `wasm32-unknown-unknown`).
Deterministic seeds make WASM and native results identical.

## Benchmarks it must beat

| Benchmark | Baseline | Target |
| --- | --- | --- |
| `LogisticRegression` fit, 1e5 × 20, 25 iters | sklearn `LogisticRegression(solver="lbfgs")` | ≤ 1.5× wall time (parity, not victory) |
| `RandomForestClassifier` 100 trees, 1e4 × 20 | sklearn `RandomForestClassifier(n_jobs=1)` | ≥ 2× faster single-threaded |
| `cross_val_score` 5-fold on 1e4 × 20 + RF | sklearn | ≥ 2× faster |
| `roc_auc` 1e6 scores | sklearn `roc_auc_score` | ≥ 3× faster |
| `StandardScaler` fit+transform 1e6 × 50 | sklearn | ≥ 4× faster |

`benches/python_baseline.py` measures the Python side in `.venv-bench`;
`crates/learnforge/benches/training.rs` measures ours. Only numbers actually
produced in this environment go into `docs/benchmarks.md`; anything unmeasured
is labelled *unmeasured*.

## Test plan

* **Parity fixtures** (`tests/golden/sklearn_*.json`): accuracy/F1/AUC/confusion
  matrices on fixed splits, `1e-9` tolerance for continuous metrics, exact match
  for integer predictions where the algorithm is deterministic.
* **Analytic tests**: OLS vs normal equations; ridge vs closed form; k-means
  inertia decreases monotonically across iterations; PCA components orthonormal;
  scaler inverse-transform round-trip.
* **Property tests**: `confusion_matrix` row sums equal class counts;
  precision/recall/F1 identities (`F1 = 2PR/(P+R)`); `roc_auc` invariant to
  monotone score transforms; k-fold partitions are disjoint and cover the data.
* **Leakage tests**: fitting a scaler inside `cross_val_score` must not see the
  validation fold (assert the scaler's mean changes per fold).
* **Edge cases**: single-class y, empty folds, k > n, zero-variance features,
  NaN rejection, mismatched lengths.
