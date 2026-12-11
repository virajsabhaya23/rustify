//! Polar axes: geometry against matplotlib, ticks, marks and panel safety.
//!
//! `tests/golden/polar_reference.json` is written by
//! `scripts/polar_reference.py` from matplotlib 3.11.2's polar `transData`.
//! Each case stores normalized device points `(x / R, y / R)` around the
//! panel centre, with the scene's y-down axis, so the test does not depend on
//! plotforge's own layout.

use plotforge::canvas::{PathOp, Primitive, Scene};
use plotforge::{Figure, Theme};

fn fixture() -> serde_json::Value {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/golden/polar_reference.json"
    );
    let text = std::fs::read_to_string(path).expect("read polar reference");
    serde_json::from_str(&text).expect("parse polar reference")
}

fn numbers(value: &serde_json::Value) -> Vec<f64> {
    value
        .as_array()
        .expect("array")
        .iter()
        .map(|item| item.as_f64().expect("number"))
        .collect()
}

fn close(got: f64, want: f64, at: &str) {
    let error = (got - want).abs();
    assert!(error <= 1e-9, "{at}: {got} != {want} ({error:e})");
}

fn primitive_points(ops: &[PathOp]) -> Vec<(f64, f64)> {
    ops.iter()
        .filter_map(|op| match op {
            PathOp::MoveTo(x, y) | PathOp::LineTo(x, y) | PathOp::CubicTo { x, y, .. } => {
                Some((*x, *y))
            }
            PathOp::Close => None,
        })
        .collect()
}

/// Every primitive in paint order, flattening groups.
fn flatten(scene: &Scene) -> Vec<&Primitive> {
    fn walk<'a>(primitive: &'a Primitive, out: &mut Vec<&'a Primitive>) {
        out.push(primitive);
        if let Primitive::Group { children, .. } = primitive {
            for child in children {
                walk(child, out);
            }
        }
    }
    let mut out = Vec::new();
    for primitive in &scene.primitives {
        walk(primitive, &mut out);
    }
    out
}

/// Centre and radius of the rim: the one stroked six-op circle. Its four
/// on-axis endpoints make the bounding box exact.
fn rim(scene: &Scene) -> (f64, f64, f64) {
    for primitive in flatten(scene) {
        let Primitive::Path {
            ops,
            fill: None,
            stroke: Some(_),
        } = primitive
        else {
            continue;
        };
        if ops.len() != 6 || !matches!(ops[1], PathOp::CubicTo { .. }) {
            continue;
        }
        let points: Vec<(f64, f64)> = ops
            .iter()
            .filter_map(|op| match op {
                PathOp::MoveTo(x, y) | PathOp::CubicTo { x, y, .. } => Some((*x, *y)),
                PathOp::LineTo(..) | PathOp::Close => None,
            })
            .collect();
        let xs: Vec<f64> = points.iter().map(|point| point.0).collect();
        let ys: Vec<f64> = points.iter().map(|point| point.1).collect();
        let min_x = xs.iter().copied().fold(f64::INFINITY, f64::min);
        let max_x = xs.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        let min_y = ys.iter().copied().fold(f64::INFINITY, f64::min);
        let max_y = ys.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        let radius = (max_x - min_x) / 2.0;
        assert!((radius - (max_y - min_y) / 2.0).abs() < 1e-9, "round rim");
        return (
            f64::midpoint(min_x, max_x),
            f64::midpoint(min_y, max_y),
            radius,
        );
    }
    panic!("no polar rim");
}

/// Centres of the batched circle markers, one per scatter sample.
fn marker_centres(scene: &Scene) -> Vec<(f64, f64)> {
    for primitive in flatten(scene) {
        let Primitive::Path {
            ops, fill: Some(_), ..
        } = primitive
        else {
            continue;
        };
        if ops.len() < 6 {
            continue;
        }
        let mut centres = Vec::new();
        let mut points = Vec::new();
        for op in ops {
            match op {
                PathOp::MoveTo(x, y) => {
                    if !points.is_empty() {
                        centres.push(bounds_centre(&points));
                        points.clear();
                    }
                    points.push((*x, *y));
                }
                PathOp::LineTo(x, y) | PathOp::CubicTo { x, y, .. } => points.push((*x, *y)),
                PathOp::Close => {
                    if !points.is_empty() {
                        centres.push(bounds_centre(&points));
                        points.clear();
                    }
                }
            }
        }
        if !points.is_empty() {
            centres.push(bounds_centre(&points));
        }
        if !centres.is_empty() {
            return centres;
        }
    }
    Vec::new()
}

fn bounds_centre(points: &[(f64, f64)]) -> (f64, f64) {
    let xs: Vec<f64> = points.iter().map(|point| point.0).collect();
    let ys: Vec<f64> = points.iter().map(|point| point.1).collect();
    (
        f64::midpoint(
            xs.iter().copied().fold(f64::INFINITY, f64::min),
            xs.iter().copied().fold(f64::NEG_INFINITY, f64::max),
        ),
        f64::midpoint(
            ys.iter().copied().fold(f64::INFINITY, f64::min),
            ys.iter().copied().fold(f64::NEG_INFINITY, f64::max),
        ),
    )
}

fn line_vertices(scene: &Scene) -> Vec<(f64, f64)> {
    for primitive in flatten(scene) {
        let Primitive::Path {
            ops,
            fill: None,
            stroke: Some(_),
        } = primitive
        else {
            continue;
        };
        let is_rim = ops.len() == 6 && matches!(ops[1], PathOp::CubicTo { .. });
        if !is_rim && ops.iter().any(|op| matches!(op, PathOp::LineTo(..))) {
            return primitive_points(ops);
        }
    }
    Vec::new()
}

fn polar_figure(rmin: f64, rmax: f64) -> Figure {
    let mut figure = Figure::new(4.0, 4.0);
    figure
        .axes(0)
        .polar()
        .set_ylim(rmin, rmax)
        .set_xticks(Vec::new())
        .set_yticks(Vec::new())
        .grid(false)
        .legend(false);
    figure
}

#[test]
fn scatter_points_match_matplotlib() {
    let reference = fixture();
    let cases = reference["cases"].as_array().expect("cases");
    assert_eq!(cases.len(), 5);
    let mut checked = 0usize;
    for case in cases {
        let name = case["name"].as_str().expect("name");
        let theta = numbers(&case["theta"]);
        let radius = numbers(&case["radius"]);
        let rmin = case["rmin"].as_f64().expect("rmin");
        let rmax = case["rmax"].as_f64().expect("rmax");
        let wanted = case["points"].as_array().expect("points");

        let mut figure = polar_figure(rmin, rmax);
        figure.axes(0).scatter(&theta, &radius);
        let scene = figure.scene();
        let (cx, cy, scale) = rim(&scene);
        let centres = marker_centres(&scene);
        assert_eq!(centres.len(), theta.len(), "{name}: marker count");
        for (index, (center, wanted)) in centres.iter().zip(wanted).enumerate() {
            let wanted = wanted.as_array().expect("point");
            close(
                (center.0 - cx) / scale,
                wanted[0].as_f64().expect("x"),
                &format!("{name}: scatter x[{index}]"),
            );
            close(
                (center.1 - cy) / scale,
                wanted[1].as_f64().expect("y"),
                &format!("{name}: scatter y[{index}]"),
            );
            checked += 1;
        }
    }
    assert!(checked >= 130, "only {checked} scatter points checked");
}

#[test]
fn line_vertices_match_matplotlib() {
    let reference = fixture();
    let cases = reference["cases"].as_array().expect("cases");
    for case in cases {
        let name = case["name"].as_str().expect("name");
        let theta = numbers(&case["theta"]);
        let radius = numbers(&case["radius"]);
        let rmin = case["rmin"].as_f64().expect("rmin");
        let rmax = case["rmax"].as_f64().expect("rmax");
        let wanted = case["points"].as_array().expect("points");

        let mut figure = polar_figure(rmin, rmax);
        figure.axes(0).line(&theta, &radius);
        let scene = figure.scene();
        let (cx, cy, scale) = rim(&scene);
        let vertices = line_vertices(&scene);
        assert_eq!(vertices.len(), theta.len(), "{name}: vertex count");
        for (index, (vertex, wanted)) in vertices.iter().zip(wanted).enumerate() {
            let wanted = wanted.as_array().expect("point");
            close(
                (vertex.0 - cx) / scale,
                wanted[0].as_f64().expect("x"),
                &format!("{name}: line x[{index}]"),
            );
            close(
                (vertex.1 - cy) / scale,
                wanted[1].as_f64().expect("y"),
                &format!("{name}: line y[{index}]"),
            );
        }
    }
}

#[test]
fn polar_ticks_are_degrees_and_radial_labels_draw() {
    let mut figure = Figure::new(4.0, 4.0).theme(Theme::ggplot());
    figure
        .axes(0)
        .polar()
        .set_ylim(0.0, 5.0)
        .set_yticks(vec![1.0, 2.0, 3.0, 4.0, 5.0])
        .grid(true);
    figure.axes(0).line(&[0.0, 1.0, 2.0], &[1.0, 2.0, 3.0]);
    let svg = figure.svg();
    for label in ["0°", "45°", "90°", "135°", "180°", "225°", "270°", "315°"] {
        assert!(svg.contains(label), "missing theta label {label}");
    }
    assert_eq!(
        svg.matches('°').count(),
        8,
        "one degree sign per theta label"
    );
    let scene = figure.scene();
    let grid = flatten(&scene).into_iter().find(|primitive| {
        let Primitive::Path {
            ops,
            fill: None,
            stroke: Some(_),
        } = primitive
        else {
            return false;
        };
        ops.len() > 6
            && ops.iter().any(|op| matches!(op, PathOp::CubicTo { .. }))
            && ops.iter().any(|op| matches!(op, PathOp::LineTo(..)))
    });
    let Some(Primitive::Path { ops, .. }) = grid else {
        panic!("no polar grid path");
    };
    let moves = ops
        .iter()
        .filter(|op| matches!(op, PathOp::MoveTo(..)))
        .count();
    assert_eq!(moves, 8 + 4, "four radial circles and eight spokes");
}

#[test]
fn polar_legend_title_and_axis_labels_draw() {
    let mut figure = Figure::new(4.4, 4.4);
    figure.axes(0).polar();
    figure
        .axes(0)
        .line(&[0.0, 1.0, 2.0, 3.0], &[1.0, 2.0, 3.0, 2.0])
        .label("response");
    figure
        .axes(0)
        .set_title("Polar panel")
        .set_xlabel("angle")
        .set_ylabel("gain")
        .grid(true);
    let svg = figure.svg();
    for text in ["Polar panel", "angle", "gain", "response"] {
        assert!(svg.contains(text), "missing {text}");
    }
}

#[test]
fn points_outside_the_radial_range_are_not_drawn() {
    let mut figure = Figure::new(4.0, 4.0);
    figure
        .axes(0)
        .polar()
        .set_ylim(0.0, 5.0)
        .set_xticks(Vec::new())
        .set_yticks(Vec::new())
        .grid(false)
        .legend(false);
    figure.axes(0).line(&[0.0, 1.0, 2.0], &[1.0, 6.0, 2.0]);
    figure.axes(0).scatter(&[0.0], &[7.0]);
    let scene = figure.scene();
    assert!(
        line_vertices(&scene).is_empty(),
        "a split line has no two-point run"
    );
    assert_eq!(marker_centres(&scene), Vec::new());
    assert!(!figure.svg().contains("NaN"));
}

#[test]
fn unsupported_marks_are_skipped_not_panicked() {
    let mut figure = Figure::new(4.0, 4.0);
    figure.axes(0).polar();
    figure
        .axes(0)
        .bar(&["phantom".to_string()], &[100.0])
        .label("phantom");
    figure
        .axes(0)
        .heatmap(&[0.0, 1.0], &[0.0, 1.0], &[vec![1.0, 2.0], vec![3.0, 4.0]]);
    figure.axes(0).ribbon(&[0.0, 1.0], &[0.0, 1.0], &[1.0, 2.0]);
    figure
        .axes(0)
        .line(&[0.0, 1.0], &[1.0, 2.0])
        .label("signal");
    let svg = figure.svg();
    assert!(svg.contains("<svg"));
    assert!(!svg.contains("NaN"));
    assert!(!svg.contains("phantom"), "skipped bar reached the legend");
    assert!(!svg.contains(">100<"), "skipped bar set the radial labels");
    assert!(plotforge::pdf::validate(&figure.pdf()));
}

#[test]
fn empty_and_nan_input_stays_finite() {
    let mut figure = Figure::new(4.0, 4.0).theme(Theme::ggplot());
    figure.axes(0).polar();
    figure.axes(0).line(&[], &[]);
    figure.axes(0).scatter(&[], &[]);
    figure
        .axes(0)
        .line(&[0.0, f64::NAN, 2.0], &[1.0, 2.0, f64::INFINITY]);
    figure.axes(0).step(
        &[0.0, f64::NAN, 2.0],
        &[1.0, f64::INFINITY, 2.0],
        plotforge::mark::StepWhere::Mid,
    );
    let scene = figure.scene();
    assert!(!scene.has_non_finite());
    let svg = figure.svg();
    assert!(!svg.contains("NaN"));
    assert!(!svg.contains("inf"));
    assert!(plotforge::pdf::validate(&figure.pdf()));
}

#[test]
fn polar_rendering_is_deterministic() {
    let mut figure = Figure::new(4.0, 4.0);
    figure.axes(0).polar().grid(true);
    figure
        .axes(0)
        .line(&[0.0, 1.0, 2.0], &[1.0, 2.0, 3.0])
        .label("a");
    assert_eq!(figure.svg(), figure.svg());
    assert_eq!(figure.pdf(), figure.pdf());
}

#[test]
fn step_marks_project_each_vertex() {
    let mut figure = figure_with_step();
    figure.axes(0).set_xticks(Vec::new()).set_yticks(Vec::new());
    let scene = figure.scene();
    let (cx, cy, scale) = rim(&scene);
    let vertices = line_vertices(&scene);
    assert_eq!(vertices.len(), 4, "start, mid, mid, end");
    // The step's horizontal segment is an arc: the middle vertices sit at 45°.
    let expected_radius = 1.0 / 3.0;
    let middle = &vertices[1];
    let dx = (middle.0 - cx) / scale;
    let dy = (middle.1 - cy) / scale;
    close(
        dx,
        expected_radius * std::f64::consts::FRAC_1_SQRT_2,
        "step x",
    );
    close(
        -dy,
        expected_radius * std::f64::consts::FRAC_1_SQRT_2,
        "step y",
    );
}

fn figure_with_step() -> Figure {
    let mut figure = Figure::new(4.0, 4.0);
    figure.axes(0).polar().set_ylim(0.0, 3.0).legend(false);
    figure.axes(0).step(
        &[0.0, std::f64::consts::FRAC_PI_2],
        &[1.0, 1.0],
        plotforge::mark::StepWhere::Mid,
    );
    figure
}
