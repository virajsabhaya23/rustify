//! Legend entries, placement and drawing for one axes.

use crate::canvas::{Anchor, Primitive, Rect, Scene, StrokeStyle};
use crate::color::Color;
use crate::mark::{LayerKind, Marker};
use crate::marker::push_marker;
use crate::scale::Scale;
use crate::theme::Theme;

use super::marks::resolve_color;
use super::ticks::{text_primitive, text_width};
use super::{Axes, Prepared};

/// Corner used to place the legend.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LegendPos {
    /// Pick the corner with the fewest data points under it.
    #[default]
    Best,
    /// Top-left inside the panel.
    UpperLeft,
    /// Top-right inside the panel.
    UpperRight,
    /// Bottom-left inside the panel.
    LowerLeft,
    /// Bottom-right inside the panel.
    LowerRight,
}

/// A resolved legend row.
#[derive(Clone, Debug)]
pub(crate) struct LegendEntry {
    pub label: String,
    pub color: Color,
    pub marker: Marker,
    pub is_patch: bool,
}

/// A placed legend.
#[derive(Clone, Debug)]
pub(crate) struct LegendBox {
    pub rect: Rect,
    pub entries: Vec<LegendEntry>,
}

impl Axes {
    fn legend_entries(&self, theme: &Theme) -> Vec<LegendEntry> {
        let mut entries = Vec::new();
        for layer in &self.layers {
            let Some(label) = layer.legend_label() else {
                continue;
            };
            if self.polar && !layer.kind.supports_polar() {
                continue;
            }
            let color = resolve_color(layer, theme);
            let marker = layer.style.marker.unwrap_or(Marker::Circle);
            let is_patch = matches!(
                layer.kind,
                LayerKind::Bar { .. }
                    | LayerKind::Hist { .. }
                    | LayerKind::Hist2d { .. }
                    | LayerKind::HexBin { .. }
                    | LayerKind::Box { .. }
                    | LayerKind::Violin { .. }
                    | LayerKind::Ribbon { .. }
                    | LayerKind::Stream { .. }
                    | LayerKind::Heatmap { .. }
            );
            entries.push(LegendEntry {
                label: label.to_string(),
                color,
                marker,
                is_patch,
            });
        }
        entries
    }

    /// Resolved entries plus their natural box size.
    fn measured_entries(&self, theme: &Theme) -> Option<(Vec<LegendEntry>, f64, f64)> {
        let entries = self.legend_entries(theme);
        if entries.is_empty() {
            return None;
        }
        let line_height = theme.legend_size * 1.55;
        let text_w = entries
            .iter()
            .map(|entry| text_width(&entry.label, theme.face, theme.legend_size))
            .fold(0.0_f64, f64::max);
        let height = line_height * entries.len() as f64 + 6.0;
        Some((entries, text_w + 26.0, height))
    }

    /// Natural legend size, for layouts that reserve a column for it.
    pub(super) fn legend_size(&self, theme: &Theme) -> Option<(f64, f64)> {
        let (_, width, height) = self.measured_entries(theme)?;
        Some((width, height))
    }

    /// A legend in an explicit rectangle, used by the polar side column.
    pub(super) fn placed_legend(&self, theme: &Theme, rect: Rect) -> Option<LegendBox> {
        let (entries, _, _) = self.measured_entries(theme)?;
        Some(LegendBox { rect, entries })
    }

    pub(super) fn place_legend(
        &self,
        panel: &Rect,
        x: &Scale,
        y: &Scale,
        theme: &Theme,
    ) -> Option<LegendBox> {
        let (entries, width, height) = self.measured_entries(theme)?;
        let width = width.min(panel.w - 6.0).max(20.0);
        let height = height.min(panel.h - 6.0);
        let margin = 4.0;
        let corners = [
            (
                LegendPos::UpperRight,
                Rect::new(
                    panel.right() - width - margin,
                    panel.y + margin,
                    width,
                    height,
                ),
            ),
            (
                LegendPos::UpperLeft,
                Rect::new(panel.x + margin, panel.y + margin, width, height),
            ),
            (
                LegendPos::LowerRight,
                Rect::new(
                    panel.right() - width - margin,
                    panel.bottom() - height - margin,
                    width,
                    height,
                ),
            ),
            (
                LegendPos::LowerLeft,
                Rect::new(
                    panel.x + margin,
                    panel.bottom() - height - margin,
                    width,
                    height,
                ),
            ),
        ];
        let rect = if self.legend_pos == LegendPos::Best {
            let mut best = corners[0].1;
            let mut best_density = usize::MAX;
            for (_, candidate) in &corners {
                let density = self.density(*candidate, x, y);
                if density < best_density {
                    best_density = density;
                    best = *candidate;
                }
            }
            best
        } else {
            corners
                .iter()
                .find(|(pos, _)| *pos == self.legend_pos)
                .map_or(corners[0].1, |(_, rect)| *rect)
        };
        Some(LegendBox { rect, entries })
    }

    /// Number of data points that would sit under a legend rectangle.
    fn density(&self, rect: Rect, x: &Scale, y: &Scale) -> usize {
        let mut count = 0usize;
        for layer in &self.layers {
            let (xs, ys): (&[f64], &[f64]) = match &layer.kind {
                LayerKind::Line { x, y }
                | LayerKind::Scatter { x, y }
                | LayerKind::Step { x, y, .. } => (x, y),
                _ => continue,
            };
            let stride = (xs.len() / 400).max(1);
            for index in (0..xs.len()).step_by(stride) {
                let (Some(px), Some(py)) = (x.forward(xs[index]), y.forward(ys[index])) else {
                    continue;
                };
                if rect.contains(px, py) {
                    count += 1;
                }
            }
        }
        count
    }

    pub(super) fn draw_legend(prepared: &Prepared, theme: &Theme, scene: &mut Scene) {
        let Some(legend) = &prepared.legend else {
            return;
        };
        let mut g = Vec::new();
        let background = theme.legend_background.unwrap_or_else(|| {
            if theme.background.luminance() > 0.5 {
                Color::WHITE.with_alpha(0.88)
            } else {
                theme.background.with_alpha(0.88)
            }
        });
        g.push(Primitive::Rect {
            rect: legend.rect,
            fill: Some(background),
            stroke: theme
                .legend_border
                .map(|color| StrokeStyle::new(0.5, color)),
        });
        let line_height = theme.legend_size * 1.55;
        for (index, entry) in legend.entries.iter().enumerate() {
            let y = legend.rect.y + 3.0 + line_height * (index as f64 + 0.5);
            let x0 = legend.rect.x + 4.0;
            if entry.is_patch {
                g.push(Primitive::Rect {
                    rect: Rect::new(x0, y - 3.0, 10.0, 6.0),
                    fill: Some(entry.color),
                    stroke: None,
                });
            } else {
                g.push(Primitive::segment(
                    (x0, y),
                    (x0 + 11.0, y),
                    StrokeStyle::new(theme.line_width, entry.color),
                ));
                if entry.marker != Marker::None {
                    push_marker(&mut g, entry.marker, (x0 + 5.5, y), 2.2, entry.color);
                }
            }
            g.push(text_primitive(
                x0 + 15.0,
                y + theme.legend_size * 0.35,
                &entry.label,
                theme.legend_size,
                theme.face,
                theme.axis_text,
                Anchor::Start,
                0.0,
            ));
        }
        scene.push(Primitive::Group {
            clip: None,
            children: g,
        });
    }
}
