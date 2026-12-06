# Status — ML agent (`learnforge`)

Updated 2026-12-06.

## Landed

`crates/learnforge` (7,349 lines): `Table` (column-major, CSV, split_target),
transformers (StandardScaler, MinMaxScaler, RobustScaler, OneHotEncoder,
SimpleImputer, PCA, PolynomialFeatures, VarianceThreshold), estimators
(LinearRegression, Ridge, Lasso, LogisticRegression, SoftmaxRegression, CART
trees, random forests, KNN, Gaussian/Multinomial NB, KMeans), `Pipeline`,
metrics (accuracy, confusion matrix, precision/recall/F1 in four averaging modes,
rank-based ROC AUC, log loss, MSE/RMSE/MAE/R², silhouette), model selection
(KFold, StratifiedKFold, train_test_split, cross_val_score, cross_val_predict,
GridSearch).

## Verification

54 tests: 6 unit + 42 integration + 6 doc, all passing, including
`--no-default-features`. Pedantic clippy, fmt, `cargo doc -D warnings` clean.

Measured (release): softmax fit 2e4×20/25 iters 115.9 ms; RF 50 trees 5000×20
42.2 ms; ROC AUC 1e5 1.43 ms; scaler fit+transform 1e5×20 5.96 ms; 5-fold CV RF20
26.4 ms.

Quality report (300×4, 3 classes, seed 2026): separated data → 1.000 accuracy for
all models; overlapping data → softmax 0.8367, RF 5-fold 0.8367, KNN 0.8567,
GaussianNB 0.83, logistic binary accuracy 0.9150 / AUC 0.9651, k-means silhouette
0.2357.

## Bugs found and fixed

1. Lasso coordinate update omitted the current coefficient (α=0 did not reduce to
   OLS).
2. `Pca::inverse_transform` reconstructed only `n_components` rows.
3. `SoftmaxRegression` skipped `fitted = true` on its early-exit path.
4. `nalgebra`'s `QR::solve` panics on rectangular systems — replaced with an
   owned Householder QR least-squares solver.

## Limitations

No gradient boosting, SVM, neural nets, sparse input, `partial_fit`, multi-output
or serde (documented non-goals). Softmax uses backtracking GD rather than L-BFGS
(deterministic but slower). PCA uses covariance eigendecomposition rather than a
literal SVD (equivalent, sign-fixed). `GridSearch` is factory-based rather than
attribute-path mutation. `cross_val_score` takes `&M` to prevent fitted-state
leakage.

## Open question for the lead

The gap analysis ranks this crate last: `anofox-ml` already ships pipeline + CV +
grid search, so the differentiation is the metric definitions and determinism,
not the feature set. Options are recorded in `ROADMAP.md`; no decision taken.
