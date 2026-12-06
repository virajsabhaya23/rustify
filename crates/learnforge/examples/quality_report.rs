//! Prints measured quality numbers for the 0.1 estimators on a synthetic
//! three-class dataset.
//!
//! Run with `cargo run --release --example quality_report`. The dataset is
//! generated from a fixed seed, so the numbers are reproducible.
//!
//! These are *training-set* numbers for a smoke check of the implementations,
//! not a claim about generalisation; the cross-validated figure in each block is
//! the honest one.
#![allow(clippy::cast_precision_loss)]

use learnforge::prelude::*;
use rand::rngs::StdRng;
use rand::{RngExt, SeedableRng};

fn normal(rng: &mut StdRng) -> f64 {
    let u1: f64 = rng.random_range(1e-12..1.0);
    let u2: f64 = rng.random_range(0.0..1.0);
    (-2.0 * u1.ln()).sqrt() * (2.0 * std::f64::consts::PI * u2).cos()
}

fn blobs(n_per_class: usize, dimensions: usize, seed: u64, spread: f64) -> (Table, Vec<usize>) {
    let centers = [
        [0.0 * spread, 0.0 * spread],
        [6.0 * spread, 0.0 * spread],
        [3.0 * spread, 5.5 * spread],
    ];
    let mut rng = StdRng::seed_from_u64(seed);
    let mut columns = vec![Vec::new(); dimensions];
    let mut labels = Vec::new();
    for (class, center) in centers.iter().enumerate() {
        for _ in 0..n_per_class {
            for (dimension, column) in columns.iter_mut().enumerate() {
                let offset = match dimension {
                    0 => center[0],
                    1 => center[1],
                    _ => 0.0,
                };
                column.push(offset + normal(&mut rng));
            }
            labels.push(class);
        }
    }
    let names = (0..dimensions).map(|index| format!("f{index}")).collect();
    (Table::new(names, columns).expect("table"), labels)
}

fn report(name: &str, truth: &[usize], predicted: &[usize]) {
    let accuracy = metrics::accuracy(truth, predicted);
    let (_, _, f1) =
        metrics::precision_recall_f1(truth, predicted, metrics::Average::Macro).expect("f1");
    println!("{name:<22} accuracy={accuracy:.4} macro_f1={f1:.4}");
}

fn evaluate(label: &str, spread: f64) -> Result<()> {
    let (x, y) = blobs(100, 4, 2026, spread);
    println!(
        "\n== {label}: {} rows x {} features, 3 classes ==",
        x.n_rows(),
        x.n_cols()
    );

    let mut softmax = Pipeline::new()
        .transform(StandardScaler::default())
        .classify(SoftmaxRegression::default().max_iter(400));
    softmax.fit(&x, &y)?;
    report("softmax", &y, &softmax.predict(&x)?);

    let forest = RandomForestClassifier::new()
        .n_estimators(60)
        .max_depth(8)
        .random_state(42);
    let folds = StratifiedKFold::new(5)?.random_state(7);
    let scores = cross_val_score(&forest, &x, &y, &folds, metrics::accuracy)?;
    let mean = scores.iter().sum::<f64>() / scores.len() as f64;
    println!("random forest          {mean:.4} (5-fold mean, folds={scores:?})");

    let mut forest = forest;
    forest.fit(&x, &y)?;
    report("random forest (fit)", &y, &forest.predict(&x)?);

    let mut knn = KNeighborsClassifier::new().n_neighbors(5);
    knn.fit(&x, &y)?;
    report("k-nearest-neighbours", &y, &knn.predict(&x)?);

    let mut tree = DecisionTreeClassifier::new().max_depth(8).random_state(42);
    tree.fit(&x, &y)?;
    report("decision tree", &y, &tree.predict(&x)?);

    let mut bayes = GaussianNb::new();
    bayes.fit(&x, &y)?;
    report("gaussian naive bayes", &y, &bayes.predict(&x)?);

    // Binary subset for a ranking metric.
    let keep: Vec<usize> = (0..y.len()).filter(|&index| y[index] < 2).collect();
    let binary_x = x.take_rows(&keep)?;
    let binary_y: Vec<usize> = keep.iter().map(|&index| y[index]).collect();
    let mut logistic = Pipeline::new()
        .transform(StandardScaler::default())
        .classify(LogisticRegression::default());
    logistic.fit(&binary_x, &binary_y)?;
    let probabilities = logistic.predict_proba(&binary_x)?;
    let ranking_scores: Vec<f64> = probabilities.iter().map(|row| row[1]).collect();
    println!(
        "logistic binary        accuracy={:.4} roc_auc={:.4}",
        metrics::accuracy(&binary_y, &logistic.predict(&binary_x)?),
        metrics::roc_auc(&binary_y, &ranking_scores)?
    );

    let mut kmeans = KMeans::new(3)?.random_state(42).n_init(10);
    let clusters = kmeans.fit_predict(&x)?;
    println!(
        "k-means                inertia={:.2} silhouette={:.4}",
        kmeans.inertia(),
        metrics::silhouette(&x, &clusters)?
    );
    Ok(())
}

fn main() -> Result<()> {
    evaluate("well separated", 1.0)?;
    evaluate("overlapping", 0.42)?;
    Ok(())
}
