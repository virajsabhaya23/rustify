//! The device-space scene: the single intermediate representation every backend
//! consumes.
//!
//! Coordinates are **points** (`1/72 inch`), the origin is the top-left corner
//! and `y` grows downwards. A [`Scene`] is a flat, ordered list of primitives;
//! backends (SVG, PDF) never see the figure structure, only the scene. That is
//! what keeps the two backends honest: if a mark looks wrong in SVG, it is a
//! scene bug, not a backend bug.

use mathtext::TextRun;

use crate::color::Color;

/// An axis-aligned rectangle.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct Rect {
    /// Left edge.
    pub x: f64,
    /// Top edge.
    pub y: f64,
    /// Width.
    pub w: f64,
    /// Height.
    pub h: f64,
}

impl Rect {
    /// Construct a rectangle.
    #[must_use]
    pub const fn new(x: f64, y: f64, w: f64, h: f64) -> Self {
        Self { x, y, w, h }
    }

    /// Right edge.
    #[must_use]
    pub fn right(&self) -> f64 {
        self.x + self.w
    }

    /// Bottom edge.
    #[must_use]
    pub fn bottom(&self) -> f64 {
        self.y + self.h
    }

    /// Horizontal centre.
    #[must_use]
    pub fn center_x(&self) -> f64 {
        self.x + self.w / 2.0
    }

    /// Vertical centre.
    #[must_use]
    pub fn center_y(&self) -> f64 {
        self.y + self.h / 2.0
    }

    /// Area in square points.
    #[must_use]
    pub fn area(&self) -> f64 {
        self.w.max(0.0) * self.h.max(0.0)
    }

    /// Whether a point lies inside the rectangle.
    #[must_use]
    pub fn contains(&self, x: f64, y: f64) -> bool {
        x >= self.x && x <= self.right() && y >= self.y && y <= self.bottom()
    }

    /// Shrink by `amount` on every side, clamped so the rectangle never inverts.
    #[must_use]
    pub fn inset(&self, amount: f64) -> Self {
        let w = (self.w - 2.0 * amount).max(0.0);
        let h = (self.h - 2.0 * amount).max(0.0);
        Self::new(self.x + amount, self.y + amount, w, h)
    }

    /// The smallest rectangle containing both inputs.
    #[must_use]
    pub fn union(&self, other: &Rect) -> Self {
        let x = self.x.min(other.x);
        let y = self.y.min(other.y);
        let right = self.right().max(other.right());
        let bottom = self.bottom().max(other.bottom());
        Self::new(x, y, right - x, bottom - y)
    }

    /// Intersection of two rectangles; zero-sized when disjoint.
    #[must_use]
    pub fn intersection(&self, other: &Rect) -> Self {
        let x = self.x.max(other.x);
        let y = self.y.max(other.y);
        let right = self.right().min(other.right());
        let bottom = self.bottom().min(other.bottom());
        Self::new(x, y, (right - x).max(0.0), (bottom - y).max(0.0))
    }
}

/// Dash pattern for a stroke.
#[derive(Clone, Debug, Default, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct Dash {
    /// Alternating on/off lengths in points.
    pub pattern: Vec<f64>,
    /// Offset into the pattern.
    pub offset: f64,
}

impl Dash {
    /// A dashed pattern such as `[4, 2]`.
    #[must_use]
    pub fn new(pattern: impl Into<Vec<f64>>) -> Self {
        Self {
            pattern: pattern.into(),
            offset: 0.0,
        }
    }

    /// A dotted pattern with the given line width.
    #[must_use]
    pub fn dotted(width: f64) -> Self {
        Self::new(vec![width.max(0.5), width.max(0.5) * 2.0])
    }
}

/// How a path or outline is stroked.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct StrokeStyle {
    /// Line width in points.
    pub width: f64,
    /// Stroke colour.
    pub color: Color,
    /// Optional dash pattern.
    pub dash: Option<Dash>,
}

impl StrokeStyle {
    /// A solid stroke.
    #[must_use]
    pub fn new(width: f64, color: Color) -> Self {
        Self {
            width,
            color,
            dash: None,
        }
    }

    /// Add a dash pattern.
    #[must_use]
    pub fn dashed(mut self, dash: Dash) -> Self {
        self.dash = Some(dash);
        self
    }
}

impl Default for StrokeStyle {
    fn default() -> Self {
        Self::new(1.0, Color::BLACK)
    }
}

/// One step of a path.
#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "snake_case"))]
pub enum PathOp {
    /// Start a new subpath at `(x, y)`.
    MoveTo(f64, f64),
    /// Straight segment to `(x, y)`.
    LineTo(f64, f64),
    /// Cubic Bézier with two control points and an endpoint.
    CubicTo {
        /// First control point.
        x1: f64,
        /// First control point.
        y1: f64,
        /// Second control point.
        x2: f64,
        /// Second control point.
        y2: f64,
        /// End point.
        x: f64,
        /// End point.
        y: f64,
    },
    /// Close the current subpath.
    Close,
}

impl PathOp {
    /// The point this op ends at, when it has one.
    #[must_use]
    #[allow(clippy::match_same_arms)]
    pub fn end_point(&self) -> Option<(f64, f64)> {
        match self {
            PathOp::MoveTo(x, y) | PathOp::LineTo(x, y) => Some((*x, *y)),
            PathOp::CubicTo { x, y, .. } => Some((*x, *y)),
            PathOp::Close => None,
        }
    }
}

/// Horizontal alignment of a text block relative to its anchor point.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "snake_case"))]
pub enum Anchor {
    /// Text starts at the anchor.
    #[default]
    Start,
    /// Text is centred on the anchor.
    Middle,
    /// Text ends at the anchor.
    End,
}

/// A drawing primitive in device space.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "snake_case"))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub enum Primitive {
    /// A filled and/or stroked path.
    Path {
        /// Geometry.
        ops: Vec<PathOp>,
        /// Outline; `None` means no stroke.
        stroke: Option<StrokeStyle>,
        /// Fill colour; `None` means no fill.
        fill: Option<Color>,
    },
    /// An axis-aligned rectangle (a fast path for bars and heatmap cells).
    Rect {
        /// Geometry.
        rect: Rect,
        /// Fill colour.
        fill: Option<Color>,
        /// Outline.
        stroke: Option<StrokeStyle>,
    },
    /// A text block laid out by `mathtext`.
    ///
    /// `x`/`y` are the anchor point on the **first baseline**. `runs` are
    /// offsets from that point, so a backend only has to apply the anchor shift
    /// and the rotation. `width` is the total advance width used for alignment.
    Text {
        /// Anchor x in points.
        x: f64,
        /// Baseline y in points.
        y: f64,
        /// Total advance width in points, for anchoring.
        width: f64,
        /// Positioned runs, relative to `(x, y)`.
        runs: Vec<TextRun>,
        /// Horizontal alignment around `x`.
        anchor: Anchor,
        /// Clockwise rotation in radians about `(x, y)`.
        angle: f64,
        /// Fill colour.
        color: Color,
    },
    /// A group with an optional clip rectangle.
    Group {
        /// Clip applied to every child.
        clip: Option<Rect>,
        /// Children, in paint order.
        children: Vec<Primitive>,
    },
}

impl Primitive {
    /// A text block from a `mathtext` layout, anchored on its first baseline.
    #[must_use]
    pub fn text(
        x: f64,
        y: f64,
        placed: &mathtext::PlacedText,
        anchor: Anchor,
        angle: f64,
        color: Color,
    ) -> Self {
        let mut runs = placed.runs.clone();
        for run in &mut runs {
            run.baseline -= placed.ascent;
        }
        Primitive::Text {
            x,
            y,
            width: placed.width,
            runs,
            anchor,
            angle,
            color,
        }
    }

    /// A polyline through `points`.
    #[must_use]
    pub fn polyline(points: &[(f64, f64)], stroke: StrokeStyle) -> Self {
        let mut ops = Vec::with_capacity(points.len());
        for (index, (x, y)) in points.iter().enumerate() {
            if index == 0 {
                ops.push(PathOp::MoveTo(*x, *y));
            } else {
                ops.push(PathOp::LineTo(*x, *y));
            }
        }
        Primitive::Path {
            ops,
            stroke: Some(stroke),
            fill: None,
        }
    }

    /// A filled polygon.
    #[must_use]
    pub fn polygon(points: &[(f64, f64)], fill: Color, stroke: Option<StrokeStyle>) -> Self {
        let mut ops = Vec::with_capacity(points.len() + 1);
        Primitive::polygon_ops(points, &mut ops);
        Primitive::Path {
            ops,
            stroke,
            fill: Some(fill),
        }
    }

    /// Append a closed polygon to `ops` as one subpath.
    pub(crate) fn polygon_ops(points: &[(f64, f64)], ops: &mut Vec<PathOp>) {
        for (index, (x, y)) in points.iter().enumerate() {
            if index == 0 {
                ops.push(PathOp::MoveTo(*x, *y));
            } else {
                ops.push(PathOp::LineTo(*x, *y));
            }
        }
        ops.push(PathOp::Close);
    }

    /// A straight segment.
    #[must_use]
    pub fn segment(from: (f64, f64), to: (f64, f64), stroke: StrokeStyle) -> Self {
        Primitive::Path {
            ops: vec![PathOp::MoveTo(from.0, from.1), PathOp::LineTo(to.0, to.1)],
            stroke: Some(stroke),
            fill: None,
        }
    }

    /// A filled circle approximated with four cubic Béziers.
    #[must_use]
    pub fn circle(
        center: (f64, f64),
        radius: f64,
        fill: Color,
        stroke: Option<StrokeStyle>,
    ) -> Self {
        let mut ops = Vec::with_capacity(6);
        Primitive::circle_ops(center, radius, &mut ops);
        Primitive::Path {
            ops,
            stroke,
            fill: Some(fill),
        }
    }

    /// Append a four-Bézier circle to `ops` as one closed subpath.
    ///
    /// This is the shape behind [`Primitive::circle`]; marker batches use it
    /// to put many circles in one path without changing the geometry.
    pub(crate) fn circle_ops(center: (f64, f64), radius: f64, ops: &mut Vec<PathOp>) {
        const KAPPA: f64 = 0.552_284_749_830_793_6;
        let (cx, cy) = center;
        let r = radius.max(0.0);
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

    /// Total number of drawing operations, for tests and diagnostics.
    #[must_use]
    pub fn op_count(&self) -> usize {
        match self {
            Primitive::Path { ops, .. } => ops.len(),
            Primitive::Rect { .. } => 1,
            Primitive::Text { runs, .. } => runs.len(),
            Primitive::Group { children, .. } => children.iter().map(Primitive::op_count).sum(),
        }
    }

    /// Whether any coordinate in this primitive is non-finite.
    #[must_use]
    pub fn has_non_finite(&self) -> bool {
        match self {
            Primitive::Path { ops, .. } => ops.iter().any(|op| match op {
                PathOp::MoveTo(x, y) | PathOp::LineTo(x, y) => !x.is_finite() || !y.is_finite(),
                PathOp::CubicTo {
                    x1,
                    y1,
                    x2,
                    y2,
                    x,
                    y,
                } => [x1, y1, x2, y2, x, y]
                    .iter()
                    .any(|value| !value.is_finite()),
                PathOp::Close => false,
            }),
            Primitive::Rect { rect, .. } => ![rect.x, rect.y, rect.w, rect.h]
                .iter()
                .all(|value| value.is_finite()),
            Primitive::Text {
                x, y, runs, angle, ..
            } => {
                !x.is_finite()
                    || !y.is_finite()
                    || !angle.is_finite()
                    || runs.iter().any(|run| {
                        !run.x.is_finite() || !run.baseline.is_finite() || !run.size.is_finite()
                    })
            }
            Primitive::Group { clip, children } => {
                clip.is_some_and(|r| ![r.x, r.y, r.w, r.h].iter().all(|v| v.is_finite()))
                    || children.iter().any(Primitive::has_non_finite)
            }
        }
    }
}

/// A complete figure ready for a backend.
#[derive(Clone, Debug, Default, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct Scene {
    /// Width in points.
    pub width: f64,
    /// Height in points.
    pub height: f64,
    /// Page background; `None` is transparent.
    pub background: Option<Color>,
    /// Primitives in paint order.
    pub primitives: Vec<Primitive>,
}

impl Scene {
    /// An empty scene of the given size in points.
    #[must_use]
    pub fn new(width: f64, height: f64) -> Self {
        Self {
            width: width.max(1.0),
            height: height.max(1.0),
            background: None,
            primitives: Vec::new(),
        }
    }

    /// Append a primitive.
    pub fn push(&mut self, primitive: Primitive) {
        self.primitives.push(primitive);
    }

    /// Append several primitives.
    pub fn extend(&mut self, primitives: impl IntoIterator<Item = Primitive>) {
        self.primitives.extend(primitives);
    }

    /// Number of primitives.
    #[must_use]
    pub fn len(&self) -> usize {
        self.primitives.len()
    }

    /// Whether the scene has no primitives.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.primitives.is_empty()
    }

    /// Total drawing operations, including group children.
    #[must_use]
    pub fn op_count(&self) -> usize {
        self.primitives.iter().map(Primitive::op_count).sum()
    }

    /// Whether any primitive contains a non-finite coordinate.
    #[must_use]
    pub fn has_non_finite(&self) -> bool {
        self.primitives.iter().any(Primitive::has_non_finite)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rect_helpers() {
        let r = Rect::new(0.0, 0.0, 10.0, 20.0);
        assert_eq!(r.right(), 10.0);
        assert_eq!(r.bottom(), 20.0);
        assert_eq!(r.center_x(), 5.0);
        assert_eq!(r.center_y(), 10.0);
        assert!(r.contains(5.0, 5.0));
        assert!(!r.contains(11.0, 5.0));
        assert_eq!(r.inset(1.0), Rect::new(1.0, 1.0, 8.0, 18.0));
        assert_eq!(r.inset(50.0).area(), 0.0);
    }

    #[test]
    fn union_and_intersection() {
        let a = Rect::new(0.0, 0.0, 10.0, 10.0);
        let b = Rect::new(5.0, 5.0, 10.0, 10.0);
        assert_eq!(a.union(&b), Rect::new(0.0, 0.0, 15.0, 15.0));
        assert_eq!(a.intersection(&b), Rect::new(5.0, 5.0, 5.0, 5.0));
        let disjoint = a.intersection(&Rect::new(20.0, 20.0, 1.0, 1.0));
        assert_eq!(disjoint.area(), 0.0);
    }

    #[test]
    fn circle_is_closed_and_finite() {
        let c = Primitive::circle((10.0, 10.0), 2.0, Color::BLACK, None);
        match &c {
            Primitive::Path { ops, .. } => {
                assert_eq!(ops.len(), 6);
                assert_eq!(ops[5], PathOp::Close);
            }
            _ => panic!("expected path"),
        }
        assert!(!c.has_non_finite());
    }

    #[test]
    fn non_finite_detection() {
        let bad = Primitive::segment((0.0, 0.0), (f64::NAN, 1.0), StrokeStyle::default());
        assert!(bad.has_non_finite());
        let mut scene = Scene::new(100.0, 100.0);
        scene.push(bad);
        assert!(scene.has_non_finite());
    }

    #[test]
    fn scene_clamps_size() {
        let scene = Scene::new(0.0, -5.0);
        assert!(scene.width >= 1.0 && scene.height >= 1.0);
        assert!(scene.is_empty());
        assert_eq!(scene.op_count(), 0);
    }

    #[test]
    fn dash_patterns() {
        let dash = Dash::dotted(1.0);
        assert_eq!(dash.pattern, vec![1.0, 2.0]);
        let style = StrokeStyle::new(1.0, Color::BLACK).dashed(dash);
        assert!(style.dash.is_some());
    }

    #[test]
    fn text_runs_are_baseline_relative() {
        let placed = mathtext::render_math("x^2", &mathtext::LayoutOptions::default());
        let primitive = Primitive::text(10.0, 20.0, &placed, Anchor::Start, 0.0, Color::BLACK);
        match primitive {
            Primitive::Text { width, runs, .. } => {
                assert!((width - placed.width).abs() < 1e-9);
                assert!(runs.iter().any(|run| run.baseline.abs() < 1e-9));
            }
            _ => panic!("expected text"),
        }
    }
}
