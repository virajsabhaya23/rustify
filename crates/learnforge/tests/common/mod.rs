//! Shared synthetic-data helpers for the integration tests.
#![allow(missing_docs, dead_code)]

use learnforge::Table;
use rand::rngs::StdRng;
use rand::{RngExt, SeedableRng};

/// Deterministic standard-normal sample (Box–Muller).
fn normal(rng: &mut StdRng) -> f64 {
    let u1: f64 = rng.random_range(1e-12..1.0);
    let u2: f64 = rng.random_range(0.0..1.0);
    (-2.0 * u1.ln()).sqrt() * (2.0 * std::f64::consts::PI * u2).cos()
}

/// Three well-separated Gaussian blobs in `dimensions` dimensions.
///
/// The first two dimensions carry the signal; the rest are noise. Labels are
/// contiguous `0..3`.
pub(crate) fn blobs(n_per_class: usize, dimensions: usize, seed: u64) -> (Table, Vec<usize>) {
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
    (Table::new(names, columns).expect("blob table"), labels)
}

/// Two-dimensional regression data from `y = 2 + 3 x1 - 1.5 x2` with noise.
pub(crate) fn regression(n: usize, seed: u64) -> (Table, Vec<f64>) {
    let mut rng = StdRng::seed_from_u64(seed);
    let mut x1 = Vec::with_capacity(n);
    let mut x2 = Vec::with_capacity(n);
    let mut y = Vec::with_capacity(n);
    for _ in 0..n {
        let a = normal(&mut rng) * 2.0;
        let b = normal(&mut rng);
        x1.push(a);
        x2.push(b);
        y.push(2.0 + 3.0 * a - 1.5 * b + normal(&mut rng) * 0.01);
    }
    let table = Table::new(vec!["x1".to_string(), "x2".to_string()], vec![x1, x2])
        .expect("regression table");
    (table, y)
}
