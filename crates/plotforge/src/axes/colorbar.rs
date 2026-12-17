//! Colour bars: the strip, its ticks and its gradient.
//!
//! A colour-mapped layer can ask for a key with [`crate::Layer::colorbar`].
//! This module owns the strip geometry, the tick and label measurement done
//! before the panel size is fixed, and the device-space drawing. The layer
//! stays the source of truth for the value range, colour map and norm.

use crate::canvas::{Anchor, Primitive, Rect, Scene, StrokeStyle};
use crate::color::{ColorMap, ColorNorm};
use crate::fmt;
use crate::mark::ColorbarOrientation;
use crate::scale::{self, Scale, ScaleKind};
use crate::theme::Theme;

use super::ticks::{TickFormat, text_metrics, text_primitive, tick_text};
use super::{Axes, MIN_PANEL, Prepared, TICK_PAD};

/// Width of the colour-bar strip in points.
const WIDTH: f64 = 9.0;
/// Gap between the panel (or its axis labels) and the colour-bar strip.
const GAP: f64 = 6.0;
/// Gap between the tick labels and the colour-bar label.
const LABEL_GAP: f64 = 6.0;
/// Minimum horizontal gap between adjacent tick labels.
const TICK_GAP: f64 = 4.0;
/// Width in tick-size units budgeted for each horizontal tick label.
const HORIZONTAL_TICK_SPACING: f64 = 3.5;
/// Stacked bands that make the continuous colour ramp.
const BANDS: usize = 128;

/// A rotated label to the right of a vertical colour bar, or a horizontal
/// label below a horizontal colour bar.
#[derive(Debug)]
pub(crate) struct Label {
    pub(crate) text: String,
    pub(crate) x: f64,
    pub(crate) y: f64,
}

/// A colour bar attached to a panel.
#[derive(Debug)]
pub(crate) struct Colorbar {
    pub(crate) bar: Rect,
    pub(crate) scale: Scale,
    pub(crate) ticks: Vec<(f64, String)>,
    pub(crate) cmap: ColorMap,
    pub(crate) label: Option<Label>,
    pub(crate) orientation: ColorbarOrientation,
    pub(crate) tick_ascent: f64,
}

/// The colour-bar values and labels measured before the panel is fixed.
pub(super) struct Plan {
    low: f64,
    high: f64,
    cmap: ColorMap,
    ticks: Vec<(f64, String)>,
    tick_width: f64,
    tick_ascent: f64,
    tick_descent: f64,
    norm: ColorNorm,
    orientation: ColorbarOrientation,
    label: Option<String>,
    label_ascent: f64,
    /// Height of the x-axis decorations between the panel bottom and cell bottom.
    axis_below: f64,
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
            tick_ascent,
            tick_descent,
            norm,
            orientation,
            label,
            label_ascent,
            axis_below,
        } = self;
        let kind = match norm {
            ColorNorm::Linear => ScaleKind::Linear,
            ColorNorm::Log => ScaleKind::Log10,
        };
        let (bar, scale, label) = match orientation {
            ColorbarOrientation::Vertical => {
                let bar = Rect::new(panel.right() + GAP, panel.y, WIDTH, panel.h);
                // The rotated baseline sits one ascent after the label gap, so
                // the glyph body fills the reserved space without touching the
                // ticks.
                let label = label.map(|text| Label {
                    text,
                    x: bar.right()
                        + theme.tick_len
                        + TICK_PAD
                        + tick_width
                        + LABEL_GAP
                        + label_ascent,
                    y: bar.center_y(),
                });
                let scale = Scale::new(kind, (low, high), (bar.bottom(), bar.y));
                (bar, scale, label)
            }
            ColorbarOrientation::Horizontal => {
                let bar = Rect::new(panel.x, panel.bottom() + axis_below + GAP, panel.w, WIDTH);
                let label = label.map(|text| Label {
                    text,
                    x: bar.center_x(),
                    y: bar.bottom()
                        + theme.tick_len
                        + TICK_PAD
                        + tick_ascent
                        + tick_descent
                        + LABEL_GAP
                        + label_ascent,
                });
                let scale = Scale::new(kind, (low, high), (bar.x, bar.right()));
                (bar, scale, label)
            }
        };
        Colorbar {
            bar,
            scale,
            ticks,
            cmap,
            label,
            orientation,
            tick_ascent,
        }
    }
}

struct Source {
    low: f64,
    high: f64,
    cmap: ColorMap,
    norm: ColorNorm,
    label: Option<String>,
    orientation: ColorbarOrientation,
}

/// The first flagged colour-mapped layer and the range it paints with.
fn source(axes: &Axes, theme: &Theme) -> Option<Source> {
    let has_geo = axes.geo.is_some();
    let layer = axes
        .layers
        .iter()
        .find(|layer| layer.colorbar_active(has_geo))?;
    let cmap = layer.color_map(theme)?;
    let (low, high) = layer.color_range()?;
    Some(Source {
        low,
        high,
        cmap,
        norm: layer.color_norm,
        label: layer.colorbar_label.clone(),
        orientation: layer.colorbar_orientation,
    })
}

struct Candidate {
    value: f64,
    label: String,
    width: f64,
    ascent: f64,
    descent: f64,
}

fn candidate(value: f64, label: String, theme: &Theme) -> Candidate {
    let (width, ascent, descent) = text_metrics(&label, theme.face, theme.tick_size);
    Candidate {
        value,
        label,
        width,
        ascent,
        descent,
    }
}

fn horizontal_fits(
    candidates: &[Candidate],
    low: f64,
    high: f64,
    norm: ColorNorm,
    width: f64,
) -> bool {
    let mut previous_right = f64::NEG_INFINITY;
    for item in candidates {
        let Some(t) = norm.normalize(item.value, low, high) else {
            continue;
        };
        let x = width * t;
        let left = x - item.width * 0.5;
        let right = x + item.width * 0.5;
        if left < previous_right + TICK_GAP {
            return false;
        }
        previous_right = right;
    }
    true
}

fn prune_horizontal(
    candidates: Vec<Candidate>,
    low: f64,
    high: f64,
    norm: ColorNorm,
    width: f64,
) -> Vec<Candidate> {
    let mut kept = Vec::new();
    let mut previous_right = f64::NEG_INFINITY;
    for item in candidates {
        let Some(t) = norm.normalize(item.value, low, high) else {
            continue;
        };
        let x = width * t;
        let left = x - item.width * 0.5;
        if left >= previous_right + TICK_GAP {
            previous_right = x + item.width * 0.5;
            kept.push(item);
        }
    }
    kept
}

fn horizontal_tick_target(width: f64, theme: &Theme) -> usize {
    ((width / (theme.tick_size * HORIZONTAL_TICK_SPACING)).floor() as usize).clamp(2, 8)
}

fn horizontal_linear_ticks(low: f64, high: f64, width: f64, theme: &Theme) -> Vec<Candidate> {
    let target = horizontal_tick_target(width, theme);
    let mut budget = target;
    loop {
        let ticks = scale::nice_ticks(low, high, budget);
        let candidates: Vec<Candidate> = ticks
            .values
            .iter()
            .copied()
            .filter(|value| *value >= low - 1e-12 && *value <= high + 1e-12)
            .map(|value| {
                let label = tick_text(value, ticks.step, TickFormat::Auto);
                candidate(value, label, theme)
            })
            .collect();
        let fits = horizontal_fits(&candidates, low, high, ColorNorm::Linear, width);
        if fits || budget <= 2 {
            return if fits {
                candidates
            } else {
                prune_horizontal(candidates, low, high, ColorNorm::Linear, width)
            };
        }
        budget -= 1;
    }
}

fn horizontal_log_ticks(low: f64, high: f64, width: f64, theme: &Theme) -> Vec<Candidate> {
    let (ticks, _) = scale::log_ticks(low, high);
    let visible: Vec<f64> = ticks
        .values
        .into_iter()
        .filter(|value| *value >= low * (1.0 - 1e-9) && *value <= high * (1.0 + 1e-9))
        .collect();
    if visible.is_empty() {
        return Vec::new();
    }
    let target = horizontal_tick_target(width, theme);
    let mut stride = visible.len().div_ceil(target).max(1);
    loop {
        let candidates: Vec<Candidate> = visible
            .iter()
            .copied()
            .step_by(stride)
            .map(|value| candidate(value, fmt::general(value), theme))
            .collect();
        let fits = horizontal_fits(&candidates, low, high, ColorNorm::Log, width);
        if fits || stride >= visible.len() {
            return if fits {
                candidates
            } else {
                prune_horizontal(candidates, low, high, ColorNorm::Log, width)
            };
        }
        stride += 1;
    }
}

/// Measure the strip and shrink the panel when it fits.
///
/// A label that cannot fit is dropped; the bar remains when it fits without the
/// label. Returns the unchanged bounds when there is no bar to draw.
#[allow(clippy::too_many_lines)]
pub(super) fn plan(
    axes: &Axes,
    theme: &Theme,
    left: f64,
    right: f64,
    top: f64,
    bottom: f64,
    cell_bottom: f64,
) -> (f64, f64, Option<Plan>) {
    if bottom - top < MIN_PANEL {
        return (right, bottom, None);
    }
    let Some(source) = source(axes, theme) else {
        return (right, bottom, None);
    };
    let orientation = source.orientation;
    let mut colorbar_ticks = Vec::new();
    let mut tick_width = 0.0_f64;
    let mut tick_ascent = 0.0_f64;
    let mut tick_descent = 0.0_f64;

    match orientation {
        ColorbarOrientation::Vertical => {
            let target = ((bottom - top) / (theme.tick_size * 1.8)).floor() as usize;
            let budget = target.clamp(3, 8);
            match source.norm {
                ColorNorm::Linear => {
                    let ticks = scale::nice_ticks(source.low, source.high, budget);
                    for value in
                        ticks.values.iter().copied().filter(|value| {
                            *value >= source.low - 1e-9 && *value <= source.high + 1e-9
                        })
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
                            *value >= source.low * (1.0 - 1e-9)
                                && *value <= source.high * (1.0 + 1e-9)
                        })
                        .collect();
                    // Thin decades to the same height budget as linear bars; a
                    // wide range would otherwise stack overlapping labels on a
                    // short bar.
                    let stride = visible.len().div_ceil(budget).max(1);
                    for value in visible.into_iter().step_by(stride) {
                        let label = fmt::general(value);
                        let (width, _, _) = text_metrics(&label, theme.face, theme.tick_size);
                        tick_width = tick_width.max(width);
                        colorbar_ticks.push((value, label));
                    }
                }
            }
        }
        ColorbarOrientation::Horizontal => {
            let width = right - left;
            let candidates = match source.norm {
                ColorNorm::Linear => horizontal_linear_ticks(source.low, source.high, width, theme),
                ColorNorm::Log => horizontal_log_ticks(source.low, source.high, width, theme),
            };
            for item in candidates {
                tick_ascent = tick_ascent.max(item.ascent);
                tick_descent = tick_descent.max(item.descent);
                colorbar_ticks.push((item.value, item.label));
            }
        }
    }

    let label = source
        .label
        .as_deref()
        .filter(|text| !text.trim().is_empty());
    let width_limit = match orientation {
        ColorbarOrientation::Vertical => bottom - top,
        ColorbarOrientation::Horizontal => right - left,
    };
    let (label, label_ascent, label_descent) = match label {
        Some(text) => {
            let (width, ascent, descent) = text_metrics(text, theme.face, theme.label_size);
            if width <= width_limit {
                (Some(text), ascent, descent)
            } else {
                (None, 0.0, 0.0)
            }
        }
        None => (None, 0.0, 0.0),
    };
    let axis_below = cell_bottom - bottom;
    match orientation {
        ColorbarOrientation::Vertical => {
            let label_space = if label.is_some() {
                LABEL_GAP + label_ascent + label_descent
            } else {
                0.0
            };
            let bar_space = GAP + WIDTH + theme.tick_len + TICK_PAD + tick_width;
            // Keep the bar if it fits without its optional label; only the
            // label is dropped when its extra width would make the panel too
            // small.
            let label = if label.is_some() && right - left - bar_space - label_space < MIN_PANEL {
                None
            } else {
                label
            };
            let reserved = bar_space + if label.is_some() { label_space } else { 0.0 };
            if right - left - reserved < MIN_PANEL {
                return (right, bottom, None);
            }
            (
                right - reserved,
                bottom,
                Some(Plan {
                    low: source.low,
                    high: source.high,
                    cmap: source.cmap,
                    ticks: colorbar_ticks,
                    tick_width,
                    tick_ascent,
                    tick_descent,
                    norm: source.norm,
                    orientation,
                    label: label.map(str::to_owned),
                    label_ascent: if label.is_some() { label_ascent } else { 0.0 },
                    axis_below,
                }),
            )
        }
        ColorbarOrientation::Horizontal => {
            let tick_height = tick_ascent + tick_descent;
            let bar_space = GAP + WIDTH + theme.tick_len + TICK_PAD + tick_height;
            let label_space = if label.is_some() {
                LABEL_GAP + label_ascent + label_descent
            } else {
                0.0
            };
            let label = if label.is_some() && bottom - top - bar_space - label_space < MIN_PANEL {
                None
            } else {
                label
            };
            let reserved = bar_space + if label.is_some() { label_space } else { 0.0 };
            if bottom - top - reserved < MIN_PANEL {
                return (right, bottom, None);
            }
            (
                right,
                bottom - reserved,
                Some(Plan {
                    low: source.low,
                    high: source.high,
                    cmap: source.cmap,
                    ticks: colorbar_ticks,
                    tick_width,
                    tick_ascent,
                    tick_descent,
                    norm: source.norm,
                    orientation,
                    label: label.map(str::to_owned),
                    label_ascent: if label.is_some() { label_ascent } else { 0.0 },
                    axis_below,
                }),
            )
        }
    }
}

/// Paint the colour strip, its outline and ticks.
pub(super) fn draw(prepared: &Prepared, theme: &Theme, scene: &mut Scene) {
    let Some(colorbar) = &prepared.colorbar else {
        return;
    };
    match colorbar.orientation {
        ColorbarOrientation::Vertical => draw_vertical(colorbar, theme, scene),
        ColorbarOrientation::Horizontal => draw_horizontal(colorbar, theme, scene),
    }
}

fn draw_vertical(colorbar: &Colorbar, theme: &Theme, scene: &mut Scene) {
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

fn draw_horizontal(colorbar: &Colorbar, theme: &Theme, scene: &mut Scene) {
    let band_width = colorbar.bar.w / BANDS as f64;
    let mut bands = Vec::with_capacity(BANDS);
    for index in 0..BANDS {
        let t = (index as f64 + 0.5) / BANDS as f64;
        let x = colorbar.bar.x + index as f64 * band_width;
        bands.push(Primitive::Rect {
            rect: Rect::new(x, colorbar.bar.y, band_width + 0.05, colorbar.bar.h),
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
        let Some(x) = colorbar.scale.forward(*value) else {
            continue;
        };
        scene.push(Primitive::segment(
            (x, colorbar.bar.bottom()),
            (x, colorbar.bar.bottom() + theme.tick_len),
            stroke.clone(),
        ));
        scene.push(text_primitive(
            x,
            colorbar.bar.bottom() + theme.tick_len + TICK_PAD + colorbar.tick_ascent,
            label,
            theme.tick_size,
            theme.face,
            theme.axis_text,
            Anchor::Middle,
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
            0.0,
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> serde_json::Value {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/golden/colorbar_reference.json"
        );
        let text = std::fs::read_to_string(path).expect("read colour-bar reference");
        serde_json::from_str(&text).expect("parse colour-bar reference")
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
            let error = (got - want).abs();
            assert!(
                error <= 1e-12 * want.abs().max(1.0),
                "{label}[{index}]: {got} != {want} (error {error:e})"
            );
        }
    }

    fn check_horizontal_linear_cases(
        reference: &serde_json::Value,
        key: &str,
        theme: &Theme,
    ) -> (usize, usize) {
        let cases = reference[key]
            .as_array()
            .unwrap_or_else(|| panic!("missing {key}"));
        let mut total = 0usize;
        for case in cases {
            let low = case["vmin"].as_f64().expect("vmin");
            let high = case["vmax"].as_f64().expect("vmax");
            let width = case["bar_length_points"].as_f64().expect("bar length");
            let candidates = horizontal_linear_ticks(low, high, width, theme);
            let actual: Vec<f64> = candidates.iter().map(|item| item.value).collect();
            let expected = numbers(&case["ticks"]);
            let label = format!("{key} {low}..{high}");
            assert_same(&label, &actual, &expected);
            let positions: Vec<f64> = candidates
                .iter()
                .map(|item| {
                    ColorNorm::Linear
                        .normalize(item.value, low, high)
                        .expect("tick maps")
                })
                .collect();
            assert_same(
                &format!("{label} positions"),
                &positions,
                &numbers(&case["positions"]),
            );
            total += actual.len();
        }
        (cases.len(), total)
    }

    #[test]
    fn horizontal_ticks_match_matplotlib_reference() {
        let reference = fixture();
        let theme = Theme::paper();
        let (wide_cases, wide_ticks) =
            check_horizontal_linear_cases(&reference, "horizontal_cases", &theme);
        assert!(wide_cases >= 10, "the horizontal reference lost cases");
        assert!(
            wide_ticks >= 60,
            "only {wide_ticks} wide horizontal ticks checked"
        );
        let (narrow_cases, narrow_ticks) =
            check_horizontal_linear_cases(&reference, "narrow_horizontal_cases", &theme);
        assert!(
            narrow_cases >= 10,
            "the narrow horizontal reference lost cases"
        );
        assert!(
            narrow_ticks >= 50,
            "only {narrow_ticks} narrow horizontal ticks checked"
        );
    }

    #[test]
    fn horizontal_log_ticks_match_matplotlib_reference() {
        let reference = fixture();
        let cases = reference["horizontal_log_cases"]
            .as_array()
            .expect("horizontal log cases");
        assert!(cases.len() >= 3, "the horizontal log reference lost cases");
        let theme = Theme::paper();
        let mut total = 0usize;
        for case in cases {
            let low = case["vmin"].as_f64().expect("vmin");
            let high = case["vmax"].as_f64().expect("vmax");
            let width = case["bar_length_points"].as_f64().expect("bar length");
            let candidates = horizontal_log_ticks(low, high, width, &theme);
            let actual: Vec<f64> = candidates.iter().map(|item| item.value).collect();
            let expected = numbers(&case["ticks"]);
            let label = format!("horizontal log ticks {low}..{high}");
            assert_same(&label, &actual, &expected);
            let positions: Vec<f64> = candidates
                .iter()
                .map(|item| {
                    ColorNorm::Log
                        .normalize(item.value, low, high)
                        .expect("log tick maps")
                })
                .collect();
            assert_same(
                &format!("{label} positions"),
                &positions,
                &numbers(&case["positions"]),
            );
            total += actual.len();
        }
        assert!(total >= 12, "only {total} horizontal log ticks checked");
    }

    #[test]
    fn horizontal_ticks_never_overlap_on_narrow_bars() {
        let theme = Theme::paper();
        for (low, high) in [(0.0, 1.0), (-1.0, 1.0), (0.0, 1.0e6), (0.0, 1.0e12)] {
            for width in [80.0, 120.0, 180.0, 280.0] {
                let candidates = horizontal_linear_ticks(low, high, width, &theme);
                assert!(
                    horizontal_fits(&candidates, low, high, ColorNorm::Linear, width),
                    "linear ticks overlap at width {width} for {low}..{high}"
                );
                assert!(
                    candidates.len() >= 2,
                    "too few ticks at width {width} for {low}..{high}"
                );
            }
        }
        for width in [100.0, 180.0, 300.0] {
            let candidates = horizontal_log_ticks(1.0e-8, 1.0e8, width, &theme);
            assert!(
                horizontal_fits(&candidates, 1.0e-8, 1.0e8, ColorNorm::Log, width),
                "log ticks overlap at width {width}"
            );
            assert!(!candidates.is_empty());
            let gaps: Vec<f64> = candidates
                .iter()
                .map(|item| item.value)
                .collect::<Vec<_>>()
                .windows(2)
                .map(|pair| (pair[1] / pair[0]).log10().round())
                .collect();
            assert!(
                gaps.iter().all(|gap| (gap - gaps[0]).abs() < 1e-9),
                "log spacing must stay uniform"
            );
        }
    }
}
