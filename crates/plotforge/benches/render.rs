//! Criterion benchmarks for scene building and both backends.
//!
//! Run with:
//!
//! ```text
//! cargo bench -p plotforge
//! ```
//!
//! The 100k-point cases used to be dominated by number formatting in the
//! backends; `fmt::push_num` and streaming emission removed that (15.81 → 2.33 ms
//! for `svg/line_100k`), so these now measure attribute emission itself. The scene
//! build stays separate so the two costs remain visible.

use std::hint::black_box;

use criterion::{Criterion, criterion_group, criterion_main};
use plotforge::{Figure, ScaleKind};

#[allow(clippy::cast_precision_loss)]
fn line_data(n: usize) -> (Vec<f64>, Vec<f64>) {
    let x: Vec<f64> = (0..n).map(|i| i as f64 * 0.001).collect();
    let y: Vec<f64> = x
        .iter()
        .map(|v| (v * 7.0).sin() + 0.2 * (v * 31.0).cos())
        .collect();
    (x, y)
}

#[allow(clippy::cast_precision_loss)]
fn heatmap_data(n: usize) -> (Vec<f64>, Vec<f64>, Vec<Vec<f64>>) {
    let axis: Vec<f64> = (0..n).map(|i| i as f64).collect();
    let z: Vec<Vec<f64>> = (0..n)
        .map(|row| {
            (0..n)
                .map(|col| ((row * 7 + col * 13) % 29) as f64 / 29.0)
                .collect()
        })
        .collect();
    (axis.clone(), axis, z)
}

fn criterion_benches(c: &mut Criterion) {
    let mut group = c.benchmark_group("plotforge");
    group.sample_size(10);

    let (x, y) = line_data(100_000);
    group.bench_function("scene/line_100k", |b| {
        b.iter(|| {
            let mut fig = Figure::new(6.0, 4.0);
            fig.axes(0).line(black_box(&x), black_box(&y));
            black_box(fig.scene())
        });
    });
    group.bench_function("svg/line_100k", |b| {
        b.iter(|| {
            let mut fig = Figure::new(6.0, 4.0);
            fig.axes(0).line(black_box(&x), black_box(&y));
            black_box(fig.svg())
        });
    });
    group.bench_function("pdf/line_100k", |b| {
        b.iter(|| {
            let mut fig = Figure::new(6.0, 4.0);
            fig.axes(0).line(black_box(&x), black_box(&y));
            black_box(fig.pdf())
        });
    });

    let (sx, sy) = line_data(50_000);
    group.bench_function("svg/scatter_50k", |b| {
        b.iter(|| {
            let mut fig = Figure::new(6.0, 4.0);
            fig.axes(0).scatter(black_box(&sx), black_box(&sy));
            black_box(fig.svg())
        });
    });

    let (hx, hy, hz) = heatmap_data(100);
    group.bench_function("svg/heatmap_10k", |b| {
        b.iter(|| {
            let mut fig = Figure::new(6.0, 5.0);
            fig.axes(0)
                .heatmap(black_box(&hx), black_box(&hy), black_box(&hz));
            black_box(fig.svg())
        });
    });

    let lx: Vec<f64> = (0..10_000)
        .map(|i| 10f64.powf(f64::from(i) / 1000.0))
        .collect();
    let ly: Vec<f64> = lx.iter().map(|v| 2.0 * v.powf(1.5)).collect();
    group.bench_function("svg/loglog_10k", |b| {
        b.iter(|| {
            let mut fig = Figure::new(5.0, 4.0);
            fig.axes(0).line(black_box(&lx), black_box(&ly));
            fig.axes(0)
                .set_xscale(ScaleKind::Log10)
                .set_yscale(ScaleKind::Log10);
            black_box(fig.svg())
        });
    });

    group.finish();
}

criterion_group!(benches, criterion_benches);
criterion_main!(benches);
