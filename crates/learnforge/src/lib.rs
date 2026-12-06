//! scikit-learn-shaped machine learning in Rust: transformers, pipelines,
//! cross-validation and grid search, sharing one small `Table` type.
//!
//! The crate is deliberately a *glue layer*. Rust already has good estimators;
//! what it lacks is the composition layer that makes them usable together:
//! [`Pipeline`], [`cross_val_score`], [`GridSearch`] and a metric suite with
//! explicitly defined averaging modes.
//!
//! # Example
//!
//! ```
//! use learnforge::prelude::*;
//!
//! let csv = "x1,x2,y\n\
//!            1.0,1.1,0\n\
//!            1.2,0.9,0\n\
//!            0.8,1.0,0\n\
//!            5.0,5.1,1\n\
//!            5.2,4.9,1\n\
//!            4.8,5.0,1";
//! let table = Table::from_csv_str(csv).unwrap();
//! let (x, y) = table.split_target("y").unwrap();
//!
//! let mut model = Pipeline::new()
//!     .transform(StandardScaler::default())
//!     .classify(LogisticRegression::default());
//! model.fit(&x, &y).unwrap();
//!
//! let predictions = model.predict(&x).unwrap();
//! assert_eq!(predictions.len(), 6);
//! assert!(metrics::accuracy(&y, &predictions) >= 0.99);
//! ```
//!
//! # What works in 0.1
//!
//! Transformers (scalers, one-hot, imputer, PCA, polynomial features, variance
//! threshold), linear/tree/forest/neighbours/naive-Bayes/k-means estimators,
//! pipelines, k-fold and stratified k-fold cross-validation, grid search and a
//! metric suite with binary/macro/micro/weighted averaging.
//!
//! # What does not
//!
//! No gradient boosting, no SVMs, no neural networks (use `burn` or `candle`), no
//! sparse inputs, no `partial_fit`, no multi-output regression and no
//! serialisation. Nothing in that list is stubbed: the types do not exist.
//!
//! Determinism is a hard guarantee for a fixed seed: every stochastic estimator
//! ([`RandomForestClassifier`], [`KMeans`], shuffled folds) takes a seed and
//! defaults to a fixed one.

// See docs/lints.md for the rationale behind each exception.
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss
)]

// Numeric code legitimately converts between `usize` counts and `f64`; the
// casts above are bounded by the data sizes we accept (rows/classes < 2^53).

pub mod cluster;
pub mod error;
pub mod forest;
pub mod linear;
pub mod metrics;
pub mod model_selection;
pub mod naive_bayes;
pub mod neighbors;
pub mod pipeline;
pub mod table;
pub mod transform;
pub mod tree;

pub use cluster::KMeans;
pub use error::{Error, Result};
pub use forest::{RandomForestClassifier, RandomForestRegressor};
pub use linear::{Lasso, LinearRegression, LogisticRegression, Ridge, SoftmaxRegression};
pub use model_selection::{
    GridSearch, KFold, ParamGrid, ParamSet, SearchResult, Splitter, StratifiedKFold,
    TrainTestSplit, cross_val_predict, cross_val_score, train_test_split,
};
pub use naive_bayes::{GaussianNb, MultinomialNb};
pub use neighbors::{KNeighborsClassifier, KNeighborsRegressor};
pub use pipeline::{Classifier, Pipeline, RegPipeline, Regressor, Transformer, Unset};
pub use table::Table;
pub use transform::{
    ImputeStrategy, MinMaxScaler, OneHotEncoder, Pca, PolynomialFeatures, RobustScaler,
    SimpleImputer, StandardScaler, VarianceThreshold,
};
pub use tree::{Criterion, DecisionTreeClassifier, DecisionTreeRegressor};

/// Everything a typical model needs.
pub mod prelude {
    pub use crate::error::{Error, Result};
    pub use crate::metrics;
    pub use crate::model_selection::{
        GridSearch, KFold, ParamGrid, ParamSet, SearchResult, Splitter, StratifiedKFold,
        TrainTestSplit, cross_val_predict, cross_val_score, train_test_split,
    };
    pub use crate::param_grid;
    pub use crate::pipeline::{Classifier, Pipeline, RegPipeline, Regressor, Transformer};
    pub use crate::table::Table;
    pub use crate::transform::{
        ImputeStrategy, MinMaxScaler, OneHotEncoder, Pca, PolynomialFeatures, RobustScaler,
        SimpleImputer, StandardScaler, VarianceThreshold,
    };
    pub use crate::{Criterion, DecisionTreeClassifier, DecisionTreeRegressor};
    pub use crate::{
        GaussianNb, KNeighborsClassifier, KNeighborsRegressor, MultinomialNb,
        RandomForestClassifier, RandomForestRegressor,
    };
    pub use crate::{
        KMeans, Lasso, LinearRegression, LogisticRegression, Ridge, SoftmaxRegression,
    };
}
