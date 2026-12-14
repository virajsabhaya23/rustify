//! Tick labels and tick marks for one axes.

use mathtext::{FontFace, LayoutOptions};

use crate::canvas::{Anchor, PathOp, Primitive, Scene, StrokeStyle};
use crate::color::Color;
use crate::fmt;
use crate::theme::Theme;

use super::{Axes, Prepared, TICK_PAD};

/// How tick labels are formatted.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TickFormat {
    /// Let the tick step decide.
    #[default]
    Auto,
    /// SI suffixes (`1.5k`, `2.5M`).
    Si,
    /// Percentages from a fraction.
    Percent,
    /// Scientific notation.
    Scientific,
    /// Fixed number of decimals.
    Fixed(usize),
}

pub(super) fn tick_text(value: f64, step: f64, format: TickFormat) -> String {
    match format {
        TickFormat::Auto => fmt::tick(value, step),
        TickFormat::Si => fmt::si(value),
        TickFormat::Percent => fmt::percent(value, 0),
        TickFormat::Scientific => fmt::scientific(value),
        TickFormat::Fixed(decimals) => fmt::num_prec(value, decimals),
    }
}

pub(super) fn text_metrics(text: &str, face: FontFace, size: f64) -> (f64, f64, f64) {
    let laid = mathtext::render_mixed(
        text,
        &LayoutOptions {
            font_size: size,
            face,
            display: false,
        },
    );
    (laid.width, laid.ascent, laid.descent)
}

pub(super) fn text_width(text: &str, face: FontFace, size: f64) -> f64 {
    text_metrics(text, face, size).0
}

pub(super) fn text_primitive(
    x: f64,
    baseline: f64,
    text: &str,
    size: f64,
    face: FontFace,
    color: Color,
    anchor: Anchor,
    angle: f64,
) -> Primitive {
    let laid = mathtext::render_mixed(
        text,
        &LayoutOptions {
            font_size: size,
            face,
            display: false,
        },
    );
    Primitive::text(x, baseline, &laid, anchor, angle, color)
}

impl Axes {
    pub(super) fn draw_ticks(&self, prepared: &Prepared, theme: &Theme, scene: &mut Scene) {
        let panel = prepared.panel;
        let tick_stroke = StrokeStyle::new(theme.spine_width.max(0.4), theme.axis_line);
        // Minor log ticks first, so a major tick always paints over one if the
        // two ever coincide at a rounded position.
        let mut g = Self::minor_tick_paths(prepared, theme);
        for (value, label) in prepared.x_positions.iter().zip(prepared.x_labels.iter()) {
            let Some(px) = prepared.x.forward(*value) else {
                continue;
            };
            if px < panel.x - 0.5 || px > panel.right() + 0.5 {
                continue;
            }
            g.push(Primitive::segment(
                (px, panel.bottom()),
                (px, panel.bottom() + theme.tick_len),
                tick_stroke.clone(),
            ));
            g.push(text_primitive(
                px,
                panel.bottom() + theme.tick_len + TICK_PAD + theme.tick_size,
                label,
                theme.tick_size,
                theme.face,
                theme.axis_text,
                Anchor::Middle,
                0.0,
            ));
        }
        for (value, label) in prepared.y_positions.iter().zip(prepared.y_labels.iter()) {
            let Some(py) = prepared.y.forward(*value) else {
                continue;
            };
            if py < panel.y - 0.5 || py > panel.bottom() + 0.5 {
                continue;
            }
            g.push(Primitive::segment(
                (panel.x - theme.tick_len, py),
                (panel.x, py),
                tick_stroke.clone(),
            ));
            g.push(text_primitive(
                panel.x - theme.tick_len - TICK_PAD,
                py + theme.tick_size * 0.35,
                label,
                theme.tick_size,
                theme.face,
                theme.axis_text,
                Anchor::End,
                0.0,
            ));
        }
        if let Some(label) = &self.xlabel {
            g.push(text_primitive(
                panel.center_x(),
                panel.bottom() + theme.tick_len + theme.tick_size * 2.4 + theme.label_size,
                label,
                theme.label_size,
                theme.face,
                theme.axis_text,
                Anchor::Middle,
                0.0,
            ));
        }
        if let Some(label) = &self.ylabel {
            let x = panel.x - theme.tick_len - TICK_PAD - theme.label_size * 1.2 - 14.0;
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
        if let Some(title) = &self.title {
            let baseline = panel.y - 5.0;
            g.push(text_primitive(
                panel.center_x(),
                baseline,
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

    /// One batched path per axis, with one subpath per minor tick: 32 ticks
    /// cost two elements, not 32.
    pub(super) fn minor_tick_paths(prepared: &Prepared, theme: &Theme) -> Vec<Primitive> {
        let panel = prepared.panel;
        let len = theme.minor_tick_len;
        let stroke = StrokeStyle::new(theme.spine_width.max(0.4), theme.axis_line);
        let mut paths = Vec::new();

        let mut x_ops = Vec::new();
        for value in &prepared.x_minor {
            let Some(px) = prepared.x.forward(*value) else {
                continue;
            };
            x_ops.push(PathOp::MoveTo(px, panel.bottom()));
            x_ops.push(PathOp::LineTo(px, panel.bottom() + len));
        }
        if !x_ops.is_empty() {
            paths.push(Primitive::Path {
                ops: x_ops,
                stroke: Some(stroke.clone()),
                fill: None,
            });
        }

        let mut y_ops = Vec::new();
        for value in &prepared.y_minor {
            let Some(py) = prepared.y.forward(*value) else {
                continue;
            };
            y_ops.push(PathOp::MoveTo(panel.x - len, py));
            y_ops.push(PathOp::LineTo(panel.x, py));
        }
        if !y_ops.is_empty() {
            paths.push(Primitive::Path {
                ops: y_ops,
                stroke: Some(stroke),
                fill: None,
            });
        }

        paths
    }
}
