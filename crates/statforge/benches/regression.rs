#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]

//! Criterion benchmarks for the regression core.
//!
//! Run with `cargo bench -p statforge`. The matching Python baselines live in
//! `benches/python_baseline.py`; both are reported in `docs/benchmarks.md`.

use std::hint::black_box;

use criterion::{Criterion, criterion_group, criterion_main};
use statforge::{Arima, Column, CovKind, DataFrame, DesignSpec, Family, Formula, glm, ols};

/// Small deterministic xorshift generator: benchmarks must be reproducible.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        ((self.0 >> 11) as f64) / ((1_u64 << 53) as f64) - 0.5
    }
}

fn linear_frame(n: usize, p: usize) -> (DataFrame, String) {
    let mut rng = Rng(0x2545_F491_4F6C_DD1D);
    let mut frame = DataFrame::new();
    let mut columns: Vec<Vec<f64>> = Vec::with_capacity(p);
    for _ in 0..p {
        columns.push((0..n).map(|_| rng.next()).collect());
    }
    let response: Vec<f64> = (0..n)
        .map(|i| {
            1.0 + (0..p)
                .map(|j| (j as f64 + 1.0) * columns[j][i])
                .sum::<f64>()
                + 0.5 * rng.next()
        })
        .collect();
    frame
        .push_column("y", Column::Numeric(response))
        .expect("fresh frame");
    for (j, column) in columns.into_iter().enumerate() {
        frame
            .push_column(&format!("x{j}"), Column::Numeric(column))
            .expect("unique name");
    }
    let formula = format!(
        "y ~ {}",
        (0..p)
            .map(|j| format!("x{j}"))
            .collect::<Vec<_>>()
            .join(" + ")
    );
    (frame, formula)
}

fn binary_frame(n: usize, p: usize) -> (DataFrame, String) {
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    let mut frame = DataFrame::new();
    let mut columns: Vec<Vec<f64>> = Vec::with_capacity(p);
    for _ in 0..p {
        columns.push((0..n).map(|_| rng.next()).collect());
    }
    let response: Vec<f64> = (0..n)
        .map(|i| {
            let latent = (0..p)
                .map(|j| (j as f64 + 1.0) * columns[j][i])
                .sum::<f64>()
                + 2.0 * rng.next();
            if latent > 0.0 { 1.0 } else { 0.0 }
        })
        .collect();
    frame
        .push_column("y", Column::Numeric(response))
        .expect("fresh frame");
    for (j, column) in columns.into_iter().enumerate() {
        frame
            .push_column(&format!("x{j}"), Column::Numeric(column))
            .expect("unique name");
    }
    let formula = format!(
        "y ~ {}",
        (0..p)
            .map(|j| format!("x{j}"))
            .collect::<Vec<_>>()
            .join(" + ")
    );
    (frame, formula)
}

fn benchmarks(c: &mut Criterion) {
    let (frame, formula) = linear_frame(100_000, 10);
    let model = ols(&frame, &formula).expect("linear benchmark data fits");
    let weights: Vec<f64> = (0..frame.nrows())
        .map(|i| 1.0 + (i % 7) as f64 * 0.1)
        .collect();
    let formula_with_terms =
        Formula::parse("y ~ x0*x1 + x2 + x3 + x4 + x5 + x6 + x7 + x8 + x9").expect("valid");

    c.bench_function("ols_1e5x10", |b| {
        b.iter(|| ols(black_box(&frame), black_box(&formula)).expect("fit"));
    });

    c.bench_function("wls_1e5x10", |b| {
        b.iter(|| {
            statforge::wls(black_box(&frame), black_box(&formula), black_box(&weights))
                .expect("fit")
        });
    });

    c.bench_function("hc3_robust_se_1e5x10", |b| {
        b.iter(|| model.robust_se(CovKind::Hc3).expect("hc3"));
    });

    c.bench_function("design_matrix_1e5x11_terms", |b| {
        b.iter(|| {
            let spec =
                DesignSpec::fit(black_box(&frame), black_box(&formula_with_terms)).expect("spec");
            spec.apply(black_box(&frame)).expect("matrix")
        });
    });

    let (binary, binary_formula) = binary_frame(100_000, 10);
    c.bench_function("logit_irls_1e5x10", |b| {
        b.iter(|| {
            glm(
                black_box(&binary),
                black_box(&binary_formula),
                Family::Binomial,
            )
            .expect("logit")
        });
    });

    // Exact MLE: one 1000-point ARMA(1,1) fit, including the numerical
    // observed-information standard errors.
    let mut rng = Rng(0x2545_F491_4F6C_DD1D);
    let mut series = Vec::with_capacity(1_000);
    let mut previous = 0.0;
    for _ in 0..1_000 {
        previous = 0.7 * previous + rng.next();
        series.push(previous);
    }
    c.bench_function("arima_1e3", |b| {
        b.iter(|| Arima::fit(black_box(&series), 1, 0, 1).expect("fit"));
    });
}

criterion_group! {
    name = regression;
    config = Criterion::default().sample_size(20);
    targets = benchmarks
}
criterion_main!(regression);
