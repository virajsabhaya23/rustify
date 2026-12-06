//! End-to-end learning quality, determinism, leakage and edge cases.
#![allow(missing_docs)]

mod common;

use learnforge::prelude::*;

#[test]
fn softmax_learns_three_gaussian_blobs() {
    let (x, y) = common::blobs(60, 4, 101);
    let mut model = Pipeline::new()
        .transform(StandardScaler::default())
        .classify(SoftmaxRegression::default().max_iter(400));
    model.fit(&x, &y).unwrap();
    let predictions = model.predict(&x).unwrap();
    let accuracy = metrics::accuracy(&y, &predictions);
    assert!(accuracy > 0.95, "softmax accuracy {accuracy}");
    let probabilities = model.predict_proba(&x).unwrap();
    assert_eq!(probabilities.len(), x.n_rows());
    for row in &probabilities {
        let sum: f64 = row.iter().sum();
        assert!((sum - 1.0).abs() < 1e-9);
    }
}

#[test]
fn logistic_separates_two_blobs_and_reports_convergence() {
    let (all, labels) = common::blobs(50, 3, 102);
    // Keep the two linearly separable classes only.
    let keep: Vec<usize> = (0..labels.len())
        .filter(|&index| labels[index] < 2)
        .collect();
    let x = all.take_rows(&keep).unwrap();
    let binary: Vec<usize> = keep.iter().map(|&index| labels[index]).collect();
    let mut model = Pipeline::new()
        .transform(StandardScaler::default())
        .classify(LogisticRegression::default());
    model.fit(&x, &binary).unwrap();
    let accuracy = metrics::accuracy(&binary, &model.predict(&x).unwrap());
    assert!(accuracy > 0.98, "logistic accuracy {accuracy}");
    assert!(model.estimator().n_iter() > 0);
    assert_eq!(model.n_classes(), 2);
}

#[test]
fn every_classifier_beats_a_high_bar_on_blobs() {
    let (x, y) = common::blobs(50, 4, 103);
    let folds = StratifiedKFold::new(3).unwrap().random_state(9);
    let candidates: Vec<(&str, f64)> = vec![
        ("knn", {
            let mut model = KNeighborsClassifier::new().n_neighbors(3);
            model.fit(&x, &y).unwrap();
            metrics::accuracy(&y, &model.predict(&x).unwrap())
        }),
        ("tree", {
            let mut model = DecisionTreeClassifier::new().max_depth(6);
            model.fit(&x, &y).unwrap();
            metrics::accuracy(&y, &model.predict(&x).unwrap())
        }),
        ("forest", {
            let mut model = RandomForestClassifier::new()
                .n_estimators(40)
                .max_depth(6)
                .random_state(7);
            model.fit(&x, &y).unwrap();
            metrics::accuracy(&y, &model.predict(&x).unwrap())
        }),
        ("gaussian_nb", {
            let mut model = GaussianNb::new();
            model.fit(&x, &y).unwrap();
            metrics::accuracy(&y, &model.predict(&x).unwrap())
        }),
    ];
    for (name, accuracy) in candidates {
        assert!(accuracy > 0.95, "{name} accuracy {accuracy}");
    }
    // Cross-validated numbers must also be strong.
    let forest = RandomForestClassifier::new()
        .n_estimators(30)
        .max_depth(6)
        .random_state(11);
    let scores = cross_val_score(&forest, &x, &y, &folds, metrics::accuracy).unwrap();
    assert_eq!(scores.len(), 3);
    assert!(scores.iter().sum::<f64>() / 3.0 > 0.94);
}

#[test]
fn training_is_reproducible_for_a_fixed_seed() {
    let (x, y) = common::blobs(40, 3, 104);
    let mut first = RandomForestClassifier::new()
        .n_estimators(20)
        .max_depth(5)
        .random_state(123);
    first.fit(&x, &y).unwrap();
    let mut second = RandomForestClassifier::new()
        .n_estimators(20)
        .max_depth(5)
        .random_state(123);
    second.fit(&x, &y).unwrap();
    assert_eq!(first.predict(&x).unwrap(), second.predict(&x).unwrap());

    let mut first = KMeans::new(3).unwrap().random_state(5).n_init(3);
    first.fit(&x).unwrap();
    let mut second = KMeans::new(3).unwrap().random_state(5).n_init(3);
    second.fit(&x).unwrap();
    assert!((first.inertia() - second.inertia()).abs() < 1e-12);
    assert_eq!(first.predict(&x).unwrap(), second.predict(&x).unwrap());
}

#[test]
fn cross_validation_is_leakage_free() {
    let (x, y) = common::blobs(30, 3, 105);
    let cv = StratifiedKFold::new(4).unwrap().random_state(2);
    let build = || {
        Pipeline::new()
            .transform(StandardScaler::default())
            .classify(SoftmaxRegression::default().max_iter(200))
    };
    let scores = cross_val_score(&build(), &x, &y, &cv, metrics::accuracy).unwrap();

    // Manual fold-by-fold refit must reproduce the same scores exactly.
    let folds = cv.split(&y).unwrap();
    let manual: Vec<f64> = folds
        .iter()
        .map(|(train, test)| {
            let mut model = build();
            let x_train = x.take_rows(train).unwrap();
            let y_train: Vec<usize> = train.iter().map(|&index| y[index]).collect();
            model.fit(&x_train, &y_train).unwrap();
            let x_test = x.take_rows(test).unwrap();
            let predictions = model.predict(&x_test).unwrap();
            let truth: Vec<usize> = test.iter().map(|&index| y[index]).collect();
            metrics::accuracy(&truth, &predictions)
        })
        .collect();
    for (a, b) in scores.iter().zip(&manual) {
        assert!((a - b).abs() < 1e-12, "{a} != {b}");
    }

    // The scaler must be fitted per fold: fold means differ.
    let means: Vec<f64> = folds
        .iter()
        .map(|(train, _)| {
            let mut scaler = StandardScaler::default();
            scaler.fit(&x.take_rows(train).unwrap()).unwrap();
            scaler.mean()[0]
        })
        .collect();
    let spread = means.iter().copied().fold(f64::NEG_INFINITY, f64::max)
        - means.iter().copied().fold(f64::INFINITY, f64::min);
    assert!(spread > 1e-9, "fold means did not differ: {means:?}");
}

#[test]
fn grid_search_is_deterministic_and_ordered() {
    let (x, y) = common::blobs(25, 2, 106);
    let cv = StratifiedKFold::new(3).unwrap().random_state(4);
    let grid = param_grid! { "c" => [0.01, 1.0, 100.0] };
    let run = || {
        GridSearch::new(grid.clone())
            .fit(
                |params| {
                    let c = params.get_or("c", 1.0);
                    Pipeline::new()
                        .transform(StandardScaler::default())
                        .classify(SoftmaxRegression::new(c).unwrap())
                },
                &x,
                &y,
                &cv,
                metrics::accuracy,
            )
            .unwrap()
    };
    let first = run();
    let second = run();
    assert_eq!(first.n_candidates(), 3);
    assert_eq!(first.candidates[0].0.get("c"), Some(0.01));
    assert_eq!(first.candidates[2].0.get("c"), Some(100.0));
    assert_eq!(first.best_params, second.best_params);
    assert!((first.best_score - second.best_score).abs() < 1e-15);
    assert!(first.best_score >= first.candidates[0].1);
}

#[test]
fn cross_val_predict_covers_every_row() {
    let (x, y) = common::blobs(20, 2, 107);
    let cv = KFold::new(4).unwrap().shuffle(true).random_state(8);
    let model = KNeighborsClassifier::new().n_neighbors(3);
    let predictions = cross_val_predict(&model, &x, &y, &cv).unwrap();
    assert_eq!(predictions.len(), x.n_rows());
    assert!(predictions.iter().all(|&label| label < 3));
    let accuracy = metrics::accuracy(&y, &predictions);
    assert!(accuracy > 0.9, "out-of-fold accuracy {accuracy}");
}

#[test]
fn stratified_folds_keep_class_balance() {
    let y = vec![0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 1, 1, 2, 2, 2, 2, 2, 2];
    let cv = StratifiedKFold::new(3).unwrap();
    let folds = cv.split(&y).unwrap();
    for (_, test) in &folds {
        assert_ne!(test.len(), 0);
        let mut counts = [0_usize; 3];
        for &index in test {
            counts[y[index]] += 1;
        }
        assert_eq!(counts, [2, 2, 2]);
    }
}

#[test]
fn train_test_split_is_disjoint_and_sized() {
    let (x, y) = common::blobs(30, 2, 108);
    let split = train_test_split(&x, &y, 0.25, 5, true).unwrap();
    assert_eq!(split.x_train.n_rows(), 67);
    assert_eq!(split.x_test.n_rows(), 23);
    assert_eq!(split.y_train.len(), 67);
    assert_eq!(split.y_test.len(), 23);
    assert_eq!(split.x_train.n_rows() + split.x_test.n_rows(), x.n_rows());
    assert_eq!(split.x_test.n_cols(), x.n_cols());
}

#[test]
fn transformers_expand_and_select_features() {
    let table = Table::from_csv_str("a,b\n0,1\n1,2\n2,1").unwrap();
    let mut encoder = OneHotEncoder::new();
    let indicators = encoder.fit_transform(&table).unwrap();
    assert_eq!(indicators.n_cols(), 5); // a: 3 categories, b: 2 categories
    let row = indicators.row(0).unwrap();
    assert!(
        row.iter()
            .all(|value| value.abs() < 1e-12 || (value - 1.0).abs() < 1e-12)
    );

    let mut polynomial = PolynomialFeatures::new(2).include_bias(true);
    let expanded = polynomial.fit_transform(&table).unwrap();
    assert_eq!(expanded.names()[0], "1");
    assert!(expanded.names().iter().any(|name| name == "a^2"));
    assert!(expanded.names().iter().any(|name| name == "a b"));

    let mut selector = VarianceThreshold::new(0.0);
    let constant = Table::from_csv_str("keep,drop\n1,5\n2,5\n3,5").unwrap();
    let selected = selector.fit_transform(&constant).unwrap();
    assert_eq!(selected.names(), &["keep".to_string()]);
}

#[test]
fn imputer_fills_missing_values() {
    let table = Table::new(vec!["x".to_string()], vec![vec![1.0, f64::NAN, 3.0]]).unwrap();
    let mut imputer = SimpleImputer::new(ImputeStrategy::Mean);
    let filled = imputer.fit_transform(&table).unwrap();
    assert_eq!(filled.column("x").unwrap(), &[1.0, 2.0, 3.0]);
}

#[test]
fn edge_cases_return_errors_not_panics() {
    let (x, y) = common::blobs(10, 2, 109);

    // Single class.
    let single = vec![0_usize; y.len()];
    let mut logistic = LogisticRegression::default();
    assert!(matches!(
        logistic.fit(&x, &single),
        Err(Error::NotEnoughClasses { .. })
    ));
    let mut forest = RandomForestClassifier::new();
    assert!(matches!(
        forest.fit(&x, &single),
        Err(Error::NotEnoughClasses { .. })
    ));

    // k greater than the sample count.
    assert!(KFold::new(50).unwrap().split(&y).is_err());
    assert!(KMeans::new(50).unwrap().fit(&x).is_err());
    let mut knn = KNeighborsClassifier::new().n_neighbors(50);
    knn.fit(&x, &y).unwrap();
    assert!(knn.predict(&x).is_err());

    // Mismatched lengths.
    let mut regression = LinearRegression::new();
    assert!(matches!(
        regression.fit(&x, &[1.0, 2.0]),
        Err(Error::DimensionMismatch { .. })
    ));

    // Non-finite features.
    let dirty = Table::new(
        vec!["x".to_string()],
        vec![vec![1.0, f64::NAN, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0]],
    )
    .unwrap();
    let mut scaler = StandardScaler::default();
    assert!(matches!(scaler.fit(&dirty), Err(Error::NonFinite { .. })));

    // NaN in prediction is rejected rather than poisoning the output.
    let mut model = LinearRegression::new();
    model
        .fit(&x.select(&["f0"]).unwrap(), x.column("f1").unwrap())
        .unwrap();
    let bad = Table::new(vec!["f0".to_string()], vec![vec![f64::INFINITY]]).unwrap();
    assert!(model.predict(&bad).is_err());

    // Unfitted estimators.
    let mut unfitted = LinearRegression::new();
    assert!(matches!(unfitted.predict(&x), Err(Error::NotFitted)));
    let error = unfitted.fit(&x, x.column("f0").unwrap());
    assert!(error.is_ok());
}

#[test]
fn zero_variance_features_are_scaled_safely() {
    let table = Table::from_csv_str("a,b\n1,5\n2,5\n3,5").unwrap();
    let mut scaler = StandardScaler::default();
    let standardised = scaler.fit_transform(&table).unwrap();
    assert_eq!(scaler.scale()[1], 1.0);
    for value in standardised.column("b").unwrap() {
        assert!(value.is_finite());
        assert!(value.abs() < 1e-12);
    }
}

#[test]
fn multinomial_naive_bayes_tracks_counts() {
    let table = Table::from_csv_str("w1,w2,y\n2,0,0\n3,1,0\n0,4,1\n1,5,1").unwrap();
    let (x, y) = table.split_target("y").unwrap();
    let mut model = MultinomialNb::new().alpha(1.0);
    model.fit(&x, &y).unwrap();
    assert!(metrics::accuracy(&y, &model.predict(&x).unwrap()) >= 0.99);

    let negative = Table::new(vec!["a".to_string()], vec![vec![-1.0, 2.0, 3.0, 4.0]]).unwrap();
    let target = vec![0, 1, 0, 1];
    let mut model = MultinomialNb::new();
    assert!(model.fit(&negative, &target).is_err());
}
