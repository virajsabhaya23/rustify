//! Print the SVG and PDF size of a 10k-point scatter figure.
//!
//! ```text
//! cargo run --release -p plotforge --example scatter_size
//! ```
//!
//! The figure matches the size row in `docs/benchmarks.md`: 6 x 4 in, default
//! circle markers, opaque.

use plotforge::Figure;

#[allow(clippy::cast_precision_loss)]
fn main() {
    let n: usize = 10_000;
    let x: Vec<f64> = (0..n).map(|i| i as f64 * 0.01).collect();
    let y: Vec<f64> = x.iter().map(|v| v.sin()).collect();
    let mut fig = Figure::new(6.0, 4.0);
    fig.axes(0).scatter(&x, &y);
    let svg = fig.svg();
    let pdf = fig.pdf();
    println!(
        "10k scatter: {} B SVG ({} <path>), {} B PDF",
        svg.len(),
        svg.matches("<path").count(),
        pdf.len()
    );
}
