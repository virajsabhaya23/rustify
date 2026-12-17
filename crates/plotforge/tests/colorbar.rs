//! Colour-bar ticks against matplotlib's default vertical `Colorbar`.
//!
//! The reference values in `tests/golden/colorbar_reference.json` were
//! produced by `scripts/colorbar_reference.py`, which reads the ticks a
//! matplotlib 3.11.2 colour bar places and keeps the visible ones. This is an
//! independent witness: it shares no tick arithmetic with
//! `plotforge::scale::nice_ticks`.
//!
//! Regenerate the fixture with
//! `uv run --with matplotlib==3.11.2 --with numpy scripts/colorbar_reference.py`.

use plotforge::scale::nice_ticks;
use plotforge::{ColorbarOrientation, Figure, Theme};

fn fixture() -> serde_json::Value {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/golden/colorbar_reference.json"
    );
    let text = std::fs::read_to_string(path).expect("read colour-bar reference");
    serde_json::from_str(&text).expect("parse colour-bar reference")
}

fn numbers(value: &serde_json::Value) -> Vec<f64> {
    value
        .as_array()
        .expect("array")
        .iter()
        .map(|item| item.as_f64().expect("number"))
        .collect()
}

fn assert_same(label: &str, actual: &[f64], expected: &[f64]) {
    assert_eq!(
        actual.len(),
        expected.len(),
        "{label}: length {} != {} ({actual:?} vs {expected:?})",
        actual.len(),
        expected.len()
    );
    for (index, (got, want)) in actual.iter().zip(expected).enumerate() {
        let error = (got - want).abs();
        assert!(
            error <= 1e-12 * want.abs().max(1.0),
            "{label}[{index}]: {got} != {want} (error {error:e})"
        );
    }
}

#[test]
fn colorbar_ticks_match_matplotlib() {
    let reference = fixture();
    let cases = reference["cases"].as_array().expect("cases");
    assert!(cases.len() >= 10, "the reference lost cases");
    let mut total = 0usize;
    for case in cases {
        let low = case["vmin"].as_f64().expect("vmin");
        let high = case["vmax"].as_f64().expect("vmax");
        let ticks = nice_ticks(low, high, 8);
        let actual: Vec<f64> = ticks
            .values
            .iter()
            .copied()
            .filter(|value| *value >= low - 1e-12 && *value <= high + 1e-12)
            .collect();
        let expected = numbers(&case["ticks"]);
        let label = format!("colour-bar ticks {low}..{high}");
        assert_same(&label, &actual, &expected);
        let positions: Vec<f64> = actual
            .iter()
            .map(|value| (value - low) / (high - low))
            .collect();
        assert_same(
            &format!("{label} positions"),
            &positions,
            &numbers(&case["positions"]),
        );
        total += actual.len();
    }
    assert!(total >= 60, "only {total} colour-bar ticks checked");
}

#[test]
fn heatmap_colorbar_renders_in_both_backends() {
    let mut figure = Figure::new(6.0, 4.4).theme(Theme::paper());
    figure.axes(0).heatmap(
        &[0.0, 1.0, 2.0],
        &[0.0, 1.0],
        &[vec![0.0, 1.0, 2.0], vec![3.0, 4.0, 5.0]],
    );
    figure.axes(0).colorbar();
    let svg = figure.svg();
    assert!(!svg.contains("NaN"));
    assert!(plotforge::pdf::validate(&figure.pdf()));
}

#[test]
fn colorbar_label_renders_with_units_in_both_backends() {
    let mut figure = Figure::new(6.0, 4.4).theme(Theme::paper());
    figure.axes(0).heatmap(
        &[0.0, 1.0, 2.0],
        &[0.0, 1.0],
        &[vec![0.0, 1.0, 2.0], vec![3.0, 4.0, 5.0]],
    );
    figure.axes(0).colorbar_label("Temperature (K)");
    let svg = figure.svg();
    assert!(svg.contains("Temperature (K)"));
    assert!(svg.contains("rotate(-90"));
    assert!(!svg.contains("NaN"));
    assert!(plotforge::pdf::validate(&figure.pdf()));
}

#[test]
fn horizontal_colorbar_renders_in_both_backends() {
    let mut figure = Figure::new(6.0, 4.0).theme(Theme::paper());
    figure.axes(0).heatmap(
        &[0.0, 1.0, 2.0],
        &[0.0, 1.0],
        &[vec![0.0, 1.0, 2.0], vec![3.0, 4.0, 5.0]],
    );
    figure
        .axes(0)
        .colorbar_label("Temperature (K)")
        .colorbar_orientation(ColorbarOrientation::Horizontal);
    figure.axes(0).set_xlabel("column").set_ylabel("row");
    let svg = figure.svg();
    assert!(svg.contains("Temperature (K)"));
    assert_eq!(
        svg.matches("rotate(-90").count(),
        1,
        "only the y label is rotated; the horizontal colour-bar label is not"
    );
    assert!(!svg.contains("NaN"));
    assert!(plotforge::pdf::validate(&figure.pdf()));
}

#[test]
fn horizontal_log_colorbar_renders_in_both_backends() {
    let mut figure = Figure::new(6.0, 4.0).theme(Theme::paper());
    figure
        .axes(0)
        .heatmap(
            &[0.0, 1.0, 2.0],
            &[0.0, 1.0],
            &[vec![1.0, 10.0, 100.0], vec![10.0, 100.0, 1000.0]],
        )
        .color_norm(plotforge::ColorNorm::Log)
        .colorbar_label("Flux (W)");
    figure
        .axes(0)
        .colorbar_orientation(ColorbarOrientation::Horizontal);
    let svg = figure.svg();
    assert!(svg.contains("Flux (W)"));
    assert!(svg.contains("1000"));
    assert!(!svg.contains("NaN"));
    assert!(plotforge::pdf::validate(&figure.pdf()));
}
