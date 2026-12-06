//! Criterion benchmarks for math layout.

use criterion::{Criterion, criterion_group, criterion_main};
use mathtext::{FontFace, LayoutOptions, render_math, render_mixed, text_width};
use std::hint::black_box;

fn criteria(c: &mut Criterion) {
    let opts = LayoutOptions::default();
    let display = LayoutOptions {
        display: true,
        ..LayoutOptions::default()
    };

    c.bench_function("render_math/scripts", |b| {
        b.iter(|| render_math(black_box("x_i^2 + y_j^2"), &opts));
    });
    c.bench_function("render_math/fraction", |b| {
        b.iter(|| render_math(black_box(r"\frac{\partial L}{\partial w}"), &opts));
    });
    c.bench_function("render_math/sqrt", |b| {
        b.iter(|| render_math(black_box(r"\sqrt{1 + x^2}"), &opts));
    });
    c.bench_function("render_math/display_sum", |b| {
        b.iter(|| render_math(black_box(r"\sum_{i=1}^{n} w_i x_i"), &display));
    });
    c.bench_function("render_mixed/label", |b| {
        b.iter(|| render_mixed(black_box(r"Loss $\mathcal{L}(\theta)$ (nats)"), &opts));
    });
    c.bench_function("text_width/32_chars", |b| {
        b.iter(|| {
            text_width(
                black_box("The quick brown fox jumps over"),
                FontFace::SansSerif,
                9.0,
                false,
            )
        });
    });
}

criterion_group!(benches, criteria);
criterion_main!(benches);
