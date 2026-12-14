//! Polar axes: circular layout, polar projection, grid and ticks.
//!
//! A polar panel maps `(theta, r)` to device space around a fixed circle:
//! `theta` is the angle in radians, counter-clockwise from the right, and `r`
//! grows from `rmin` at the centre to `rmax` at the rim. The layout reserves
//! one ring of theta labels around the circle and places the usual title and
//! axis labels outside it.

use std::f64::consts::TAU;

use crate::canvas::{Anchor, PathOp, Primitive, Rect, Scene, StrokeStyle};
use crate::mark::{Layer, LayerKind, Marker};
use crate::marker::push_markers;
use crate::scale::{self, Scale, ScaleKind};
use crate::theme::Theme;

use super::marks::{resolve_color, step_vertices};
use super::ticks::{text_primitive, text_width};
use super::{Axes, MIN_PANEL, Prepared, TICK_PAD};

/// Radial gridline labels sit at this angle, as in matplotlib.
const RADIAL_LABEL_ANGLE: f64 = 22.5_f64 * (std::f64::consts::PI / 180.0);
/// Default padding above the data maximum, as a fraction of the maximum.
const RADIAL_PAD: f64 = 0.05;

/// The geometry of a polar panel in device space.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct PolarGeometry {
    /// Circle centre.
    pub center: (f64, f64),
    /// Rim radius.
    pub radius: f64,
    /// Radial value at the centre.
    pub rmin: f64,
    /// Radial value at the rim.
    pub rmax: f64,
}

impl PolarGeometry {
    fn span(self) -> f64 {
        self.rmax - self.rmin
    }

    /// Project `(theta, r)` to a device point, or `None` when it is outside the
    /// radial range or not finite.
    pub(crate) fn project(self, theta: f64, r: f64) -> Option<(f64, f64)> {
        if !theta.is_finite() || !r.is_finite() || self.span() <= 0.0 || self.radius <= 0.0 {
            return None;
        }
        let fraction = (r - self.rmin) / self.span();
        if !(0.0..=1.0).contains(&fraction) {
            return None;
        }
        let angle = theta.rem_euclid(TAU);
        Some((
            self.center.0 + self.radius * fraction * angle.cos(),
            self.center.1 - self.radius * fraction * angle.sin(),
        ))
    }

    /// Radius in points of the gridline for radial value `r`.
    fn ring_radius(self, r: f64) -> Option<f64> {
        if !r.is_finite() {
            return None;
        }
        let fraction = (r - self.rmin) / self.span();
        if (0.0..=1.0).contains(&fraction) {
            Some(self.radius * fraction)
        } else {
            None
        }
    }

    /// Unit direction in device space for `theta` (y grows down).
    fn direction(theta: f64) -> (f64, f64) {
        let angle = theta.rem_euclid(TAU);
        (angle.cos(), -angle.sin())
    }
}

/// Format an angle as whole degrees, as matplotlib's polar formatter does.
fn theta_label(theta: f64) -> String {
    if !theta.is_finite() {
        return String::new();
    }
    let degrees = theta.to_degrees();
    // Turn `-0` into `0`; matplotlib keeps a full turn as `360°`, so do not
    // wrap the label.
    let degrees = if degrees == 0.0 { 0.0 } else { degrees };
    format!("{degrees:.0}°")
}

/// Outer ring for theta labels on each side: the tick mark, the gap, half a
/// line for the vertical centring, and the widest label on that side.
fn label_rings(positions: &[f64], labels: &[String], theme: &Theme) -> (f64, f64) {
    let anchor = theme.tick_len + TICK_PAD + theme.tick_size * 0.5;
    let mut left = 0.0_f64;
    let mut right = 0.0_f64;
    for (theta, label) in positions.iter().zip(labels) {
        let (ux, _) = PolarGeometry::direction(*theta);
        let width = text_width(label, theme.face, theme.tick_size);
        if ux > 0.1 {
            right = right.max(width);
        } else if ux < -0.1 {
            left = left.max(width);
        }
    }
    (anchor + left + 2.0, anchor + right + 2.0)
}

fn theta_ticks(axes: &Axes) -> Vec<f64> {
    match &axes.xticks {
        Some(values) => values
            .iter()
            .copied()
            .filter(|value| value.is_finite())
            .collect(),
        None => (0..8).map(|index| f64::from(index) * TAU / 8.0).collect(),
    }
}

fn radial_ticks(axes: &Axes, rmin: f64, rmax: f64) -> (Vec<f64>, f64) {
    if let Some(values) = &axes.yticks {
        let values: Vec<f64> = values
            .iter()
            .copied()
            .filter(|value| value.is_finite() && *value >= rmin && *value <= rmax)
            .collect();
        let step = values
            .windows(2)
            .map(|pair| pair[1] - pair[0])
            .filter(|step| *step > 0.0)
            .fold(f64::INFINITY, f64::min);
        let step = if step.is_finite() { step } else { 1.0 };
        return (values, step);
    }
    let ticks = scale::nice_ticks(rmin, rmax, 4);
    let values = ticks
        .values
        .into_iter()
        .filter(|value| *value > rmin && *value <= rmax + 1e-12)
        .collect();
    (values, ticks.step)
}

/// Resolve the circular panel, its ticks and its labels inside `cell`.
pub(super) fn prepare(axes: &Axes, cell: Rect, theme: &Theme) -> Option<Prepared> {
    // Only marks that actually draw in polar mode may set the radial scale.
    let data_max = axes
        .layers
        .iter()
        .filter(|layer| layer.kind.supports_polar())
        .filter_map(Layer::bounds)
        .filter_map(|(_, _, _, high)| high.is_finite().then_some(high))
        .fold(0.0_f64, f64::max)
        .max(0.0);
    let (rmin, rmax) = match axes.ylim {
        Some((low, high)) if low.is_finite() && high.is_finite() && high > low.max(0.0) => {
            (low.max(0.0), high)
        }
        _ => {
            let high = if data_max.is_finite() && data_max > 0.0 {
                data_max * (1.0 + RADIAL_PAD)
            } else {
                1.0
            };
            (0.0, high)
        }
    };

    let x_positions = theta_ticks(axes);
    let x_labels: Vec<String> = x_positions
        .iter()
        .map(|theta| theta_label(*theta))
        .collect();
    let (y_positions, y_step) = radial_ticks(axes, rmin, rmax);
    let y_labels: Vec<String> = y_positions
        .iter()
        .map(|value| super::ticks::tick_text(*value, y_step, axes.y_format))
        .collect();

    let title_space = if axes.title.is_some() {
        theme.title_size * 1.7
    } else {
        2.0
    };
    let x_axis_label_space = if axes.xlabel.is_some() {
        theme.label_size * 1.8
    } else {
        0.0
    };
    let y_axis_label_space = if axes.ylabel.is_some() {
        theme.label_size * 1.5
    } else {
        0.0
    };
    // Theta labels extend past the rim; the left and right rings measure the
    // widest label that actually sits on each side.
    let (left_ring, right_ring) = label_rings(&x_positions, &x_labels, theme);
    let vertical_ring = theme.tick_len + TICK_PAD + theme.tick_size * 1.3;
    // A polar legend sits in its own column to the right, clear of the theta
    // labels. The circle shifts left to make room.
    let legend_size = if axes.show_legend {
        axes.legend_size(theme)
    } else {
        None
    };
    let legend_width = legend_size.map_or(0.0, |(width, _)| width);
    let legend_gap = if legend_size.is_some() { 12.0 } else { 0.0 };

    let left = cell.x + left_ring + y_axis_label_space;
    let right = cell.right() - right_ring - legend_width - legend_gap;
    let top = cell.y + title_space + vertical_ring;
    let bottom = cell.bottom() - (vertical_ring + x_axis_label_space);
    if right - left < MIN_PANEL || bottom - top < MIN_PANEL {
        return None;
    }
    let side = (right - left).min(bottom - top);
    let center = (f64::midpoint(left, right), f64::midpoint(top, bottom));
    let radius = side / 2.0;
    let panel = Rect::new(center.0 - radius, center.1 - radius, side, side);
    let polar = PolarGeometry {
        center,
        radius,
        rmin,
        rmax,
    };

    // `Prepared` requires scales, but a polar panel does not use them: every
    // mark goes through `PolarGeometry::project` instead.
    let x = Scale::new(ScaleKind::Linear, (0.0, TAU), (panel.x, panel.right()));
    let y = Scale::new(ScaleKind::Linear, (rmin, rmax), (panel.bottom(), panel.y));

    let legend = legend_size.and_then(|(width, height)| {
        let height = height.min(cell.h - 2.0 * vertical_ring);
        let x = panel.right() + right_ring + 4.0;
        let y = (panel.center_y() - height / 2.0).clamp(cell.y + 2.0, cell.bottom() - height - 2.0);
        axes.placed_legend(theme, Rect::new(x, y, width, height))
    });

    Some(Prepared {
        panel,
        x,
        y,
        x_positions,
        y_positions,
        x_labels,
        y_labels,
        x_minor: Vec::new(),
        y_minor: Vec::new(),
        legend,
        marks: Vec::new(),
        polar: Some(polar),
        colorbar: None,
    })
}

/// Paint a polar panel: grid, marks, rim, ticks and legend.
pub(super) fn draw(
    axes: &Axes,
    prepared: &Prepared,
    polar: PolarGeometry,
    scene: &mut Scene,
    theme: &Theme,
) {
    let panel = prepared.panel;
    if let Some(fill) = theme.panel {
        scene.push(Primitive::circle(polar.center, polar.radius, fill, None));
    }

    if axes.show_grid {
        if let Some(color) = theme.grid {
            let mut ops = Vec::new();
            for value in &prepared.y_positions {
                if let Some(radius) = polar.ring_radius(*value) {
                    if radius > 0.5 && radius < polar.radius - 0.5 {
                        Primitive::circle_ops(polar.center, radius, &mut ops);
                    }
                }
            }
            for theta in &prepared.x_positions {
                let (ux, uy) = PolarGeometry::direction(*theta);
                ops.push(PathOp::MoveTo(polar.center.0, polar.center.1));
                ops.push(PathOp::LineTo(
                    polar.center.0 + ux * polar.radius,
                    polar.center.1 + uy * polar.radius,
                ));
            }
            if !ops.is_empty() {
                scene.push(Primitive::Path {
                    ops,
                    stroke: Some(StrokeStyle::new(theme.grid_width, color)),
                    fill: None,
                });
            }
        }
    }

    let mut marks = Vec::new();
    for layer in &axes.layers {
        draw_layer(layer, polar, theme, &mut marks);
    }
    scene.push(Primitive::Group {
        clip: Some(panel),
        children: marks,
    });

    if theme.spine_width > 0.0 || theme.grid.is_some() {
        let mut ops = Vec::new();
        Primitive::circle_ops(polar.center, polar.radius, &mut ops);
        scene.push(Primitive::Path {
            ops,
            stroke: Some(StrokeStyle::new(
                theme.spine_width.max(0.4),
                theme.axis_line,
            )),
            fill: None,
        });
    }

    draw_ticks(axes, prepared, polar, theme, scene);
    Axes::draw_legend(prepared, theme, scene);
}

fn draw_ticks(
    axes: &Axes,
    prepared: &Prepared,
    polar: PolarGeometry,
    theme: &Theme,
    scene: &mut Scene,
) {
    let panel = prepared.panel;
    let (left_ring, _) = label_rings(&prepared.x_positions, &prepared.x_labels, theme);
    let rim = theme.tick_len + TICK_PAD + theme.tick_size * 1.3;
    let tick_stroke = StrokeStyle::new(theme.spine_width.max(0.4), theme.axis_line);
    let mut g = Vec::new();

    for (theta, label) in prepared.x_positions.iter().zip(&prepared.x_labels) {
        let (ux, uy) = PolarGeometry::direction(*theta);
        let inner = polar.radius;
        let outer = polar.radius + theme.tick_len;
        g.push(Primitive::segment(
            (polar.center.0 + ux * inner, polar.center.1 + uy * inner),
            (polar.center.0 + ux * outer, polar.center.1 + uy * outer),
            tick_stroke.clone(),
        ));
        let offset = outer + TICK_PAD + theme.tick_size * 0.5;
        let anchor = if ux.abs() < 0.1 {
            Anchor::Middle
        } else if ux > 0.0 {
            Anchor::Start
        } else {
            Anchor::End
        };
        g.push(text_primitive(
            polar.center.0 + ux * offset,
            polar.center.1 + uy * offset + theme.tick_size * 0.35,
            label,
            theme.tick_size,
            theme.face,
            theme.axis_text,
            anchor,
            0.0,
        ));
    }

    for (value, label) in prepared.y_positions.iter().zip(&prepared.y_labels) {
        let Some((x, y)) = polar.project(RADIAL_LABEL_ANGLE, *value) else {
            continue;
        };
        let width = text_width(label, theme.face, theme.tick_size);
        let (text_x, anchor) = if x + 3.0 + width <= polar.center.0 + polar.radius - 1.0 {
            (x + 3.0, Anchor::Start)
        } else {
            (x - 3.0, Anchor::End)
        };
        g.push(text_primitive(
            text_x,
            y - 2.0,
            label,
            theme.tick_size,
            theme.face,
            theme.axis_text,
            anchor,
            0.0,
        ));
    }

    if let Some(label) = &axes.xlabel {
        g.push(text_primitive(
            panel.center_x(),
            panel.bottom() + rim + theme.label_size,
            label,
            theme.label_size,
            theme.face,
            theme.axis_text,
            Anchor::Middle,
            0.0,
        ));
    }
    if let Some(label) = &axes.ylabel {
        let x = panel.x - left_ring - theme.label_size * 0.6;
        g.push(text_primitive(
            x,
            panel.center_y(),
            label,
            theme.label_size,
            theme.face,
            theme.axis_text,
            Anchor::Middle,
            -std::f64::consts::FRAC_PI_2,
        ));
    }
    if let Some(title) = &axes.title {
        g.push(text_primitive(
            panel.center_x(),
            panel.y - rim - 3.0,
            title,
            theme.title_size,
            theme.face,
            theme.figure_text,
            Anchor::Middle,
            0.0,
        ));
    }
    scene.extend(g);
}

fn draw_layer(layer: &Layer, polar: PolarGeometry, theme: &Theme, out: &mut Vec<Primitive>) {
    if !layer.kind.supports_polar() {
        return;
    }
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
            for run in projected_runs(x.iter().copied().zip(y.iter().copied()), polar) {
                out.push(Primitive::polyline(&run, stroke.clone()));
            }
        }
        LayerKind::Scatter { x, y } => {
            let points: Vec<(f64, f64)> = x
                .iter()
                .zip(y.iter())
                .filter_map(|(theta, radius)| polar.project(*theta, *radius))
                .collect();
            push_markers(out, marker, &points, marker_size, color);
        }
        LayerKind::Step { x, y, where_ } => {
            let samples: Vec<(f64, f64)> = x
                .iter()
                .zip(y.iter())
                .filter(|(theta, radius)| theta.is_finite() && radius.is_finite())
                .map(|(theta, radius)| (*theta, *radius))
                .collect();
            for run in projected_runs(step_vertices(&samples, *where_).into_iter(), polar) {
                out.push(Primitive::polyline(&run, stroke.clone()));
            }
        }
        // Filled, categorical and geo marks have no polar meaning here.
        _ => {}
    }
}

/// Project every finite sample, splitting the line where a sample is outside
/// the radial range.
fn projected_runs(
    samples: impl Iterator<Item = (f64, f64)>,
    polar: PolarGeometry,
) -> Vec<Vec<(f64, f64)>> {
    let mut runs = Vec::new();
    let mut current = Vec::new();
    for (theta, radius) in samples {
        match polar.project(theta, radius) {
            Some(point) => current.push(point),
            None => {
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

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> serde_json::Value {
        let text = include_str!("../../tests/golden/polar_reference.json");
        serde_json::from_str(text).expect("parse polar reference")
    }

    fn prepared(axes: &Axes) -> Prepared {
        axes.prepare(Rect::new(0.0, 0.0, 320.0, 320.0), &Theme::paper())
            .expect("polar panel fits")
    }

    #[test]
    fn default_theta_ticks_match_matplotlib() {
        let reference = fixture();
        let tick = &reference["ticks"]["theta"];
        let wanted: Vec<f64> = tick["radians"]
            .as_array()
            .expect("radians")
            .iter()
            .map(|value| value.as_f64().expect("number"))
            .collect();
        let labels: Vec<String> = tick["labels"]
            .as_array()
            .expect("labels")
            .iter()
            .map(|value| value.as_str().expect("label").to_string())
            .collect();

        let mut axes = Axes::new();
        axes.polar();
        let prepared = prepared(&axes);
        assert_eq!(prepared.x_positions.len(), wanted.len());
        for (got, want) in prepared.x_positions.iter().zip(&wanted) {
            assert!((got - want).abs() <= 1e-12, "{got} != {want}");
        }
        assert_eq!(prepared.x_labels, labels);
    }

    #[test]
    fn explicit_radial_ticks_match_matplotlib() {
        let reference = fixture();
        let tick = &reference["ticks"]["radial"];
        let values: Vec<f64> = tick["values"]
            .as_array()
            .expect("values")
            .iter()
            .map(|value| value.as_f64().expect("number"))
            .collect();
        let labels: Vec<String> = tick["labels"]
            .as_array()
            .expect("labels")
            .iter()
            .map(|value| value.as_str().expect("label").to_string())
            .collect();

        let mut axes = Axes::new();
        axes.polar().set_ylim(0.0, 5.0).set_yticks(values.clone());
        let prepared = prepared(&axes);
        assert_eq!(prepared.y_positions, values);
        assert_eq!(prepared.y_labels, labels);
    }

    #[test]
    fn explicit_theta_ticks_match_matplotlib() {
        let reference = fixture();
        let tick = &reference["ticks"]["explicit_theta"];
        let wanted: Vec<f64> = tick["radians"]
            .as_array()
            .expect("radians")
            .iter()
            .map(|value| value.as_f64().expect("number"))
            .collect();
        let labels: Vec<String> = tick["labels"]
            .as_array()
            .expect("labels")
            .iter()
            .map(|value| value.as_str().expect("label").to_string())
            .collect();

        let mut axes = Axes::new();
        axes.polar().set_xticks(wanted.clone());
        let prepared = prepared(&axes);
        assert_eq!(prepared.x_positions, wanted);
        assert_eq!(prepared.x_labels, labels);
    }

    #[test]
    fn unsupported_marks_do_not_scale_or_label() {
        let mut axes = Axes::new();
        axes.polar();
        axes.bar(&["phantom".to_string()], &[100.0])
            .label("phantom");
        axes.line(&[0.0, 1.0], &[1.0, 2.0]).label("signal");
        let prepared = prepared(&axes);
        assert!(
            prepared
                .y_positions
                .iter()
                .all(|value| *value <= 2.1 + 1e-12),
            "a skipped bar set the radial scale"
        );
        let legend = prepared.legend.expect("legend");
        assert_eq!(legend.entries.len(), 1);
        assert_eq!(legend.entries[0].label, "signal");
    }

    #[test]
    fn default_radial_ticks_stay_inside_the_rim() {
        let mut axes = Axes::new();
        axes.polar().line(&[0.0, 1.0, 2.0], &[1.0, 2.0, 3.0]);
        let prepared = prepared(&axes);
        assert!(
            prepared.y_positions.iter().any(|value| *value > 0.0),
            "radial ticks"
        );
        assert!(prepared.y_positions.iter().all(|value| *value > 0.0));
        assert!(
            prepared
                .y_positions
                .iter()
                .all(|value| *value <= 3.0 * 1.05 + 1e-12)
        );
    }

    #[test]
    fn theta_labels_are_whole_degrees() {
        assert_eq!(theta_label(0.5), "29°");
        assert_eq!(theta_label(1.0), "57°");
        assert_eq!(theta_label(TAU), "360°");
        assert_eq!(theta_label(-std::f64::consts::FRAC_PI_2), "-90°");
    }

    #[test]
    fn projection_wraps_and_rejects_out_of_range_radii() {
        let polar = PolarGeometry {
            center: (100.0, 100.0),
            radius: 50.0,
            rmin: 0.0,
            rmax: 10.0,
        };
        let east = polar.project(0.0, 5.0).expect("east");
        assert!((east.0 - 125.0).abs() < 1e-12);
        assert!((east.1 - 100.0).abs() < 1e-12);
        let north = polar
            .project(std::f64::consts::FRAC_PI_2, 5.0)
            .expect("north");
        assert!((north.0 - 100.0).abs() < 1e-12);
        assert!((north.1 - 75.0).abs() < 1e-12);
        // -90 degrees is the same direction as 270 degrees.
        let wrapped = polar
            .project(-std::f64::consts::FRAC_PI_2, 5.0)
            .expect("wrapped");
        let south = polar
            .project(3.0 * std::f64::consts::FRAC_PI_2, 5.0)
            .expect("south");
        assert!((wrapped.0 - south.0).abs() < 1e-12);
        assert!((wrapped.1 - south.1).abs() < 1e-12);
        assert!(polar.project(0.0, 10.0).is_some());
        assert!(polar.project(0.0, 10.5).is_none());
        assert!(polar.project(0.0, -0.1).is_none());
        assert!(polar.project(f64::NAN, 1.0).is_none());
        assert!((polar.ring_radius(2.5).expect("ring") - 12.5).abs() < 1e-12);
        assert!(polar.ring_radius(12.0).is_none());
    }

    #[test]
    fn tiny_cell_is_skipped_not_panicked() {
        let mut axes = Axes::new();
        axes.polar().line(&[0.0, 1.0], &[1.0, 2.0]);
        assert!(
            axes.prepare(Rect::new(0.0, 0.0, 8.0, 8.0), &Theme::paper())
                .is_none()
        );
    }
}
