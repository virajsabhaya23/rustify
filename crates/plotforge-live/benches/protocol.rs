//! Criterion benchmarks for rendering, JSON encoding and page generation.
//!
//! Point indices are below 100k, so the `usize` → `f64` conversion is exact.
#![allow(clippy::cast_precision_loss)]

use std::hint::black_box;

use criterion::{Criterion, criterion_group, criterion_main};
use plotforge_live::{Column, Document, PlotSpec, Table};

fn fixture(points: usize) -> Document {
    let x: Vec<f64> = (0..points).map(|index| index as f64 / 100.0).collect();
    let y: Vec<f64> = x.iter().map(|value| value.sin()).collect();
    let y2: Vec<f64> = x.iter().map(|value| value.cos()).collect();
    let table = Table::from_columns(vec![
        ("x".to_string(), Column::Float(x)),
        ("y".to_string(), Column::Float(y)),
        ("y2".to_string(), Column::Float(y2)),
    ])
    .unwrap();

    let mut doc = Document::new("benchmark");
    doc.add_table("t", table);
    for index in 0..4 {
        doc.add_plot(PlotSpec::line("t", "x", "y").title(format!("line {index}")));
    }
    doc.slider("w", 0.0, 1.0, 0.5);
    doc
}

fn protocol_benches(criterion: &mut Criterion) {
    let doc = fixture(10_000);
    let snapshot = doc.snapshot(doc.defaults()).unwrap();

    criterion.bench_function("render/4_plots_10k_points", |bencher| {
        bencher.iter(|| black_box(&doc).snapshot(doc.defaults()).unwrap());
    });
    criterion.bench_function("json/4_plots", |bencher| {
        bencher.iter(|| doc.state_json(black_box(&snapshot)));
    });
    criterion.bench_function("json/parse_state", |bencher| {
        let text = doc.state_json(&snapshot);
        bencher.iter(|| serde_json::from_str::<serde_json::Value>(black_box(&text)).unwrap());
    });
    criterion.bench_function("html/4_plots", |bencher| {
        bencher.iter(|| black_box(&doc).to_html());
    });
}

criterion_group!(benches, protocol_benches);
criterion_main!(benches);
