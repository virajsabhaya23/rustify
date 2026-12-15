//! Colour bars: the right-hand strip, its ticks and its gradient.
//!
//! A colour-mapped layer can ask for a key with [`crate::Layer::colorbar`].
//! This module owns the strip geometry, the tick and label measurement done
//! before the panel width is fixed, and the device-space drawing. The layer
//! stays the source of truth for the value range and colour map.

use crate::canvas::{Anchor, Primitive, Rect, Scene, StrokeStyle};
use crate::color::{ColorMap, ColorNorm};
use crate::fmt;
use crate::scale::{self, Scale, ScaleKind};
use crate::theme::Theme;

use super::ticks::{TickFormat, text_metrics, text_primitive, tick_text};
use super::{Axes, MIN_PANEL, Prepared, TICK_PAD};

/// Width of the colour-bar strip in points.
const WIDTH: f64 = 9.0;
/// Gap between the panel and the colour-bar strip.
const GAP: f64 = 6.0;
/// Gap between the tick labels and the colour-bar label.
const LABEL_GAP: f64 = 6.0;
/// Stacked bands that make the continuous colour ramp.
const BANDS: usize = 128;

/// A rotated label to the right of the colour-bar tick labels.
#[derive(Debug)]
pub(crate) struct Label {
    pub(crate) text: String,
    pub(crate) x: f64,
    pub(crate) y: f64,
}

/// A colour bar attached to the right of a panel.
#[derive(Debug)]
pub(crate) struct Colorbar {
    pub(crate) bar: Rect,
    pub(crate) scale: Scale,
    pub(crate) ticks: Vec<(f64, String)>,
    pub(crate) cmap: ColorMap,
    pub(crate) label: Option<Label>,
}

/// The colour-bar values and labels measured before the panel width is fixed.
pub(super) struct Plan {
    low: f64,
    high: f64,
    cmap: ColorMap,
    ticks: Vec<(f64, String)>,
    tick_width: f64,
    norm: ColorNorm,
    label: Option<String>,
    label_ascent: f64,
}

impl Plan {
    /// Attach the measured plan to the final panel rectangle.
    pub(super) fn build(self, panel: Rect, theme: &Theme) -> Colorbar {
        let Plan {
            low,
            high,
            cmap,
            ticks,
            tick_width,
            norm,
            label,
            label_ascent,
        } = self;
        let bar = Rect::new(panel.right() + GAP, panel.y, WIDTH, panel.h);
        // The rotated baseline sits one ascent after the label gap, so the
        // glyph body fills the reserved space without touching the ticks.
        let label = label.map(|text| Label {
            text,
            x: bar.right() + theme.tick_len + TICK_PAD + tick_width + LABEL_GAP + label_ascent,
            y: bar.center_y(),
        });
        let kind = match norm {
            ColorNorm::Linear => ScaleKind::Linear,
            ColorNorm::Log => ScaleKind::Log10,
        };
        Colorbar {
            bar,
            scale: Scale::new(kind, (low, high), (bar.bottom(), bar.y)),
            ticks,
            cmap,
            label,
        }
    }
}

struct Source {
    low: f64,
    high: f64,
    cmap: ColorMap,
    norm: ColorNorm,
    label: Option<String>,
}

/// The first flagged colour-mapped layer and the range it paints with.
fn source(axes: &Axes, theme: &Theme) -> Option<Source> {
    let layer = axes.layers.iter().find(|layer| layer.colorbar_active())?;
    let cmap = layer.color_map(theme)?;
    let (low, high) = layer.color_range()?;
    if !(low.is_finite() && high.is_finite()) || high - low <= 1e-12 {
        return None;
    }
    Some(Source {
        low,
        high,
        cmap,
        norm: layer.color_norm,
        label: layer.colorbar_label.clone(),
    })
}

/// Measure the strip and shrink `right` when it fits.
///
/// A label that cannot fit is dropped; the bar remains when it fits without the
/// label. Returns the unchanged right edge when there is no bar to draw.
pub(super) fn plan(
    axes: &Axes,
    theme: &Theme,
    left: f64,
    right: f64,
    top: f64,
    bottom: f64,
) -> (f64, Option<Plan>) {
    if bottom - top < MIN_PANEL {
        return (right, None);
    }
    let Some(source) = source(axes, theme) else {
        return (right, None);
    };
    let target = ((bottom - top) / (theme.tick_size * 1.8)).floor() as usize;
    let budget = target.clamp(3, 8);
    let mut colorbar_ticks = Vec::new();
    let mut tick_width = 0.0_f64;
    match source.norm {
        ColorNorm::Linear => {
            let ticks = scale::nice_ticks(source.low, source.high, budget);
            for value in ticks
                .values
                .iter()
                .copied()
                .filter(|value| *value >= source.low - 1e-9 && *value <= source.high + 1e-9)
            {
                let label = tick_text(value, ticks.step, TickFormat::Auto);
                let (width, _, _) = text_metrics(&label, theme.face, theme.tick_size);
                tick_width = tick_width.max(width);
                colorbar_ticks.push((value, label));
            }
        }
        ColorNorm::Log => {
            let (ticks, _) = scale::log_ticks(source.low, source.high);
            let visible: Vec<f64> = ticks
                .values
                .iter()
                .copied()
                .filter(|value| {
                    *value >= source.low * (1.0 - 1e-9) && *value <= source.high * (1.0 + 1e-9)
                })
                .collect();
            // Thin decades to the same height budget as linear bars; a wide
            // range would otherwise stack overlapping labels on a short bar.
            let stride = visible.len().div_ceil(budget).max(1);
            for value in visible.into_iter().step_by(stride) {
                let label = fmt::general(value);
                let (width, _, _) = text_metrics(&label, theme.face, theme.tick_size);
                tick_width = tick_width.max(width);
                colorbar_ticks.push((value, label));
            }
        }
    }
    let label = source
        .label
        .as_deref()
        .filter(|text| !text.trim().is_empty());
    let (label, label_ascent, label_descent) = match label {
        Some(text) => {
            let (width, ascent, descent) = text_metrics(text, theme.face, theme.label_size);
            if width <= bottom - top {
                (Some(text), ascent, descent)
            } else {
                (None, 0.0, 0.0)
            }
        }
        None => (None, 0.0, 0.0),
    };
    let label_space = if label.is_some() {
        LABEL_GAP + label_ascent + label_descent
    } else {
        0.0
    };
    let bar_space = GAP + WIDTH + theme.tick_len + TICK_PAD + tick_width;
    // Keep the bar if it fits without its optional label; only the label is
    // dropped when its extra width would make the panel too small.
    let label = if label.is_some() && right - left - bar_space - label_space < MIN_PANEL {
        None
    } else {
        label
    };
    let reserved = bar_space + if label.is_some() { label_space } else { 0.0 };
    if right - left - reserved < MIN_PANEL {
        return (right, None);
    }
    (
        right - reserved,
        Some(Plan {
            low: source.low,
            high: source.high,
            cmap: source.cmap,
            ticks: colorbar_ticks,
            tick_width,
            norm: source.norm,
            label: label.map(str::to_owned),
            label_ascent,
        }),
    )
}

/// Paint the colour strip, its outline and right-hand ticks.
pub(super) fn draw(prepared: &Prepared, theme: &Theme, scene: &mut Scene) {
    let Some(colorbar) = &prepared.colorbar else {
        return;
    };
    let band_height = colorbar.bar.h / BANDS as f64;
    let mut bands = Vec::with_capacity(BANDS);
    for index in 0..BANDS {
        let t = (index as f64 + 0.5) / BANDS as f64;
        let y = colorbar.bar.bottom() - (index + 1) as f64 * band_height;
        bands.push(Primitive::Rect {
            rect: Rect::new(colorbar.bar.x, y, colorbar.bar.w, band_height + 0.05),
            fill: Some(colorbar.cmap.sample(t)),
            stroke: None,
        });
    }
    scene.push(Primitive::Group {
        clip: Some(colorbar.bar),
        children: bands,
    });
    let stroke = StrokeStyle::new(theme.spine_width.max(0.4), theme.axis_line);
    scene.push(Primitive::Rect {
        rect: colorbar.bar,
        fill: None,
        stroke: Some(stroke.clone()),
    });
    for (value, label) in &colorbar.ticks {
        let Some(y) = colorbar.scale.forward(*value) else {
            continue;
        };
        scene.push(Primitive::segment(
            (colorbar.bar.right(), y),
            (colorbar.bar.right() + theme.tick_len, y),
            stroke.clone(),
        ));
        scene.push(text_primitive(
            colorbar.bar.right() + theme.tick_len + TICK_PAD,
            y + theme.tick_size * 0.35,
            label,
            theme.tick_size,
            theme.face,
            theme.axis_text,
            Anchor::Start,
            0.0,
        ));
    }
    if let Some(label) = &colorbar.label {
        scene.push(text_primitive(
            label.x,
            label.y,
            &label.text,
            theme.label_size,
            theme.face,
            theme.axis_text,
            Anchor::Middle,
            -std::f64::consts::FRAC_PI_2,
        ));
    }
}
