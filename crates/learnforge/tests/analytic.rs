//! Analytic checks: closed-form solutions, identities and invariances.
#![allow(missing_docs, clippy::cast_precision_loss)]

mod common;

use learnforge::prelude::*;

fn close(a: f64, b: f64, tolerance: f64) {
    assert!(
        (a - b).abs() <= tolerance,
        "expected {b}, got {a} (tolerance {tolerance})"
    );
}

#[test]
fn ols_matches_normal_equations() {
    let (x, y) = common::regression(200, 7);
    let mut model = LinearRegression::new();
    model.fit(&x, &y).unwrap();

    // Recompute the closed form directly: beta = (X'X)^-1 X'y with intercept.
    let x1 = x.column("x1").unwrap();
    let x2 = x.column("x2").unwrap();
    let mean = |values: &[f64]| values.iter().sum::<f64>() / values.len() as f64;
    let (m1, m2, my) = (mean(x1), mean(x2), mean(&y));
    let s11: f64 = x1.iter().map(|v| (v - m1) * (v - m1)).sum();
    let s22: f64 = x2.iter().map(|v| (v - m2) * (v - m2)).sum();
    let s12: f64 = x1.iter().zip(x2).map(|(a, b)| (a - m1) * (b - m2)).sum();
    let s1y: f64 = x1.iter().zip(&y).map(|(a, b)| (a - m1) * (b - my)).sum();
    let s2y: f64 = x2.iter().zip(&y).map(|(a, b)| (a - m2) * (b - my)).sum();
    let det = s11 * s22 - s12 * s12;
    let b1 = (s22 * s1y - s12 * s2y) / det;
    let b2 = (s11 * s2y - s12 * s1y) / det;
    let b0 = my - b1 * m1 - b2 * m2;

    close(model.coefficients()[0], b1, 1e-9);
    close(model.coefficients()[1], b2, 1e-9);
    close(model.intercept(), b0, 1e-9);
    // The data was generated from y = 2 + 3 x1 - 1.5 x2.
    close(model.coefficients()[0], 3.0, 0.02);
    close(model.coefficients()[1], -1.5, 0.02);
    close(model.intercept(), 2.0, 0.02);
}

#[test]
fn ols_recovers_exact_linear_relation() {
    // y = 1 + 3a - b exactly.
    let table = Table::from_csv_str("a,b,y\n0,0,1\n1,0,4\n0,1,0\n2,3,4").unwrap();
    let (x, y) = table.split_target_continuous("y").unwrap();
    let mut model = LinearRegression::new();
    model.fit(&x, &y).unwrap();
    close(model.coefficients()[0], 3.0, 1e-9);
    close(model.coefficients()[1], -1.0, 1e-9);
    close(model.intercept(), 1.0, 1e-9);
}

#[test]
fn ridge_matches_closed_form_for_one_feature() {
    let (x, y) = common::regression(80, 11);
    let features = x.select(&["x1"]).unwrap();
    let alpha = 2.5;
    let mut model = Ridge::new(alpha).unwrap();
    model.fit(&features, &y).unwrap();

    let xs = features.column("x1").unwrap();
    let mean_x = xs.iter().sum::<f64>() / xs.len() as f64;
    let mean_y = y.iter().sum::<f64>() / y.len() as f64;
    let numerator: f64 = xs
        .iter()
        .zip(&y)
        .map(|(a, b)| (a - mean_x) * (b - mean_y))
        .sum();
    let denominator: f64 = xs.iter().map(|a| (a - mean_x) * (a - mean_x)).sum::<f64>() + alpha;
    let expected = numerator / denominator;
    close(model.coefficients()[0], expected, 1e-9);
    close(model.intercept(), mean_y - expected * mean_x, 1e-9);
}

#[test]
fn lasso_with_zero_penalty_approximates_ols() {
    let (x, y) = common::regression(120, 13);
    let mut ols = LinearRegression::new();
    ols.fit(&x, &y).unwrap();
    let mut lasso = Lasso::new(0.0).unwrap().max_iter(5_000).tol(1e-12);
    lasso.fit(&x, &y).unwrap();
    for (a, b) in lasso.coefficients().iter().zip(ols.coefficients()) {
        close(*a, *b, 1e-5);
    }
}

#[test]
fn lasso_shrinks_everything_to_zero_with_a_large_penalty() {
    let (x, y) = common::regression(60, 17);
    let mut lasso = Lasso::new(1e6).unwrap();
    lasso.fit(&x, &y).unwrap();
    for coefficient in lasso.coefficients() {
        assert!(
            coefficient.abs() < 1e-9,
            "coefficient {coefficient} not zero"
        );
    }
}

#[test]
fn pca_components_are_orthonormal_and_sorted() {
    let (x, _) = common::blobs(50, 4, 3);
    let mut pca = Pca::new(3);
    let projected = pca.fit_transform(&x).unwrap();
    assert_eq!(projected.n_cols(), 3);

    for (i, a) in pca.components().iter().enumerate() {
        let norm = a.iter().map(|v| v * v).sum::<f64>().sqrt();
        close(norm, 1.0, 1e-10);
        for b in pca.components().iter().skip(i + 1) {
            let dot: f64 = a.iter().zip(b).map(|(x, y)| x * y).sum();
            close(dot, 0.0, 1e-10);
        }
    }
    let variance = pca.explained_variance();
    assert!(variance[0] >= variance[1] - 1e-12);
    assert!(variance[1] >= variance[2] - 1e-12);

    // Round trip: projecting and inverse-projecting reconstructs the data up to
    // the variance left in the dropped components.
    let reconstructed = pca.inverse_transform(&projected).unwrap();
    let original = x.to_matrix();
    let rebuilt = reconstructed.to_matrix();
    let mut error = 0.0;
    let mut total = 0.0;
    for row in 0..x.n_rows() {
        for column in 0..x.n_cols() {
            let delta = original[(row, column)] - rebuilt[(row, column)];
            error += delta * delta;
            let centered = original[(row, column)] - pca.mean()[column];
            total += centered * centered;
        }
    }
    assert!(
        error <= 0.1 * total,
        "reconstruction error {error} of {total}"
    );
}

#[test]
fn scalers_round_trip() {
    let (x, _) = common::blobs(20, 3, 5);
    let mut standardizer = StandardScaler::default();
    let standardised = standardizer.fit_transform(&x).unwrap();
    let restored = standardizer.inverse_transform(&standardised).unwrap();
    for (name, values) in x.iter() {
        let back = restored.column(name).unwrap();
        for (a, b) in values.iter().zip(back) {
            close(*a, *b, 1e-10);
        }
    }

    let mut minmax = MinMaxScaler::new();
    let unit_scaled = minmax.fit_transform(&x).unwrap();
    let restored = minmax.inverse_transform(&unit_scaled).unwrap();
    for (name, values) in x.iter() {
        let back = restored.column(name).unwrap();
        for (a, b) in values.iter().zip(back) {
            close(*a, *b, 1e-10);
        }
    }
    for (_, values) in unit_scaled.iter() {
        for value in values {
            assert!((-1e-12..=1.0 + 1e-12).contains(value));
        }
    }
}

#[test]
fn standard_scaler_has_zero_mean_and_unit_variance() {
    let (x, _) = common::blobs(40, 3, 9);
    let mut standardizer = StandardScaler::default();
    let normalised = standardizer.fit_transform(&x).unwrap();
    for (_, values) in normalised.iter() {
        let mean = values.iter().sum::<f64>() / values.len() as f64;
        let variance =
            values.iter().map(|v| (v - mean) * (v - mean)).sum::<f64>() / values.len() as f64;
        close(mean, 0.0, 1e-12);
        close(variance, 1.0, 1e-12);
    }
}

#[test]
fn kmeans_inertia_improves_with_more_iterations() {
    let (x, _) = common::blobs(40, 2, 21);
    let mut quick = KMeans::new(3).unwrap().n_init(1).max_iter(1);
    quick.fit(&x).unwrap();
    let mut thorough = KMeans::new(3).unwrap().n_init(1).max_iter(100);
    thorough.fit(&x).unwrap();
    assert!(
        thorough.inertia() <= quick.inertia() + 1e-9,
        "{} > {}",
        thorough.inertia(),
        quick.inertia()
    );
}

#[test]
fn kmeans_predict_matches_fit_labels() {
    let (x, _) = common::blobs(30, 2, 22);
    let mut model = KMeans::new(3).unwrap().random_state(3);
    let labels = model.fit_predict(&x).unwrap();
    let predicted = model.predict(&x).unwrap();
    assert_eq!(labels, predicted);
}

#[test]
fn pipeline_and_regressor_compose() {
    let (x, y) = common::regression(90, 31);
    let mut model = Pipeline::new()
        .transform(StandardScaler::default())
        .regress(LinearRegression::new());
    model.fit(&x, &y).unwrap();
    let predictions = model.predict(&x).unwrap();
    assert!(metrics::r2(&y, &predictions) > 0.999);
}
