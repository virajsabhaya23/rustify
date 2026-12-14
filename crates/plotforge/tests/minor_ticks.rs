//! Linear minor ticks against matplotlib's `AutoMinorLocator`, and the opt-in
//! minor grid.
//!
//! The reference values in `tests/golden/minor_ticks_reference.json` were
//! produced by `scripts/minortick_reference.py`, which asks matplotlib 3.11.2
//! for the minor positions a linear axis would draw with fixed evenly spaced
//! major ticks. This is an independent witness: it shares no arithmetic with
//! `plotforge::scale::minor_ticks`.
//!
//! Regenerate the fixture with
//! `uv run --with matplotlib==3.11.2 scripts/minortick_reference.py`.

use plotforge::canvas::{PathOp, Primitive, Scene};
use plotforge::scale::{Ticks, minor_ticks};
use plotforge::{Figure, ScaleKind, Theme};

fn fixture() -> serde_json::Value {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/golden/minor_ticks_reference.json"
    );
    let text = std::fs::read_to_string(path).expect("read minor tick reference");
    serde_json::from_str(&text).expect("parse minor tick reference")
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
        let error = (got - want).abs() / want.abs().max(f64::MIN_POSITIVE);
        assert!(
            error <= 1e-12,
            "{label}[{index}]: {got} != {want} (relative error {error:e})"
        );
    }
}

#[test]
fn minor_ticks_match_matplotlib() {
    let reference = fixture();
    let cases = reference["cases"].as_array().expect("cases");
    assert!(cases.len() >= 8, "the reference lost cases");
    let mut total = 0usize;
    for case in cases {
        let min = case["min"].as_f64().expect("min");
        let max = case["max"].as_f64().expect("max");
        let major = Ticks::explicit(numbers(&case["major"]));
        let actual = minor_ticks(&major, min, max);
        let label = format!("minor_ticks({min}, {max})");
        assert_same(&label, &actual, &numbers(&case["minor"]));
        total += actual.len();
    }
    // A reference that collapsed to a few ticks would pass the comparison but
    // prove almost nothing.
    assert!(total >= 150, "only {total} minor positions checked");
}

type Segment = ((f64, f64), (f64, f64));

/// Straight segments in the scene, as `(from, to)`, including grouped marks and
/// every subpath of a batched path.
fn segments(scene: &Scene) -> Vec<Segment> {
    fn walk(primitive: &Primitive, out: &mut Vec<Segment>) {
        match primitive {
            Primitive::Path { ops, .. } => {
                let mut from = None;
                for op in ops {
                    match op {
                        PathOp::MoveTo(x, y) => from = Some((*x, *y)),
                        PathOp::LineTo(x, y) => {
                            if let Some(start) = from.take() {
                                out.push((start, (*x, *y)));
                            }
                        }
                        PathOp::CubicTo { .. } | PathOp::Close => from = None,
                    }
                }
            }
            Primitive::Group { children, .. } => {
                for child in children {
                    walk(child, out);
                }
            }
            Primitive::Rect { .. } | Primitive::Text { .. } => {}
        }
    }
    let mut out = Vec::new();
    for primitive in &scene.primitives {
        walk(primitive, &mut out);
    }
    out
}

fn figure(minor_ticks: bool, minor_grid: bool) -> Figure {
    let mut fig = Figure::new(4.0, 3.0).theme(Theme::ggplot());
    fig.axes(0).line(&[0.0, 10.0], &[0.0, 1.0]);
    fig.axes(0)
        .set_xlim(0.0, 10.0)
        .set_ylim(0.0, 1.0)
        .grid(true)
        .minor_ticks(minor_ticks)
        .minor_grid(minor_grid);
    fig
}

fn long_vertical(fig: &Figure) -> usize {
    segments(&fig.scene())
        .into_iter()
        .filter(|((x0, y0), (x1, y1))| (x1 - x0).abs() < 1e-9 && (y1 - y0).abs() > 50.0)
        .count()
}

#[test]
fn minor_ticks_are_drawn_on_both_linear_axes() {
    let scene = figure(true, false).scene();
    let mut x = 0usize;
    let mut y = 0usize;
    for ((x0, y0), (x1, y1)) in segments(&scene) {
        let dx = (x1 - x0).abs();
        let dy = (y1 - y0).abs();
        if dx < 1e-9 && (dy - 1.6).abs() < 1e-9 {
            x += 1;
        } else if dy < 1e-9 && (dx - 1.6).abs() < 1e-9 {
            y += 1;
        }
    }
    // `nice_ticks(0..10)` picks a 2.5 step and `nice_ticks(0..1)` a 0.25 step,
    // so each axis has 16 minors (five equal parts with the majors skipped).
    assert_eq!(x, 16, "bottom spine minor ticks");
    assert_eq!(y, 16, "left spine minor ticks");
}

#[test]
fn minor_grid_draws_at_the_minor_positions() {
    let base = long_vertical(&figure(false, false));
    let with = long_vertical(&figure(false, true));
    assert_eq!(
        with - base,
        16,
        "the minor grid should add one vertical line per minor x position"
    );
}

#[test]
fn log_minor_grid_draws_at_the_log_minor_positions() {
    let log_figure = |minor_grid: bool| {
        let mut fig = Figure::new(4.0, 3.0).theme(Theme::ggplot());
        fig.axes(0).line(&[1.0, 1000.0], &[1.0, 1000.0]);
        fig.axes(0)
            .set_xscale(ScaleKind::Log10)
            .set_yscale(ScaleKind::Log10)
            .set_xlim(1.0, 1000.0)
            .set_ylim(1.0, 1000.0)
            .grid(true)
            .minor_grid(minor_grid);
        fig
    };
    let base = long_vertical(&log_figure(false));
    let with = long_vertical(&log_figure(true));
    assert_eq!(with - base, 24, "one line per log minor on x");
}

#[test]
fn categorical_axes_draw_no_numeric_x_minors() {
    let labels: Vec<String> = ["a", "b", "c", "d"]
        .iter()
        .map(|label| (*label).to_string())
        .collect();
    let mut fig = Figure::new(4.0, 3.0).theme(Theme::ggplot());
    fig.axes(0).bar(&labels, &[1.0, 2.0, 3.0, 4.0]);
    fig.axes(0).minor_ticks(true);
    let mut x = 0usize;
    let mut y = 0usize;
    for ((x0, y0), (x1, y1)) in segments(&fig.scene()) {
        let dx = (x1 - x0).abs();
        let dy = (y1 - y0).abs();
        if dx < 1e-9 && (dy - 1.6).abs() < 1e-9 {
            x += 1;
        } else if dy < 1e-9 && (dx - 1.6).abs() < 1e-9 {
            y += 1;
        }
    }
    assert_eq!(x, 0, "categories have no numeric x minors");
    assert!(y > 0, "the numeric y axis still has minors");
}

#[test]
fn non_linear_scales_do_not_get_linear_minors() {
    let mut fig = Figure::new(4.0, 3.0).theme(Theme::ggplot());
    fig.axes(0).line(&[0.0, 1.0, 4.0], &[0.0, 1.0, 4.0]);
    fig.axes(0)
        .set_xscale(ScaleKind::Sqrt)
        .set_xlim(0.0, 4.0)
        .set_ylim(0.0, 4.0)
        .minor_ticks(true);
    let x_minors = segments(&fig.scene())
        .into_iter()
        .filter(|((x0, y0), (x1, y1))| {
            (x1 - x0).abs() < 1e-9 && ((y1 - y0).abs() - 1.6).abs() < 1e-9
        })
        .count();
    assert_eq!(x_minors, 0);
}

#[test]
fn minor_grid_alone_enables_linear_minors() {
    let scene = figure(false, true).scene();
    let short_ticks = segments(&scene)
        .into_iter()
        .filter(|((x0, y0), (x1, y1))| {
            (x1 - x0).abs() < 1e-9 && ((y1 - y0).abs() - 1.6).abs() < 1e-9
        })
        .count();
    assert_eq!(short_ticks, 16);
}
