//! Legend placement: rasterize the marks and choose the least-ink rectangle.
//!
//! The grid is 2 points per cell. Painting the same device-space primitives the
//! renderer paints keeps the cost honest for every mark, not just points and
//! lines. A summed-area table makes one rectangle cost one lookup, so the
//! solver can scan every position when no anchor is clean.

use crate::canvas::{PathOp, Primitive, Rect};

const CELL: f64 = 2.0;
/// Inner gap kept between the panel edge and the legend box.
pub(super) const MARGIN: f64 = 4.0;

/// One flattened subpath, with the curves already sampled into segments.
struct Subpath {
    points: Vec<(f64, f64)>,
    closed: bool,
}

/// Ink coverage for one panel plus its summed-area table.
struct InkGrid {
    panel: Rect,
    cols: usize,
    rows: usize,
    ink: Vec<f64>,
    sum: Vec<f64>,
}

/// Place a `width × height` legend inside `panel` with the least ink under it.
pub(super) fn solve(panel: Rect, width: f64, height: f64, marks: &[Primitive]) -> Rect {
    let mut grid = InkGrid::new(panel);
    for mark in marks {
        grid.paint(mark);
    }
    grid.finish();
    grid.best(width, height)
}

impl InkGrid {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    fn new(panel: Rect) -> Self {
        let cols = ((panel.w / CELL).ceil() as usize).max(1);
        let rows = ((panel.h / CELL).ceil() as usize).max(1);
        Self {
            panel,
            cols,
            rows,
            ink: vec![0.0; cols * rows],
            sum: Vec::new(),
        }
    }

    fn paint(&mut self, primitive: &Primitive) {
        match primitive {
            Primitive::Rect { rect, fill, stroke } => {
                if fill.is_some() {
                    self.fill_rect(*rect);
                }
                if stroke.is_some() {
                    self.stroke_rect(*rect);
                }
            }
            Primitive::Path { ops, stroke, fill } => {
                for subpath in flatten(ops) {
                    if fill.is_some() {
                        let (x0, y0, x1, y1) = bounds(&subpath.points);
                        if (x1 - x0) * (y1 - y0) <= 36.0 {
                            self.fill_rect(Rect::new(x0, y0, x1 - x0, y1 - y0));
                        } else {
                            self.fill_polygon(&subpath.points);
                        }
                        // A thin fill can fall between cell centres; its edges
                        // still block a legend.
                        self.stroke_polyline(&subpath.points, subpath.closed);
                    } else if stroke.is_some() {
                        self.stroke_polyline(&subpath.points, subpath.closed);
                    }
                }
            }
            Primitive::Text { x, y, width, .. } => {
                // An annotation is a text box about one line high.
                self.fill_rect(Rect::new(*x, *y - 8.0, *width, 8.0));
            }
            Primitive::Group { children, .. } => {
                for child in children {
                    self.paint(child);
                }
            }
        }
    }

    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    fn fill_rect(&mut self, rect: Rect) {
        let c0 = ((rect.x - self.panel.x) / CELL).floor().max(0.0) as usize;
        let r0 = ((rect.y - self.panel.y) / CELL).floor().max(0.0) as usize;
        let c1 = ((((rect.right() - self.panel.x) / CELL).ceil()).max(0.0) as usize).min(self.cols);
        let r1 =
            ((((rect.bottom() - self.panel.y) / CELL).ceil()).max(0.0) as usize).min(self.rows);
        for row in r0..r1 {
            for col in c0..c1 {
                let left = self.panel.x + col as f64 * CELL;
                let top = self.panel.y + row as f64 * CELL;
                let w = (rect.right().min(left + CELL) - rect.x.max(left)).max(0.0);
                let h = (rect.bottom().min(top + CELL) - rect.y.max(top)).max(0.0);
                self.ink[row * self.cols + col] += (w * h) / (CELL * CELL);
            }
        }
    }

    fn stroke_rect(&mut self, rect: Rect) {
        let points = [
            (rect.x, rect.y),
            (rect.right(), rect.y),
            (rect.right(), rect.bottom()),
            (rect.x, rect.bottom()),
        ];
        for pair in points.windows(2) {
            self.add_segment(pair[0], pair[1]);
        }
        self.add_segment(points[3], points[0]);
    }

    fn stroke_polyline(&mut self, points: &[(f64, f64)], closed: bool) {
        for pair in points.windows(2) {
            self.add_segment(pair[0], pair[1]);
        }
        if closed && points.len() > 2 {
            self.add_segment(points[points.len() - 1], points[0]);
        }
    }

    /// Walk the segment in half-cell steps and add one to each cell it enters.
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss
    )]
    fn add_segment(&mut self, from: (f64, f64), to: (f64, f64)) {
        let dx = to.0 - from.0;
        let dy = to.1 - from.1;
        if !(dx.is_finite() && dy.is_finite()) {
            return;
        }
        let steps = ((dx * dx + dy * dy).sqrt() / (CELL * 0.5)).ceil().max(1.0) as usize;
        for step in 0..=steps {
            let t = step as f64 / steps as f64;
            self.add_point(from.0 + dx * t, from.1 + dy * t);
        }
    }

    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    fn add_point(&mut self, x: f64, y: f64) {
        let col = (x - self.panel.x) / CELL;
        let row = (y - self.panel.y) / CELL;
        if col < 0.0 || row < 0.0 {
            return;
        }
        let (col, row) = (col as usize, row as usize);
        if col < self.cols && row < self.rows {
            self.ink[row * self.cols + col] += 1.0;
        }
    }

    /// Fill a polygon with the even-odd rule at cell centres.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    fn fill_polygon(&mut self, points: &[(f64, f64)]) {
        if points.len() < 3 {
            return;
        }
        let (_, y0, _, y1) = bounds(points);
        let r0 = (((y0 - self.panel.y) / CELL).floor().max(0.0) as usize).min(self.rows);
        let r1 = ((((y1 - self.panel.y) / CELL).ceil()).max(0.0) as usize).min(self.rows);
        let mut crossings: Vec<f64> = Vec::new();
        for row in r0..r1 {
            let y = self.panel.y + (row as f64 + 0.5) * CELL;
            crossings.clear();
            for index in 0..points.len() {
                let (ax, ay) = points[index];
                let (bx, by) = points[(index + 1) % points.len()];
                if (ay <= y) == (by <= y) || !(ay.is_finite() && by.is_finite()) {
                    continue;
                }
                crossings.push(ax + (y - ay) / (by - ay) * (bx - ax));
            }
            crossings.sort_by(f64::total_cmp);
            for pair in crossings.chunks_exact(2) {
                let (from, to) = (pair[0], pair[1]);
                let c0 = (((from - self.panel.x) / CELL).floor().max(0.0) as usize).min(self.cols);
                let c1 = (((to - self.panel.x) / CELL).ceil().max(0.0) as usize).min(self.cols);
                for col in c0..c1 {
                    let centre = self.panel.x + (col as f64 + 0.5) * CELL;
                    if centre >= from && centre <= to {
                        self.ink[row * self.cols + col] += 1.0;
                    }
                }
            }
        }
    }

    fn finish(&mut self) {
        let stride = self.cols + 1;
        self.sum = vec![0.0; stride * (self.rows + 1)];
        for row in 0..self.rows {
            for col in 0..self.cols {
                let value = self.ink[row * self.cols + col];
                let above = self.sum[row * stride + col + 1];
                let left = self.sum[(row + 1) * stride + col];
                let diagonal = self.sum[row * stride + col];
                self.sum[(row + 1) * stride + col + 1] = value + above + left - diagonal;
            }
        }
    }

    fn cost(&self, col: usize, row: usize, cols: usize, rows: usize) -> f64 {
        let stride = self.cols + 1;
        let right = col + cols;
        let bottom = row + rows;
        self.sum[bottom * stride + right]
            - self.sum[row * stride + right]
            - self.sum[bottom * stride + col]
            + self.sum[row * stride + col]
    }

    /// The ten matplotlib `loc="best"` candidates, in its order.
    fn anchors(
        min_col: usize,
        max_col: usize,
        min_row: usize,
        max_row: usize,
        centre_col: usize,
        centre_row: usize,
    ) -> [(usize, usize); 10] {
        [
            (max_col, min_row),       // upper right
            (min_col, min_row),       // upper left
            (min_col, max_row),       // lower left
            (max_col, max_row),       // lower right
            (max_col, centre_row),    // right
            (min_col, centre_row),    // center left
            (max_col, centre_row),    // center right
            (centre_col, max_row),    // lower center
            (centre_col, min_row),    // upper center
            (centre_col, centre_row), // center
        ]
    }

    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss
    )]
    fn best(&self, width: f64, height: f64) -> Rect {
        let cols = ((width / CELL).ceil() as usize).max(1);
        let rows = ((height / CELL).ceil() as usize).max(1);
        let margin = ((MARGIN / CELL).ceil() as usize).max(1);
        if cols + 2 * margin > self.cols || rows + 2 * margin > self.rows {
            let width = width.min(self.panel.w - 2.0 * MARGIN).max(1.0);
            let height = height.min(self.panel.h - 2.0 * MARGIN).max(1.0);
            return Rect::new(self.panel.x + MARGIN, self.panel.y + MARGIN, width, height);
        }
        let min_col = margin;
        let max_col = self.cols - cols - margin;
        let min_row = margin;
        let max_row = self.rows - rows - margin;
        let centre_col = (self.cols - cols) / 2;
        let centre_row = (self.rows - rows) / 2;
        let anchors = Self::anchors(min_col, max_col, min_row, max_row, centre_col, centre_row);
        for (col, row) in anchors {
            if self.cost(col, row, cols, rows) <= 1e-12 {
                return self.rect(col, row, cols, rows);
            }
        }

        let mut best = (f64::INFINITY, 0usize, usize::MAX);
        for row in min_row..=max_row {
            for col in min_col..=max_col {
                let cost = self.cost(col, row, cols, rows);
                let better = cost < best.0 - 1e-12
                    || ((cost - best.0).abs() <= 1e-12
                        && (row < best.2 || (row == best.2 && col > best.1)));
                if better {
                    best = (cost, col, row);
                }
            }
        }
        self.rect(best.1, best.2, cols, rows)
    }

    #[cfg(test)]
    fn anchor_rects(&self, width: f64, height: f64) -> Vec<Rect> {
        let cols = ((width / CELL).ceil() as usize).max(1);
        let rows = ((height / CELL).ceil() as usize).max(1);
        let margin = ((MARGIN / CELL).ceil() as usize).max(1);
        if cols + 2 * margin > self.cols || rows + 2 * margin > self.rows {
            return Vec::new();
        }
        let max_col = self.cols - cols - margin;
        let max_row = self.rows - rows - margin;
        let centre_col = (self.cols - cols) / 2;
        let centre_row = (self.rows - rows) / 2;
        Self::anchors(margin, max_col, margin, max_row, centre_col, centre_row)
            .into_iter()
            .map(|(col, row)| self.rect(col, row, cols, rows))
            .collect()
    }

    #[allow(clippy::cast_precision_loss)]
    fn rect(&self, col: usize, row: usize, cols: usize, rows: usize) -> Rect {
        Rect::new(
            self.panel.x + col as f64 * CELL,
            self.panel.y + row as f64 * CELL,
            cols as f64 * CELL,
            rows as f64 * CELL,
        )
    }
}

#[cfg(test)]
pub(super) fn anchor_rects(panel: Rect, width: f64, height: f64) -> Vec<Rect> {
    InkGrid::new(panel).anchor_rects(width, height)
}

/// Flatten path operations into polylines, sampling each cubic with 6 segments.
fn flatten(ops: &[PathOp]) -> Vec<Subpath> {
    let mut out = Vec::new();
    let mut points = Vec::new();
    let mut closed = false;
    let mut current = (0.0, 0.0);
    for op in ops {
        match *op {
            PathOp::MoveTo(x, y) => {
                push_subpath(&mut out, &mut points, &mut closed);
                points.push((x, y));
                current = (x, y);
            }
            PathOp::LineTo(x, y) => {
                points.push((x, y));
                current = (x, y);
            }
            PathOp::CubicTo {
                x1,
                y1,
                x2,
                y2,
                x,
                y,
            } => {
                for step in 1..=6u8 {
                    let t = f64::from(step) / 6.0;
                    let u = 1.0 - t;
                    let px = u * u * u * current.0
                        + 3.0 * u * u * t * x1
                        + 3.0 * u * t * t * x2
                        + t * t * t * x;
                    let py = u * u * u * current.1
                        + 3.0 * u * u * t * y1
                        + 3.0 * u * t * t * y2
                        + t * t * t * y;
                    points.push((px, py));
                }
                current = (x, y);
            }
            PathOp::Close => closed = true,
        }
    }
    push_subpath(&mut out, &mut points, &mut closed);
    out
}

fn push_subpath(out: &mut Vec<Subpath>, points: &mut Vec<(f64, f64)>, closed: &mut bool) {
    if points.len() >= 2 {
        out.push(Subpath {
            points: std::mem::take(points),
            closed: *closed,
        });
    } else {
        points.clear();
    }
    *closed = false;
}

fn bounds(points: &[(f64, f64)]) -> (f64, f64, f64, f64) {
    let mut x0 = f64::INFINITY;
    let mut y0 = f64::INFINITY;
    let mut x1 = f64::NEG_INFINITY;
    let mut y1 = f64::NEG_INFINITY;
    for (x, y) in points
        .iter()
        .copied()
        .filter(|(x, y)| x.is_finite() && y.is_finite())
    {
        x0 = x0.min(x);
        y0 = y0.min(y);
        x1 = x1.max(x);
        y1 = y1.max(y);
    }
    if x0.is_finite() && y0.is_finite() {
        (x0, y0, x1, y1)
    } else {
        (0.0, 0.0, 0.0, 0.0)
    }
}
