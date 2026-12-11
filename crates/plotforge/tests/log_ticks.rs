//! Log-axis ticks against matplotlib's own `LogLocator`.
//!
//! The reference values in `tests/golden/log_ticks_reference.json` were
//! produced by `scripts/logtick_reference.py`, which asks matplotlib 3.11.2 for
//! the ticks a log axis would draw. This is an independent witness: it does not
//! share the integer-decade arithmetic under test.
//!
//! Regenerate the fixture with
//! `.venv-bench/bin/python scripts/logtick_reference.py`.

use plotforge::canvas::{PathOp, Primitive, Scene};
use plotforge::scale::log_ticks;
use plotforge::{Figure, ScaleKind};

fn fixture() -> serde_json::Value {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/golden/log_ticks_reference.json"
    );
    let text = std::fs::read_to_string(path).expect("read log tick reference");
    serde_json::from_str(&text).expect("parse log tick reference")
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
fn log_ticks_match_matplotlib() {
    let reference = fixture();
    let cases = reference["cases"].as_array().expect("cases");
    assert!(cases.len() >= 8, "the reference lost cases");
    let mut minor_total = 0usize;
    for case in cases {
        let min = case["min"].as_f64().expect("min");
        let max = case["max"].as_f64().expect("max");
        let (major, minor) = log_ticks(min, max);
        let label = format!("log_ticks({min}, {max})");
        assert_same(
            &format!("{label} major"),
            &major.values,
            &numbers(&case["major"]),
        );
        assert_same(&format!("{label} minor"), &minor, &numbers(&case["minor"]));
        minor_total += minor.len();
    }
    // A reference that collapsed to a few ticks would pass the set comparison
    // above but prove almost nothing.
    assert!(
        minor_total >= 150,
        "only {minor_total} minor positions checked"
    );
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

/// Count short ticks: vertical on the bottom spine, horizontal on the left spine.
fn minor_tick_count(figure: &Figure, length: f64) -> (usize, usize) {
    let scene = figure.scene();
    let mut x = 0usize;
    let mut y = 0usize;
    for ((x0, y0), (x1, y1)) in segments(&scene) {
        let dx = (x1 - x0).abs();
        let dy = (y1 - y0).abs();
        if dx < 1e-9 && (dy - length).abs() < 1e-9 {
            x += 1;
        } else if dy < 1e-9 && (dx - length).abs() < 1e-9 {
            y += 1;
        }
    }
    (x, y)
}

fn log_figure(explicit_ticks: bool) -> Figure {
    let mut fig = Figure::new(4.0, 3.0);
    fig.axes(0)
        .set_xscale(ScaleKind::Log10)
        .set_yscale(ScaleKind::Log10)
        .set_xlim(1.0, 1000.0)
        .set_ylim(1.0, 1000.0);
    if explicit_ticks {
        fig.axes(0).xticks = Some(vec![1.0, 100.0, 1000.0]);
        fig.axes(0).yticks = Some(vec![1.0, 100.0, 1000.0]);
    }
    fig
}

#[test]
fn minor_ticks_are_drawn_on_both_log_axes() {
    let reference = fixture();
    let case = reference["cases"]
        .as_array()
        .expect("cases")
        .iter()
        .find(|case| case["min"].as_f64() == Some(1.0) && case["max"].as_f64() == Some(1000.0))
        .expect("the 1..1000 case");
    let expected = numbers(&case["minor"]).len();
    assert_eq!(expected, 24);

    // The paper theme's minor tick is 1.6 pt; the major tick is 3.0 pt, so a
    // length filter separates them without looking at label text.
    let figure = log_figure(false);
    let (x, y) = minor_tick_count(&figure, 1.6);
    assert_eq!(x, expected, "bottom spine minor ticks");
    assert_eq!(y, expected, "left spine minor ticks");
}

#[test]
fn linear_axes_have_no_minor_ticks() {
    let mut fig = Figure::new(4.0, 3.0);
    fig.axes(0).line(&[0.0, 5.0, 10.0], &[0.0, 5.0, 10.0]);
    let (x, y) = minor_tick_count(&fig, 1.6);
    assert_eq!((x, y), (0, 0));
}

#[test]
fn explicit_ticks_suppress_minor_ticks() {
    let figure = log_figure(true);
    let (x, y) = minor_tick_count(&figure, 1.6);
    assert_eq!((x, y), (0, 0));
}
