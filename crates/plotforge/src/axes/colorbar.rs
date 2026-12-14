//! Colour bars: the right-hand strip, its ticks and its gradient.
//!
//! A colour-mapped layer can ask for a key with [`crate::Layer::colorbar`].
//! This module owns the strip geometry, the tick measurement done before the
//! panel width is fixed, and the device-space drawing. The layer stays the
//! source of truth for the value range and colour map.

use crate::canvas::{Anchor, Primitive, Rect, Scene, StrokeStyle};
use crate::color::ColorMap;
use crate::scale::{self, Scale, ScaleKind};
use crate::theme::Theme;

use super::ticks::{TickFormat, text_primitive, text_width, tick_text};
use super::{Axes, MIN_PANEL, Prepared, TICK_PAD};

/// Width of the colour-bar strip in points.
const WIDTH: f64 = 9.0;
/// Gap between the panel and the colour-bar strip.
const GAP: f64 = 6.0;
/// Stacked bands that make the continuous colour ramp.
const BANDS: usize = 128;

/// A colour bar attached to the right of a panel.
#[derive(Debug)]
pub(crate) struct Colorbar {
    pub(crate) bar: Rect,
    pub(crate) scale: Scale,
    pub(crate) ticks: Vec<(f64, String)>,
    pub(crate) cmap: ColorMap,
}

/// The colour-bar values and labels measured before the panel width is fixed.
pub(super) struct Plan {
    low: f64,
    high: f64,
    cmap: ColorMap,
    ticks: Vec<(f64, String)>,
}

impl Plan {
    /// Attach the measured plan to the final panel rectangle.
    pub(super) fn build(self, panel: Rect) -> Colorbar {
        let bar = Rect::new(panel.right() + GAP, panel.y, WIDTH, panel.h);
        Colorbar {
            bar,
            scale: Scale::new(
                ScaleKind::Linear,
                (self.low, self.high),
                (bar.bottom(), bar.y),
            ),
            ticks: self.ticks,
            cmap: self.cmap,
        }
    }
}

struct Source {
    low: f64,
    high: f64,
    cmap: ColorMap,
}

/// The first flagged colour-mapped layer and the range it paints with.
fn source(axes: &Axes, theme: &Theme) -> Option<Source> {
    let layer = axes
        .layers
        .iter()
        .find(|layer| layer.colorbar && layer.kind.supports_colorbar())?;
    let cmap = layer.color_map(theme)?;
    let (low, high) = layer.color_range()?;
    if !(low.is_finite() && high.is_finite()) || high - low <= 1e-12 {
        return None;
    }
    Some(Source { low, high, cmap })
}

/// Measure the strip and shrink `right` when it fits.
///
/// Returns the unchanged right edge when the axes has no flagged layer, the
/// range has no width, or the remaining panel would be too small.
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
    let ticks = scale::nice_ticks(source.low, source.high, target.clamp(3, 8));
    let mut colorbar_ticks = Vec::new();
    let mut label_width = 0.0_f64;
    for value in ticks
        .values
        .iter()
        .copied()
        .filter(|value| *value >= source.low - 1e-9 && *value <= source.high + 1e-9)
    {
        let label = tick_text(value, ticks.step, TickFormat::Auto);
        label_width = label_width.max(text_width(&label, theme.face, theme.tick_size));
        colorbar_ticks.push((value, label));
    }
    let reserved = GAP + WIDTH + theme.tick_len + TICK_PAD + label_width;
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
}
