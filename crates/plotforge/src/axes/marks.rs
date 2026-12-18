//! Mark geometry: turns a layer's data into device-space primitives.

use crate::canvas::{Anchor, Primitive, Rect, StrokeStyle};
use crate::color::{Color, ColorMap, ColorNorm};
use crate::geo::GeoProjection;
use crate::mark::{BarKind, Layer, LayerKind, Marker, StepWhere};
use crate::marker::{push_marker, push_markers};
use crate::scale::Scale;
use crate::stats;
use crate::theme::Theme;

use super::Prepared;
use super::ticks::text_primitive;

pub(super) fn resolve_color(layer: &Layer, theme: &Theme) -> Color {
    let base = layer
        .style
        .color
        .unwrap_or_else(|| theme.series_color(layer.index));
    match layer.style.alpha {
        Some(alpha) => base.with_alpha(alpha),
        None => base,
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) struct BarContext {
    pub(super) count: usize,
    pub(super) ordinal: usize,
}

#[allow(clippy::too_many_lines)]
pub(super) fn draw_layer(
    layer: &Layer,
    prepared: &Prepared,
    theme: &Theme,
    geo: Option<&GeoProjection>,
    bars: BarContext,
    out: &mut Vec<Primitive>,
) {
    let color = resolve_color(layer, theme);
    let width = layer.style.width.unwrap_or(theme.line_width);
    let marker = layer.style.marker.unwrap_or(Marker::Circle);
    let marker_size = layer.style.marker_size.unwrap_or(theme.marker_size);
    let mut stroke = StrokeStyle::new(width, color);
    if let Some(dash) = &layer.style.dash {
        stroke = stroke.dashed(dash.clone());
    }

    match &layer.kind {
        LayerKind::Line { x, y } => {
            for run in split_runs(x, y, &prepared.x, &prepared.y) {
                out.push(Primitive::polyline(&run, stroke.clone()));
            }
        }
        LayerKind::Scatter { x, y } => {
            let points: Vec<(f64, f64)> = x
                .iter()
                .zip(y.iter())
                .filter_map(|(sx, sy)| Some((prepared.x.forward(*sx)?, prepared.y.forward(*sy)?)))
                .collect();
            push_markers(out, marker, &points, marker_size, color);
        }
        LayerKind::Step { x, y, where_ } => {
            let points = step_points(x, y, *where_, &prepared.x, &prepared.y);
            for run in points {
                out.push(Primitive::polyline(&run, stroke.clone()));
            }
        }
        LayerKind::Ribbon { x, lo, hi } => {
            let fill = layer
                .style
                .fill_alpha
                .map_or(color.with_alpha(0.28), |alpha| color.with_alpha(alpha));
            draw_band(out, prepared, x, lo, hi, fill);
        }
        LayerKind::Stream { x, lo, hi } => {
            let fill = match layer.style.fill_alpha {
                Some(alpha) => color.with_alpha(alpha * f64::from(color.a) / 255.0),
                None => color,
            };
            draw_band(out, prepared, x, lo, hi, fill);
        }
        LayerKind::ErrorBar {
            x,
            y,
            yerr_lo,
            yerr_hi,
            xerr,
        } => {
            let cap = 2.6;
            for (index, (sx, sy)) in x.iter().zip(y.iter()).enumerate() {
                let (Some(px), Some(py)) = (prepared.x.forward(*sx), prepared.y.forward(*sy))
                else {
                    continue;
                };
                let lo = yerr_lo.get(index).copied().unwrap_or(0.0).abs();
                let hi = yerr_hi.get(index).copied().unwrap_or(0.0).abs();
                if let (Some(plo), Some(phi)) =
                    (prepared.y.forward(sy - lo), prepared.y.forward(sy + hi))
                {
                    out.push(Primitive::segment((px, plo), (px, phi), stroke.clone()));
                    out.push(Primitive::segment(
                        (px - cap, plo),
                        (px + cap, plo),
                        stroke.clone(),
                    ));
                    out.push(Primitive::segment(
                        (px - cap, phi),
                        (px + cap, phi),
                        stroke.clone(),
                    ));
                }
                if let Some(error) = xerr.get(index).filter(|e| e.is_finite()) {
                    if let (Some(pleft), Some(pright)) = (
                        prepared.x.forward(sx - error.abs()),
                        prepared.x.forward(sx + error.abs()),
                    ) {
                        out.push(Primitive::segment(
                            (pleft, py),
                            (pright, py),
                            stroke.clone(),
                        ));
                    }
                }
            }
            // Draw the sample marker on top of the bars.
            for (sx, sy) in x.iter().zip(y.iter()) {
                if let (Some(px), Some(py)) = (prepared.x.forward(*sx), prepared.y.forward(*sy)) {
                    push_marker(out, marker, (px, py), marker_size * 0.8, color);
                }
            }
        }
        LayerKind::Bar {
            labels,
            values,
            kind,
        } => {
            let (slot, ordinal) = match kind {
                BarKind::Grouped => (0.8 / bars.count as f64, bars.ordinal),
                BarKind::Stacked => (0.8, 0),
            };
            let mut stack = vec![0.0_f64; labels.len()];
            for (index, value) in values.iter().enumerate() {
                if !value.is_finite() {
                    continue;
                }
                let x_center = index as f64;
                let left_value = if *kind == BarKind::Grouped {
                    x_center - 0.4 + slot * ordinal as f64
                } else {
                    x_center - 0.4
                };
                let from = if *kind == BarKind::Stacked {
                    stack[index]
                } else {
                    0.0
                };
                let to = from + *value;
                if *kind == BarKind::Stacked {
                    stack[index] = to;
                }
                let (Some(x0), Some(x1), Some(y0), Some(y1)) = (
                    prepared.x.forward(left_value),
                    prepared.x.forward(left_value + slot),
                    prepared.y.forward(from),
                    prepared.y.forward(to),
                ) else {
                    continue;
                };
                let rect = Rect::new(x0, y0.min(y1), (x1 - x0).max(0.5), (y1 - y0).abs().max(0.5));
                let fill = match layer.style.fill_alpha {
                    Some(alpha) => color.with_alpha(alpha * f64::from(color.a) / 255.0),
                    None => color,
                };
                out.push(Primitive::Rect {
                    rect,
                    fill: Some(fill),
                    stroke: None,
                });
            }
        }
        LayerKind::Hist { values, bins } => {
            let hist = stats::histogram(values, *bins);
            let stroke_color = theme.background;
            for index in 0..hist.counts.len() {
                let (Some(x0), Some(x1), Some(y0), Some(y1)) = (
                    prepared.x.forward(hist.edges[index]),
                    prepared.x.forward(hist.edges[index + 1]),
                    prepared.y.forward(0.0),
                    prepared.y.forward(hist.counts[index]),
                ) else {
                    continue;
                };
                out.push(Primitive::Rect {
                    rect: Rect::new(x0, y0.min(y1), (x1 - x0).max(0.5), (y1 - y0).abs().max(0.5)),
                    fill: Some(color),
                    stroke: Some(StrokeStyle::new(0.4, stroke_color)),
                });
            }
        }
        LayerKind::Hist2d {
            x,
            y,
            bins_x,
            bins_y,
        } => {
            let hist = stats::histogram2d(x, y, *bins_x, *bins_y);
            let map = layer.color_map(theme).unwrap_or(theme.cmap);
            draw_hist2d(out, prepared, layer, &hist, map);
        }
        LayerKind::HexBin { x, y, gridsize } => {
            let bins = stats::hexbin(x, y, *gridsize);
            let map = layer.color_map(theme).unwrap_or(theme.cmap);
            draw_hexbin(out, prepared, layer, &bins, map);
        }
        LayerKind::Box { groups } => {
            for (index, (_, samples)) in groups.iter().enumerate() {
                let Some(box_stats) = stats::box_stats(samples) else {
                    continue;
                };
                let center = index as f64;
                let half = 0.3;
                let (Some(px0), Some(px1), Some(py_q1), Some(py_q3), Some(py_med)) = (
                    prepared.x.forward(center - half),
                    prepared.x.forward(center + half),
                    prepared.y.forward(box_stats.q1),
                    prepared.y.forward(box_stats.q3),
                    prepared.y.forward(box_stats.median),
                ) else {
                    continue;
                };
                let Some(py_low) = prepared.y.forward(box_stats.whisker_low) else {
                    continue;
                };
                let Some(py_high) = prepared.y.forward(box_stats.whisker_high) else {
                    continue;
                };
                let cx = prepared.x.forward(center).unwrap_or(px0);
                let fill = color.with_alpha(0.22);
                out.push(Primitive::polygon(
                    &[(px0, py_q3), (px1, py_q3), (px1, py_q1), (px0, py_q1)],
                    fill,
                    Some(stroke.clone()),
                ));
                out.push(Primitive::segment(
                    (px0, py_med),
                    (px1, py_med),
                    StrokeStyle::new(width * 1.4, color),
                ));
                out.push(Primitive::segment(
                    (cx, py_high),
                    (cx, py_q3),
                    stroke.clone(),
                ));
                out.push(Primitive::segment(
                    (cx, py_low),
                    (cx, py_q1),
                    stroke.clone(),
                ));
                let cap = 3.0;
                out.push(Primitive::segment(
                    (cx - cap, py_high),
                    (cx + cap, py_high),
                    stroke.clone(),
                ));
                out.push(Primitive::segment(
                    (cx - cap, py_low),
                    (cx + cap, py_low),
                    stroke.clone(),
                ));
                for outlier in &box_stats.outliers {
                    if let (Some(px), Some(py)) =
                        (prepared.x.forward(center), prepared.y.forward(*outlier))
                    {
                        push_marker(out, Marker::Circle, (px, py), 1.8, color);
                    }
                }
            }
        }
        LayerKind::Violin { groups } => draw_violin(
            out,
            prepared,
            groups,
            color,
            &stroke,
            width,
            layer.style.fill_alpha,
        ),
        LayerKind::Heatmap { x, y, z, .. } => {
            let (low, high) = layer.color_range().unwrap_or((0.0, 1.0));
            let map = layer.color_map(theme).unwrap_or(theme.cmap);
            let x_edges = edges(x);
            let y_edges = edges(y);
            for (row, values) in z.iter().enumerate() {
                if row + 1 >= y_edges.len() {
                    break;
                }
                for (col, value) in values.iter().enumerate() {
                    if col + 1 >= x_edges.len() || !value.is_finite() {
                        continue;
                    }
                    let (Some(x0), Some(x1), Some(y0), Some(y1)) = (
                        prepared.x.forward(x_edges[col]),
                        prepared.x.forward(x_edges[col + 1]),
                        prepared.y.forward(y_edges[row]),
                        prepared.y.forward(y_edges[row + 1]),
                    ) else {
                        continue;
                    };
                    let Some(t) = layer.color_norm.normalize(*value, low, high) else {
                        continue;
                    };
                    out.push(Primitive::Rect {
                        rect: Rect::new(
                            x0.min(x1),
                            y0.min(y1),
                            (x1 - x0).abs() + 0.05,
                            (y1 - y0).abs() + 0.05,
                        ),
                        fill: Some(map.sample(t)),
                        stroke: None,
                    });
                }
            }
        }
        LayerKind::Contour { x, y, z, .. } => {
            let map = layer.color_map(theme).unwrap_or(theme.cmap);
            if let Some((low, high)) = layer.color_range() {
                let resolved = layer.contour_levels().unwrap_or_default();
                if resolved.len() >= 2 {
                    for level in resolved {
                        let Some(t) = layer.color_norm.normalize(level, low, high) else {
                            continue;
                        };
                        let contour_color = map.sample(t);
                        for line in stats::contour(x, y, z, level) {
                            let points: Vec<(f64, f64)> = line
                                .iter()
                                .filter_map(|(cx, cy)| {
                                    Some((prepared.x.forward(*cx)?, prepared.y.forward(*cy)?))
                                })
                                .collect();
                            if points.len() >= 2 {
                                out.push(Primitive::polyline(
                                    &points,
                                    StrokeStyle::new(width * 0.9, contour_color),
                                ));
                            }
                        }
                    }
                }
            }
        }
        LayerKind::HLine { y } => {
            if let Some(py) = prepared.y.forward(*y) {
                out.push(Primitive::segment(
                    (prepared.panel.x, py),
                    (prepared.panel.right(), py),
                    stroke,
                ));
            }
        }
        LayerKind::VLine { x } => {
            if let Some(px) = prepared.x.forward(*x) {
                out.push(Primitive::segment(
                    (px, prepared.panel.y),
                    (px, prepared.panel.bottom()),
                    stroke,
                ));
            }
        }
        LayerKind::Annotate { x, y, text, dx, dy } => {
            if let (Some(px), Some(py)) = (prepared.x.forward(*x), prepared.y.forward(*y)) {
                let text_color = layer.style.color.map_or(theme.axis_text, |base| {
                    layer
                        .style
                        .alpha
                        .map_or(base, |alpha| base.with_alpha(alpha))
                });
                out.push(text_primitive(
                    px + dx,
                    py + dy,
                    text,
                    theme.tick_size,
                    theme.face,
                    text_color,
                    Anchor::Start,
                    0.0,
                ));
            }
        }
        LayerKind::GeoLine { lines } => {
            let Some(geo) = geo else {
                return;
            };
            for line in lines {
                for piece in geo.project_line(line, 1.0) {
                    let points: Vec<(f64, f64)> = piece
                        .into_iter()
                        .filter_map(|(gx, gy)| {
                            Some((prepared.x.forward(gx)?, prepared.y.forward(gy)?))
                        })
                        .collect();
                    if points.len() >= 2 {
                        out.push(Primitive::polyline(&points, stroke.clone()));
                    }
                }
            }
        }
        LayerKind::GeoScatter { points, values } => {
            let Some(geo) = geo else {
                return;
            };
            let mut placed: Vec<(usize, (f64, f64))> = Vec::with_capacity(points.len());
            for (index, point) in points.iter().enumerate() {
                let Some((gx, gy)) = geo.forward(*point) else {
                    continue;
                };
                if let (Some(px), Some(py)) = (prepared.x.forward(gx), prepared.y.forward(gy)) {
                    placed.push((index, (px, py)));
                }
            }
            if values.is_empty() {
                let centers: Vec<(f64, f64)> = placed.iter().map(|&(_, center)| center).collect();
                push_markers(out, marker, &centers, marker_size, color);
            } else {
                let Some((low, high)) = layer.color_range() else {
                    return;
                };
                let map = layer.color_map(theme).unwrap_or(theme.cmap);
                for &(index, center) in &placed {
                    let Some(value) = values.get(index).copied() else {
                        continue;
                    };
                    let Some(t) = layer.color_norm.normalize(value, low, high) else {
                        continue;
                    };
                    push_marker(out, marker, center, marker_size, map.sample(t));
                }
            }
        }
    }
}

/// Colour for a count cell, normalised over the count range like matplotlib.
/// A log norm has no colour for a non-positive cell, so it returns `None`.
fn count_color(norm: ColorNorm, map: ColorMap, value: f64, low: f64, high: f64) -> Option<Color> {
    norm.normalize(value, low, high).map(|t| map.sample(t))
}

fn draw_hist2d(
    out: &mut Vec<Primitive>,
    prepared: &Prepared,
    layer: &Layer,
    hist: &stats::Histogram2d,
    map: ColorMap,
) {
    let (low, high) = layer.color_range().unwrap_or((0.0, 1.0));
    for (col, counts) in hist.counts.iter().enumerate() {
        let (Some(x0), Some(x1)) = (
            prepared.x.forward(hist.x_edges[col]),
            prepared.x.forward(hist.x_edges[col + 1]),
        ) else {
            continue;
        };
        for (row, value) in counts.iter().enumerate() {
            let (Some(y0), Some(y1)) = (
                prepared.y.forward(hist.y_edges[row]),
                prepared.y.forward(hist.y_edges[row + 1]),
            ) else {
                continue;
            };
            let Some(fill) = count_color(layer.color_norm, map, *value, low, high) else {
                continue;
            };
            out.push(Primitive::Rect {
                rect: Rect::new(
                    x0.min(x1),
                    y0.min(y1),
                    (x1 - x0).abs() + 0.05,
                    (y1 - y0).abs() + 0.05,
                ),
                fill: Some(fill),
                stroke: None,
            });
        }
    }
}

fn draw_hexbin(
    out: &mut Vec<Primitive>,
    prepared: &Prepared,
    layer: &Layer,
    bins: &stats::HexBin,
    map: ColorMap,
) {
    let (low, high) = layer.color_range().unwrap_or((0.0, 1.0));
    let corners = bins.corners();
    for (center, count) in bins.centers.iter().zip(&bins.counts) {
        let Some(fill) = count_color(layer.color_norm, map, *count, low, high) else {
            continue;
        };
        let points: Vec<(f64, f64)> = corners
            .iter()
            .filter_map(|(dx, dy)| {
                Some((
                    prepared.x.forward(center.0 + dx)?,
                    prepared.y.forward(center.1 + dy)?,
                ))
            })
            .collect();
        if points.len() == 6 {
            // A same-colour edge closes the antialiasing seams between cells.
            out.push(Primitive::polygon(
                &points,
                fill,
                Some(StrokeStyle::new(0.35, fill)),
            ));
        }
    }
}

/// Fill a band between `lo` and `hi`, in matplotlib's polygon order: the upper
/// edge at the first sample, the lower edge forward, then the upper edge back.
/// Non-finite samples split the band into separate polygons.
fn draw_band(
    out: &mut Vec<Primitive>,
    prepared: &Prepared,
    x: &[f64],
    lo: &[f64],
    hi: &[f64],
    fill: Color,
) {
    let mut run: Vec<(f64, f64, f64)> = Vec::new();
    let flush = |run: &mut Vec<(f64, f64, f64)>, out: &mut Vec<Primitive>| {
        if run.len() >= 2 {
            let mut polygon = Vec::with_capacity(run.len() * 2 + 1);
            let (first_x, _, first_hi) = run[0];
            polygon.push((first_x, first_hi));
            for &(px, plo, _) in run.iter() {
                polygon.push((px, plo));
            }
            for &(px, _, phi) in run.iter().rev() {
                polygon.push((px, phi));
            }
            out.push(Primitive::polygon(&polygon, fill, None));
        }
        run.clear();
    };
    for index in 0..x.len().min(lo.len()).min(hi.len()) {
        match (
            prepared.x.forward(x[index]),
            prepared.y.forward(lo[index]),
            prepared.y.forward(hi[index]),
        ) {
            (Some(px), Some(plo), Some(phi)) => run.push((px, plo, phi)),
            _ => flush(&mut run, out),
        }
    }
    flush(&mut run, out);
}

fn draw_violin(
    out: &mut Vec<Primitive>,
    prepared: &Prepared,
    groups: &[(String, Vec<f64>)],
    color: Color,
    stroke: &StrokeStyle,
    width: f64,
    fill_alpha: Option<f64>,
) {
    let fill = match fill_alpha {
        Some(alpha) => color.with_alpha(alpha * f64::from(color.a) / 255.0),
        None => color.with_alpha(0.30),
    };
    for (index, (_, samples)) in groups.iter().enumerate() {
        let Some(kde) = stats::gaussian_kde(samples, 64) else {
            continue;
        };
        let peak = kde.density.iter().copied().fold(0.0, f64::max);
        if !peak.is_finite() || peak <= 0.0 {
            continue;
        }
        let center = index as f64;
        let (Some(cx), Some(edge)) = (prepared.x.forward(center), prepared.x.forward(center + 0.4))
        else {
            continue;
        };
        let half = (edge - cx).abs();
        let mut right = Vec::with_capacity(kde.grid.len());
        let mut left = Vec::with_capacity(kde.grid.len());
        for (value, density) in kde.grid.iter().zip(&kde.density) {
            let Some(py) = prepared.y.forward(*value) else {
                continue;
            };
            let half_width = half * density / peak;
            right.push((cx + half_width, py));
            left.push((cx - half_width, py));
        }
        if right.len() < 2 {
            continue;
        }
        let mut polygon = right;
        polygon.extend(left.into_iter().rev());
        out.push(Primitive::polygon(&polygon, fill, Some(stroke.clone())));
        if let Some(box_stats) = stats::box_stats(samples) {
            if let Some(py) = prepared.y.forward(box_stats.median) {
                out.push(Primitive::segment(
                    (cx - half * 0.4, py),
                    (cx + half * 0.4, py),
                    StrokeStyle::new(width * 1.3, color),
                ));
            }
        }
    }
}

fn edges(values: &[f64]) -> Vec<f64> {
    if values.len() < 2 {
        let v = values.first().copied().unwrap_or(0.0);
        return vec![v - 0.5, v + 0.5];
    }
    let mut out = Vec::with_capacity(values.len() + 1);
    out.push(values[0] - (values[1] - values[0]) * 0.5);
    for pair in values.windows(2) {
        out.push(f64::midpoint(pair[0], pair[1]));
    }
    out.push(
        values[values.len() - 1] + (values[values.len() - 1] - values[values.len() - 2]) * 0.5,
    );
    out
}

fn split_runs(x: &[f64], y: &[f64], sx: &Scale, sy: &Scale) -> Vec<Vec<(f64, f64)>> {
    let mut runs = Vec::new();
    let mut current: Vec<(f64, f64)> = Vec::new();
    for (a, b) in x.iter().zip(y.iter()) {
        match (sx.forward(*a), sy.forward(*b)) {
            (Some(px), Some(py)) if px.is_finite() && py.is_finite() => current.push((px, py)),
            _ => {
                if current.len() >= 2 {
                    runs.push(std::mem::take(&mut current));
                } else {
                    current.clear();
                }
            }
        }
    }
    if current.len() >= 2 {
        runs.push(current);
    }
    runs
}

fn step_points(
    x: &[f64],
    y: &[f64],
    where_: StepWhere,
    sx: &Scale,
    sy: &Scale,
) -> Vec<Vec<(f64, f64)>> {
    let points: Vec<(f64, f64)> = x
        .iter()
        .zip(y.iter())
        .filter_map(|(a, b)| Some((sx.forward(*a)?, sy.forward(*b)?)))
        .collect();
    if points.len() < 2 {
        return Vec::new();
    }
    vec![step_vertices(&points, where_)]
}

/// Step vertices in data or device space, before a line is drawn.
///
/// Both the Cartesian and polar paths use this, so a step means the same thing
/// in each: the vertical segment sits at the midpoint, the left sample or the
/// right sample of each pair.
pub(super) fn step_vertices(samples: &[(f64, f64)], where_: StepWhere) -> Vec<(f64, f64)> {
    if samples.len() < 2 {
        return samples.to_vec();
    }
    let mut out = Vec::with_capacity(samples.len() * 2);
    out.push(samples[0]);
    for pair in samples.windows(2) {
        let ((ax, ay), (bx, by)) = (pair[0], pair[1]);
        match where_ {
            StepWhere::Mid => {
                let mid = f64::midpoint(ax, bx);
                out.push((mid, ay));
                out.push((mid, by));
            }
            StepWhere::Pre => {
                out.push((bx, ay));
            }
            StepWhere::Post => {
                out.push((ax, by));
            }
        }
        out.push((bx, by));
    }
    out
}
