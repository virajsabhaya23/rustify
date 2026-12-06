//! Criterion benchmarks for projection and densification throughput.

use criterion::{Criterion, criterion_group, criterion_main};
use geoproj::{
    AlbersEqualArea, LambertConformalConic, Mercator, Orthographic, Projection, Robinson,
    clip_antimeridian, densify, graticule,
};
use std::hint::black_box;

fn criteria(c: &mut Criterion) {
    let lines = graticule(2.0, 2.0);
    let points: usize = lines.iter().map(Vec::len).sum();

    let mut group = c.benchmark_group("forward_all");
    group.throughput(criterion::Throughput::Elements(points as u64));
    group.bench_function("mercator", |b| {
        let p = Mercator;
        b.iter(|| {
            let total: usize = lines
                .iter()
                .map(|line| p.forward_all(black_box(line)).len())
                .sum();
            black_box(total)
        });
    });
    group.bench_function("robinson", |b| {
        let p = Robinson;
        b.iter(|| {
            let total: usize = lines
                .iter()
                .map(|line| p.forward_all(black_box(line)).iter().flatten().count())
                .sum();
            black_box(total)
        });
    });
    group.bench_function("orthographic", |b| {
        let p = Orthographic::new(0.0, 30.0);
        b.iter(|| {
            let total: usize = lines
                .iter()
                .map(|line| p.forward_all(black_box(line)).iter().flatten().count())
                .sum();
            black_box(total)
        });
    });
    group.bench_function("albers", |b| {
        let p = AlbersEqualArea::new(29.5, 45.5, -96.0, 23.0);
        b.iter(|| {
            let total: usize = lines
                .iter()
                .map(|line| p.forward_all(black_box(line)).iter().flatten().count())
                .sum();
            black_box(total)
        });
    });
    group.bench_function("lambert", |b| {
        let p = LambertConformalConic::new(33.0, 45.0, -96.0, 39.0);
        b.iter(|| {
            let total: usize = lines
                .iter()
                .map(|line| p.forward_all(black_box(line)).iter().flatten().count())
                .sum();
            black_box(total)
        });
    });
    group.finish();

    let coastline = vec![
        geoproj::LonLat::new(-124.0, 48.0),
        geoproj::LonLat::new(-100.0, 30.0),
        geoproj::LonLat::new(-80.0, 25.0),
        geoproj::LonLat::new(-60.0, 45.0),
    ];
    c.bench_function("densify/coastline_1deg", |b| {
        b.iter(|| densify(black_box(&coastline), 1.0));
    });
    let ring = vec![
        geoproj::LonLat::new(170.0, 0.0),
        geoproj::LonLat::new(-170.0, 10.0),
        geoproj::LonLat::new(170.0, 20.0),
    ];
    c.bench_function("clip_antimeridian/ring", |b| {
        b.iter(|| clip_antimeridian(black_box(&ring)));
    });
}

criterion_group!(benches, criteria);
criterion_main!(benches);
