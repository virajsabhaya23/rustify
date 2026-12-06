//! Criterion benchmarks for the numeric kernels.
//!
//! Run with `cargo bench -p numforge`. Sample sizes are deliberately small so
//! the whole suite finishes in well under a minute on a laptop.

// Bench/test code indexes with integers and converts freely; the numeric-cast
// lints that the library allows crate-wide must be allowed per target here.
#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_lossless
)]

use criterion::{Criterion, criterion_group, criterion_main};
use numforge::dist::{Continuous, Normal};
use numforge::interp::CubicSpline;
use numforge::{ode, optimize, quad, roots, special};
use std::hint::black_box;
use std::time::Duration;

fn bench_special(c: &mut Criterion) {
    let xs: Vec<f64> = (0..10_000usize).map(|i| 0.5 + (i as f64) * 1e-4).collect();
    let mut group = c.benchmark_group("special");
    group.bench_function("ln_gamma/10k", |b| {
        b.iter(|| {
            let mut acc = 0.0;
            for &x in &xs {
                acc += special::ln_gamma(black_box(x)).unwrap();
            }
            acc
        });
    });
    group.bench_function("gamma/10k", |b| {
        b.iter(|| {
            let mut acc = 0.0;
            for &x in &xs {
                acc += special::gamma(black_box(x)).unwrap();
            }
            acc
        });
    });
    group.bench_function("erf/10k", |b| {
        b.iter(|| {
            let mut acc = 0.0;
            for &x in &xs {
                acc += special::erf(black_box(x)).unwrap();
            }
            acc
        });
    });
    group.bench_function("betainc/1k", |b| {
        b.iter(|| {
            let mut acc = 0.0;
            for (i, &x) in xs.iter().take(1000).enumerate() {
                acc += special::betainc(2.5, 3.5, black_box(x % 1.0 * 0.99)).unwrap();
                let _ = i;
            }
            acc
        });
    });
    group.bench_function("bessel_j0/10k", |b| {
        b.iter(|| {
            let mut acc = 0.0;
            for &x in &xs {
                acc += special::bessel_j0(black_box(x)).unwrap();
            }
            acc
        });
    });
    group.finish();
}

fn bench_quad(c: &mut Criterion) {
    let opts = quad::QuadOptions {
        rel_tol: 1e-12,
        abs_tol: 1e-14,
        ..quad::QuadOptions::default()
    };
    c.bench_function("quad/exp_decay", |b| {
        b.iter(|| quad::integrate(|x: f64| (-x * x).exp(), 0.0, 10.0, black_box(&opts)).unwrap());
    });
    c.bench_function("quad/oscillatory", |b| {
        b.iter(|| {
            quad::integrate(
                |x: f64| (10.0 * x).sin() / (1.0 + x * x),
                0.0,
                20.0,
                black_box(&opts),
            )
            .unwrap()
        });
    });
}

fn bench_interp(c: &mut Criterion) {
    let n = 1_000usize;
    let xs: Vec<f64> = (0..n).map(|i| i as f64 / (n - 1) as f64).collect();
    let ys: Vec<f64> = xs.iter().map(|x| (3.0 * x).sin()).collect();
    let queries: Vec<f64> = (0..10_000usize)
        .map(|i| (i as f64 / 10_000.0) * 0.999)
        .collect();
    c.bench_function("interp/cubic_spline_build_1k", |b| {
        b.iter(|| CubicSpline::not_a_knot(black_box(&xs), black_box(&ys)).unwrap());
    });
    let spline = CubicSpline::not_a_knot(&xs, &ys).unwrap();
    // The per-point API, kept for comparison with the vectorised path below.
    c.bench_function("interp/cubic_spline_eval_10k", |b| {
        b.iter(|| {
            let mut acc = 0.0;
            for &q in &queries {
                acc += spline.eval(black_box(q)).unwrap();
            }
            acc
        });
    });
    c.bench_function("interp/cubic_spline_eval_many_10k", |b| {
        b.iter(|| spline.eval_many(black_box(&queries)).unwrap());
    });
}

fn bench_ode(c: &mut Criterion) {
    let opts = ode::OdeOptions {
        rtol: 1e-8,
        atol: 1e-10,
        ..ode::OdeOptions::default()
    };
    c.bench_function("ode/harmonic_oscillator", |b| {
        b.iter(|| {
            ode::solve_ivp(
                |_t, y| vec![y[1], -y[0]],
                (0.0, 20.0),
                &[1.0, 0.0],
                black_box(&opts),
            )
            .unwrap()
        });
    });
}

fn bench_dist(c: &mut Criterion) {
    let n = Normal::standard();
    let xs: Vec<f64> = (0..10_000usize).map(|i| -4.0 + (i as f64) * 8e-4).collect();
    c.bench_function("dist/normal_cdf_10k", |b| {
        b.iter(|| {
            let mut acc = 0.0;
            for &x in &xs {
                acc += n.cdf(black_box(x));
            }
            acc
        });
    });
}

fn bench_optimize(c: &mut Criterion) {
    c.bench_function("optimize/brentq", |b| {
        b.iter(|| {
            roots::brentq(
                |x: f64| x.cos() - x,
                0.0,
                1.0,
                &roots::RootOptions::default(),
            )
            .unwrap()
        });
    });
    c.bench_function("optimize/bfgs_rosenbrock", |b| {
        b.iter(|| {
            optimize::bfgs(
                |v: &[f64]| (1.0 - v[0]).powi(2) + 100.0 * (v[1] - v[0] * v[0]).powi(2),
                &[-1.2, 1.0],
                &optimize::OptOptions::default(),
            )
            .unwrap()
        });
    });
}

criterion_group! {
    name = benches;
    config = Criterion::default()
        .sample_size(10)
        .warm_up_time(Duration::from_millis(100))
        .measurement_time(Duration::from_millis(600));
    targets = bench_special, bench_quad, bench_interp, bench_ode, bench_dist, bench_optimize
}
criterion_main!(benches);
