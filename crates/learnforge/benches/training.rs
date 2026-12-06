//! Criterion benchmarks for the training hot paths.
#![allow(missing_docs, clippy::cast_precision_loss)]
//!
//! Run with `cargo bench -p learnforge`. The Python baselines live in
//! `benches/python_baseline.py`; only numbers actually measured in this
//! environment belong in `docs/benchmarks.md`.

use std::time::Duration;

use criterion::{Criterion, criterion_group, criterion_main};
use learnforge::prelude::*;
use rand::rngs::StdRng;
use rand::{RngExt, SeedableRng};

fn normal(rng: &mut StdRng) -> f64 {
    let u1: f64 = rng.random_range(1e-12..1.0);
    let u2: f64 = rng.random_range(0.0..1.0);
    (-2.0 * u1.ln()).sqrt() * (2.0 * std::f64::consts::PI * u2).cos()
}

fn blobs(n_per_class: usize, dimensions: usize, seed: u64) -> (Table, Vec<usize>) {
    let centers = [[0.0, 0.0], [6.0, 0.0], [3.0, 5.5]];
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
    (Table::new(names, columns).expect("bench table"), labels)
}

fn bench_logistic(c: &mut Criterion) {
    let (x, y) = blobs(7_000, 20, 1);
    let mut group = c.benchmark_group("logistic");
    group.sample_size(10);
    group.measurement_time(Duration::from_secs(8));
    let scaled = StandardScaler::default().fit_transform(&x).unwrap();
    group.bench_function("softmax_fit_2e4x20_25iter", |b| {
        b.iter(|| {
            let mut model = SoftmaxRegression::default().max_iter(25);
            model.fit(&scaled, &y).unwrap();
        });
    });
    group.finish();
}

fn bench_forest(c: &mut Criterion) {
    let (x, y) = blobs(1_700, 20, 2);
    let mut group = c.benchmark_group("forest");
    group.sample_size(10);
    group.measurement_time(Duration::from_secs(8));
    group.bench_function("fit_50_trees_5000x20", |b| {
        b.iter(|| {
            let mut model = RandomForestClassifier::new()
                .n_estimators(50)
                .max_depth(10)
                .random_state(42);
            model.fit(&x, &y).unwrap();
        });
    });
    group.finish();
}

fn bench_auc(c: &mut Criterion) {
    let mut rng = StdRng::seed_from_u64(3);
    let scores: Vec<f64> = (0..100_000).map(|_| rng.random_range(0.0..1.0)).collect();
    let truth: Vec<usize> = (0..100_000).map(|index| index % 2).collect();
    c.bench_function("roc_auc_1e5", |b| {
        b.iter(|| metrics::roc_auc(&truth, &scores).unwrap());
    });
}

fn bench_scaler(c: &mut Criterion) {
    let (x, _) = blobs(45_000, 20, 4);
    let mut group = c.benchmark_group("scaler");
    group.sample_size(20);
    let mut scaler = StandardScaler::default();
    group.bench_function("fit_transform_1e5x20", |b| {
        b.iter(|| scaler.fit_transform(&x).unwrap());
    });
    group.finish();
}

fn bench_cv(c: &mut Criterion) {
    let (x, y) = blobs(600, 20, 5);
    let cv = StratifiedKFold::new(5).unwrap().random_state(1);
    let mut group = c.benchmark_group("model_selection");
    group.sample_size(10);
    group.measurement_time(Duration::from_secs(8));
    group.bench_function("cross_val_score_5fold_rf20", |b| {
        b.iter(|| {
            let model = RandomForestClassifier::new()
                .n_estimators(20)
                .max_depth(8)
                .random_state(42);
            cross_val_score(&model, &x, &y, &cv, metrics::accuracy).unwrap();
        });
    });
    group.finish();
}

criterion_group!(
    benches,
    bench_logistic,
    bench_forest,
    bench_auc,
    bench_scaler,
    bench_cv
);
criterion_main!(benches);
