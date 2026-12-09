//! Device-space marker geometry.
//!
//! A scatter layer draws many copies of one shape. The shape is built here so
//! that `axes` stays layout code and every marker has one definition. Opaque
//! point clouds become one path with one subpath per marker; translucent points
//! stay one element each, because one fill would change how overlaps blend.

use crate::canvas::{PathOp, Primitive, StrokeStyle};
use crate::color::Color;
use crate::mark::Marker;

/// How a marker is painted when it becomes geometry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MarkerPaint {
    /// Closed subpaths, filled.
    Fill,
    /// Open subpaths, stroked at 1.1 pt.
    Stroke,
}

fn marker_paint(marker: Marker) -> Option<MarkerPaint> {
    match marker {
        Marker::None => None,
        Marker::Circle | Marker::Square | Marker::Diamond | Marker::Triangle | Marker::Star => {
            Some(MarkerPaint::Fill)
        }
        Marker::Cross | Marker::Plus => Some(MarkerPaint::Stroke),
    }
}

/// Path ops one marker contributes, for preallocation.
fn marker_op_count(marker: Marker) -> usize {
    match marker {
        Marker::Circle => 6,
        Marker::Square | Marker::Diamond => 5,
        Marker::Triangle | Marker::Cross | Marker::Plus => 4,
        Marker::Star => 11,
        Marker::None => 0,
    }
}

/// Append one marker to `ops`. `marker_paint` says how to paint the result.
fn push_marker_ops(marker: Marker, center: (f64, f64), radius: f64, ops: &mut Vec<PathOp>) {
    let (cx, cy) = center;
    let r = radius.max(0.4);
    match marker {
        Marker::Circle => Primitive::circle_ops(center, r, ops),
        Marker::Square => {
            ops.push(PathOp::MoveTo(cx - r, cy - r));
            ops.push(PathOp::LineTo(cx + r, cy - r));
            ops.push(PathOp::LineTo(cx + r, cy + r));
            ops.push(PathOp::LineTo(cx - r, cy + r));
            ops.push(PathOp::Close);
        }
        Marker::Diamond => Primitive::polygon_ops(
            &[
                (cx, cy - r * 1.3),
                (cx + r * 1.1, cy),
                (cx, cy + r * 1.3),
                (cx - r * 1.1, cy),
            ],
            ops,
        ),
        Marker::Triangle => Primitive::polygon_ops(
            &[
                (cx, cy - r * 1.25),
                (cx + r * 1.2, cy + r * 0.9),
                (cx - r * 1.2, cy + r * 0.9),
            ],
            ops,
        ),
        Marker::Cross => {
            ops.push(PathOp::MoveTo(cx - r, cy - r));
            ops.push(PathOp::LineTo(cx + r, cy + r));
            ops.push(PathOp::MoveTo(cx - r, cy + r));
            ops.push(PathOp::LineTo(cx + r, cy - r));
        }
        Marker::Plus => {
            ops.push(PathOp::MoveTo(cx - r, cy));
            ops.push(PathOp::LineTo(cx + r, cy));
            ops.push(PathOp::MoveTo(cx, cy - r));
            ops.push(PathOp::LineTo(cx, cy + r));
        }
        Marker::Star => {
            let mut points = Vec::with_capacity(10);
            for k in 0..10 {
                let angle =
                    -std::f64::consts::FRAC_PI_2 + std::f64::consts::PI * f64::from(k) / 5.0;
                let radius = if k % 2 == 0 { r * 1.3 } else { r * 0.55 };
                points.push((cx + radius * angle.cos(), cy + radius * angle.sin()));
            }
            Primitive::polygon_ops(&points, ops);
        }
        Marker::None => {}
    }
}

fn marker_path(ops: Vec<PathOp>, paint: MarkerPaint, color: Color) -> Primitive {
    match paint {
        MarkerPaint::Fill => Primitive::Path {
            ops,
            stroke: None,
            fill: Some(color),
        },
        MarkerPaint::Stroke => Primitive::Path {
            ops,
            stroke: Some(StrokeStyle::new(1.1, color)),
            fill: None,
        },
    }
}

pub(crate) fn push_marker(
    out: &mut Vec<Primitive>,
    marker: Marker,
    center: (f64, f64),
    radius: f64,
    color: Color,
) {
    let Some(paint) = marker_paint(marker) else {
        return;
    };
    let mut ops = Vec::with_capacity(marker_op_count(marker));
    push_marker_ops(marker, center, radius, &mut ops);
    out.push(marker_path(ops, paint, color));
}

/// Draw a point cloud. Fully opaque markers share one path, which keeps the
/// file small; translucent markers stay one element each so overlapping points
/// blend the same way they always did.
pub(crate) fn push_markers(
    out: &mut Vec<Primitive>,
    marker: Marker,
    points: &[(f64, f64)],
    radius: f64,
    color: Color,
) {
    let Some(paint) = marker_paint(marker) else {
        return;
    };
    if color.a == u8::MAX {
        let mut ops = Vec::with_capacity(points.len().saturating_mul(marker_op_count(marker)));
        for &(x, y) in points {
            push_marker_ops(marker, (x, y), radius, &mut ops);
        }
        if !ops.is_empty() {
            out.push(marker_path(ops, paint, color));
        }
    } else {
        for &(x, y) in points {
            push_marker(out, marker, (x, y), radius, color);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHAPES: [Marker; 7] = [
        Marker::Circle,
        Marker::Square,
        Marker::Diamond,
        Marker::Triangle,
        Marker::Cross,
        Marker::Plus,
        Marker::Star,
    ];

    /// The shape kernels as they stood before batching. This witness must not
    /// call the production builder: it is the proof that the shared builder kept
    /// every coordinate, including the Bézier control points.
    fn old_marker_ops(marker: Marker, center: (f64, f64), radius: f64) -> Vec<PathOp> {
        const KAPPA: f64 = 0.552_284_749_830_793_6;
        let (cx, cy) = center;
        let r = radius.max(0.4);
        let mut ops = Vec::new();
        match marker {
            Marker::Circle => {
                let k = r * KAPPA;
                ops.push(PathOp::MoveTo(cx + r, cy));
                ops.push(PathOp::CubicTo {
                    x1: cx + r,
                    y1: cy + k,
                    x2: cx + k,
                    y2: cy + r,
                    x: cx,
                    y: cy + r,
                });
                ops.push(PathOp::CubicTo {
                    x1: cx - k,
                    y1: cy + r,
                    x2: cx - r,
                    y2: cy + k,
                    x: cx - r,
                    y: cy,
                });
                ops.push(PathOp::CubicTo {
                    x1: cx - r,
                    y1: cy - k,
                    x2: cx - k,
                    y2: cy - r,
                    x: cx,
                    y: cy - r,
                });
                ops.push(PathOp::CubicTo {
                    x1: cx + k,
                    y1: cy - r,
                    x2: cx + r,
                    y2: cy - k,
                    x: cx + r,
                    y: cy,
                });
                ops.push(PathOp::Close);
            }
            Marker::Square => {
                // The old IR used `Primitive::Rect`; these are its four corners.
                ops.push(PathOp::MoveTo(cx - r, cy - r));
                ops.push(PathOp::LineTo(cx + r, cy - r));
                ops.push(PathOp::LineTo(cx + r, cy + r));
                ops.push(PathOp::LineTo(cx - r, cy + r));
                ops.push(PathOp::Close);
            }
            Marker::Diamond => old_polygon(
                &[
                    (cx, cy - r * 1.3),
                    (cx + r * 1.1, cy),
                    (cx, cy + r * 1.3),
                    (cx - r * 1.1, cy),
                ],
                &mut ops,
            ),
            Marker::Triangle => old_polygon(
                &[
                    (cx, cy - r * 1.25),
                    (cx + r * 1.2, cy + r * 0.9),
                    (cx - r * 1.2, cy + r * 0.9),
                ],
                &mut ops,
            ),
            Marker::Cross => {
                // Two separate segments in the old IR.
                ops.push(PathOp::MoveTo(cx - r, cy - r));
                ops.push(PathOp::LineTo(cx + r, cy + r));
                ops.push(PathOp::MoveTo(cx - r, cy + r));
                ops.push(PathOp::LineTo(cx + r, cy - r));
            }
            Marker::Plus => {
                ops.push(PathOp::MoveTo(cx - r, cy));
                ops.push(PathOp::LineTo(cx + r, cy));
                ops.push(PathOp::MoveTo(cx, cy - r));
                ops.push(PathOp::LineTo(cx, cy + r));
            }
            Marker::Star => {
                let mut points = Vec::with_capacity(10);
                for k in 0..10 {
                    let angle =
                        -std::f64::consts::FRAC_PI_2 + std::f64::consts::PI * f64::from(k) / 5.0;
                    let radius = if k % 2 == 0 { r * 1.3 } else { r * 0.55 };
                    points.push((cx + radius * angle.cos(), cy + radius * angle.sin()));
                }
                old_polygon(&points, &mut ops);
            }
            Marker::None => {}
        }
        ops
    }

    fn old_polygon(points: &[(f64, f64)], ops: &mut Vec<PathOp>) {
        for (index, (x, y)) in points.iter().enumerate() {
            if index == 0 {
                ops.push(PathOp::MoveTo(*x, *y));
            } else {
                ops.push(PathOp::LineTo(*x, *y));
            }
        }
        ops.push(PathOp::Close);
    }

    #[test]
    fn batching_does_not_move_geometry() {
        let centers = [(10.0, 20.0), (30.0, 40.0), (50.0, 60.0)];
        for marker in SHAPES {
            let mut expected = Vec::new();
            for &center in &centers {
                expected.extend(old_marker_ops(marker, center, 2.5));
            }
            let mut batched = Vec::new();
            push_markers(&mut batched, marker, &centers, 2.5, Color::BLACK);
            assert_eq!(batched.len(), 1, "{marker:?} should be one path");
            let Primitive::Path { ops, stroke, fill } = &batched[0] else {
                panic!("{marker:?} should emit a path");
            };
            assert_eq!(ops, &expected, "{marker:?} geometry moved");
            match marker_paint(marker) {
                Some(MarkerPaint::Fill) => {
                    assert!(fill.is_some(), "{marker:?} is filled");
                    assert!(stroke.is_none(), "{marker:?} has no stroke");
                }
                Some(MarkerPaint::Stroke) => {
                    assert!(fill.is_none(), "{marker:?} is not filled");
                    assert_eq!(stroke.as_ref().map(|s| s.width), Some(1.1));
                }
                None => panic!("{marker:?} should have paint"),
            }

            let mut single = Vec::new();
            push_marker(&mut single, marker, centers[0], 2.5, Color::BLACK);
            let Primitive::Path { ops, .. } = &single[0] else {
                panic!("{marker:?} should emit a path");
            };
            assert_eq!(ops, &old_marker_ops(marker, centers[0], 2.5), "{marker:?}");
        }
    }

    #[test]
    fn op_count_matches_geometry() {
        for marker in SHAPES {
            assert_eq!(
                old_marker_ops(marker, (1.0, 2.0), 2.5).len(),
                marker_op_count(marker),
                "{marker:?} capacity"
            );
        }
        assert_eq!(marker_op_count(Marker::None), 0);
    }

    #[test]
    fn translucent_markers_keep_one_primitive_each() {
        let centers = [(10.0, 20.0), (30.0, 40.0), (50.0, 60.0)];
        let faded = Color::BLACK.with_alpha(0.5);
        let mut out = Vec::new();
        push_markers(&mut out, Marker::Circle, &centers, 2.5, faded);
        assert_eq!(out.len(), 3);
        assert_eq!(out[0], Primitive::circle(centers[0], 2.5, faded, None));
    }

    #[test]
    fn marker_none_draws_nothing() {
        let mut out = Vec::new();
        push_markers(&mut out, Marker::None, &[(0.0, 0.0)], 2.0, Color::BLACK);
        assert_eq!(out.len(), 0);
        push_marker(&mut out, Marker::None, (0.0, 0.0), 2.0, Color::BLACK);
        assert_eq!(out.len(), 0);
    }
}
