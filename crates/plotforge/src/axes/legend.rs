//! Legend entries, layout, placement and drawing for one axes.

use crate::canvas::{Anchor, Primitive, Rect, Scene, StrokeStyle};
use crate::color::Color;
use crate::mark::{LayerKind, Marker};
use crate::marker::push_marker;
use crate::theme::Theme;

use super::marks::resolve_color;
use super::placement;
use super::ticks::{text_primitive, text_width};
use super::{Axes, Prepared};

const GAP: f64 = 8.0;

/// Corner used to place the legend.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LegendPos {
    /// Place the box where it covers the least ink.
    ///
    /// The solver first tries the ten matplotlib positions (upper right,
    /// upper left, lower left, lower right, right, center left, center right,
    /// lower center, upper center, center) in that order and takes the first
    /// with no ink under it. If every one covers a mark, it scans every fit
    /// position in the panel and takes the rectangle with the least ink,
    /// preferring the highest and then the right-most one.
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

/// A measured legend, including the columns needed to fit the panel.
#[derive(Clone, Debug)]
struct LegendLayout {
    entries: Vec<LegendEntry>,
    columns: usize,
    rows: usize,
    width: f64,
    height: f64,
    column_width: f64,
    line_height: f64,
    font_size: f64,
}

/// A placed legend.
#[derive(Clone, Debug)]
pub(crate) struct LegendBox {
    pub rect: Rect,
    pub entries: Vec<LegendEntry>,
    pub rows: usize,
    pub column_width: f64,
    pub line_height: f64,
    pub font_size: f64,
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

    /// Entries plus the width of one column and one row.
    fn measured(&self, theme: &Theme) -> Option<(Vec<LegendEntry>, f64, f64)> {
        let entries = self.legend_entries(theme);
        if entries.is_empty() {
            return None;
        }
        let text_w = entries
            .iter()
            .map(|entry| text_width(&entry.label, theme.face, theme.legend_size))
            .fold(0.0_f64, f64::max);
        Some((entries, text_w + 26.0, theme.legend_size * 1.55))
    }

    /// Natural single-column size, for layouts that reserve a side column.
    pub(super) fn legend_size(&self, theme: &Theme) -> Option<(f64, f64)> {
        let (entries, column_width, line_height) = self.measured(theme)?;
        Some((column_width, line_height * entries.len() as f64 + 6.0))
    }

    /// Fit the legend to the panel, shrinking type before dropping rows.
    ///
    /// The panel is at least `MIN_PANEL` wide, so the normal cases fit at full
    /// size. Many labels in a short panel need columns; if a long label caps
    /// the column count before the height fits, the type steps down by 10 %
    /// until both bounds hold. At the smallest size (50 %) rows that still do
    /// not fit are not drawn; the crate docs list that limit.
    #[allow(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss
    )]
    fn layout(&self, theme: &Theme, max_width: f64, max_height: f64) -> Option<LegendLayout> {
        let entries = self.legend_entries(theme);
        if entries.is_empty() {
            return None;
        }
        let count = entries.len();
        let mut smallest = None;
        for step in 0..=5u8 {
            let scale = 1.0 - f64::from(step) * 0.1;
            let font_size = (theme.legend_size * scale).max(3.0);
            let line_height = theme.legend_size * 1.55 * scale;
            let text_w = entries
                .iter()
                .map(|entry| text_width(&entry.label, theme.face, font_size))
                .fold(0.0_f64, f64::max);
            let column_width = text_w + 26.0;
            let fit_height = (max_height - 6.0).max(line_height);
            let max_rows = ((fit_height / line_height).floor() as usize).max(1);
            let mut columns = count.div_ceil(max_rows);
            let fit_columns = (((max_width + GAP) / (column_width + GAP)).floor() as usize).max(1);
            columns = columns.min(fit_columns).max(1);
            let mut width = columns as f64 * column_width + (columns - 1) as f64 * GAP;
            if width > max_width {
                columns = 1;
                width = max_width.max(20.0);
            }
            let rows = count.div_ceil(columns);
            let layout = LegendLayout {
                entries: entries.clone(),
                columns,
                rows,
                width,
                height: rows as f64 * line_height + 6.0,
                column_width,
                line_height,
                font_size,
            };
            if width <= max_width + 1e-9 && layout.height <= max_height + 1e-9 {
                return Some(layout);
            }
            smallest = Some(layout);
        }
        // The label is wider than the panel even at 50 % type, or there are so
        // many rows that 50 % type still overflows: keep only the rows that fit.
        let mut layout = smallest?;
        let fit_rows = (((max_height - 6.0).max(layout.line_height) / layout.line_height).floor()
            as usize)
            .max(1);
        if layout.rows > fit_rows {
            layout.rows = fit_rows;
            layout
                .entries
                .truncate(fit_rows.saturating_mul(layout.columns));
            layout.height = layout.rows as f64 * layout.line_height + 6.0;
        }
        layout.width = layout.width.min(max_width.max(20.0));
        layout.height = layout.height.min(max_height.max(6.0));
        Some(layout)
    }

    /// A legend in an explicit rectangle, used by the polar side column.
    pub(super) fn placed_legend(&self, theme: &Theme, rect: Rect) -> Option<LegendBox> {
        let layout = self.layout(theme, rect.w, rect.h)?;
        Some(LegendBox {
            rect,
            entries: layout.entries,
            rows: layout.rows,
            column_width: layout.column_width,
            line_height: layout.line_height,
            font_size: layout.font_size,
        })
    }

    pub(super) fn place_legend(
        &self,
        panel: &Rect,
        theme: &Theme,
        marks: &[Primitive],
    ) -> Option<LegendBox> {
        let layout = self.layout(
            theme,
            panel.w - 2.0 * placement::MARGIN,
            panel.h - 2.0 * placement::MARGIN,
        )?;
        let rect = if self.legend_pos == LegendPos::Best {
            placement::solve(*panel, layout.width, layout.height, marks)
        } else {
            let x = match self.legend_pos {
                LegendPos::UpperLeft | LegendPos::LowerLeft => panel.x + placement::MARGIN,
                _ => panel.right() - layout.width - placement::MARGIN,
            };
            let y = match self.legend_pos {
                LegendPos::UpperLeft | LegendPos::UpperRight => panel.y + placement::MARGIN,
                _ => panel.bottom() - layout.height - placement::MARGIN,
            };
            Rect::new(
                x.max(panel.x + placement::MARGIN),
                y.max(panel.y + placement::MARGIN),
                layout.width,
                layout.height,
            )
        };
        Some(LegendBox {
            rect,
            entries: layout.entries,
            rows: layout.rows,
            column_width: layout.column_width,
            line_height: layout.line_height,
            font_size: layout.font_size,
        })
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
        let rows = legend.rows.max(1);
        for (index, entry) in legend.entries.iter().enumerate() {
            let column = index / rows;
            let row = index % rows;
            let y = legend.rect.y + 3.0 + legend.line_height * (row as f64 + 0.5);
            let x0 =
                legend.rect.x + placement::MARGIN + column as f64 * (legend.column_width + GAP);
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
                y + legend.font_size * 0.35,
                &entry.label,
                legend.font_size,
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

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    fn fixture() -> Value {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/golden/legend_reference.json");
        let text = std::fs::read_to_string(path).expect("legend fixture");
        serde_json::from_str(&text).expect("legend JSON")
    }

    fn numbers(value: &Value) -> Vec<f64> {
        value
            .as_array()
            .expect("array")
            .iter()
            .map(|item| item.as_f64().expect("number"))
            .collect()
    }

    fn axes_for(series: &Value) -> Axes {
        let mut axes = Axes::new();
        for line in series.as_array().expect("series") {
            axes.line(&numbers(&line["x"]), &numbers(&line["y"]))
                .label(line["label"].as_str().expect("label"));
        }
        axes
    }

    fn cell() -> Rect {
        Rect::new(0.0, 0.0, 345.6, 259.2)
    }

    fn anchor_of(rect: Rect, panel: Rect) -> &'static str {
        let fx = (rect.center_x() - panel.x) / panel.w;
        let fy = (rect.center_y() - panel.y) / panel.h;
        let column = if fx < 0.4 {
            0
        } else if fx > 0.6 {
            2
        } else {
            1
        };
        let row = if fy < 0.4 {
            0
        } else if fy > 0.6 {
            2
        } else {
            1
        };
        [
            ["upper left", "upper center", "upper right"],
            ["center left", "center", "center right"],
            ["lower left", "lower center", "lower right"],
        ][row][column]
    }

    fn segment_hits(rect: Rect, from: (f64, f64), to: (f64, f64)) -> bool {
        (0..=16).any(|step| {
            let t = f64::from(step) / 16.0;
            let x = from.0 + (to.0 - from.0) * t;
            let y = from.1 + (to.1 - from.1) * t;
            rect.contains(x, y)
        })
    }

    fn case_hits(case: &Value, prepared: &Prepared, rect: Rect) -> bool {
        for line in case["series"].as_array().expect("series") {
            let xs = numbers(&line["x"]);
            let ys = numbers(&line["y"]);
            let points: Vec<(f64, f64)> = xs
                .iter()
                .zip(&ys)
                .filter_map(|(x, y)| Some((prepared.x.forward(*x)?, prepared.y.forward(*y)?)))
                .collect();
            if points.iter().any(|point| rect.contains(point.0, point.1)) {
                return true;
            }
            if points
                .windows(2)
                .any(|pair| segment_hits(rect, pair[0], pair[1]))
            {
                return true;
            }
        }
        false
    }

    #[test]
    fn matplotlib_anchor_cases_match() {
        let reference = fixture();
        for case in reference["anchor_cases"].as_array().expect("cases") {
            let axes = axes_for(&case["series"]);
            let prepared = axes.prepare(cell(), &Theme::paper()).expect("layout");
            let legend = prepared.legend.expect("legend");
            let actual = anchor_of(legend.rect, prepared.panel);
            assert_eq!(
                actual,
                case["anchor"].as_str().expect("anchor"),
                "{} at {:?} in {:?}",
                case["name"],
                legend.rect,
                prepared.panel
            );
        }
        let case = &reference["frame_case"];
        let axes = axes_for(&case["series"]);
        let prepared = axes.prepare(cell(), &Theme::paper()).expect("layout");
        let legend = prepared.legend.expect("legend");
        assert_eq!(
            anchor_of(legend.rect, prepared.panel),
            case["matplotlib_anchor"].as_str().expect("anchor")
        );
    }

    #[test]
    fn solver_finds_a_pocket_that_no_anchor_uses() {
        let reference = fixture();
        let case = &reference["pocket_case"];
        let axes = axes_for(&case["series"]);
        let prepared = axes.prepare(cell(), &Theme::paper()).expect("layout");
        let legend = prepared.legend.as_ref().expect("legend");
        assert!(legend.rect.center_x() > prepared.panel.center_x());
        assert!(legend.rect.center_y() < prepared.panel.center_y());
        assert!(legend.rect.x >= prepared.panel.x);
        assert!(legend.rect.right() <= prepared.panel.right());
        assert!(legend.rect.y >= prepared.panel.y);
        assert!(legend.rect.bottom() <= prepared.panel.bottom());
        assert!(!case_hits(case, &prepared, legend.rect));
        let anchors = placement::anchor_rects(prepared.panel, legend.rect.w, legend.rect.h);
        assert_eq!(anchors.len(), 10);
        for anchor in &anchors {
            assert!(
                case_hits(case, &prepared, *anchor),
                "an anchor is clean, so the dense scan was not needed"
            );
            assert!(
                (anchor.x - legend.rect.x).abs() > 0.5 || (anchor.y - legend.rect.y).abs() > 0.5,
                "the solver picked an anchor"
            );
        }
        assert_ne!(case["matplotlib_anchor"].as_str(), Some("center"));
    }

    #[test]
    fn filled_marks_keep_the_legend_out_of_a_band() {
        let mut axes = Axes::new();
        axes.ribbon(&[0.0, 1.0, 2.0], &[8.0, 8.0, 8.0], &[9.0, 9.0, 9.0])
            .label("band");
        axes.line(&[0.0, 1.0, 2.0], &[0.0, 1.0, 0.0]).label("line");
        let prepared = axes.prepare(cell(), &Theme::paper()).expect("layout");
        let legend = prepared.legend.expect("legend");
        let band_bottom = prepared.y.forward(7.5).expect("device y");
        assert!(
            legend.rect.y > band_bottom,
            "a filled band did not count as ink"
        );
    }

    #[test]
    fn filled_bars_keep_the_legend_off_the_tallest_bar() {
        let labels: Vec<String> = ["north", "south", "east", "west"]
            .iter()
            .map(|label| (*label).to_string())
            .collect();
        let mut axes = Axes::new();
        axes.bar(&labels, &[12.0, 18.0, 9.0, 14.0]).label("2025");
        axes.bar(&labels, &[15.0, 16.0, 13.0, 19.0]).label("2026");
        axes.set_title("Grouped bars")
            .set_ylabel("revenue (M$\\$$)");
        let prepared = axes
            .prepare(Rect::new(0.0, 0.0, 331.2, 216.0), &Theme::paper())
            .expect("layout");
        let legend = prepared.legend.expect("legend");
        // The two grouped bar layers use slot 0.2 of the 0.8-wide category.
        for (layer, values) in [
            (0usize, [12.0, 18.0, 9.0, 14.0]),
            (1usize, [15.0, 16.0, 13.0, 19.0]),
        ] {
            for (index, value) in values.iter().enumerate() {
                let left = index as f64 - 0.4 + 0.2 * layer as f64;
                let (Some(x0), Some(x1), Some(y0), Some(y1)) = (
                    prepared.x.forward(left),
                    prepared.x.forward(left + 0.2),
                    prepared.y.forward(0.0),
                    prepared.y.forward(*value),
                ) else {
                    continue;
                };
                let bar = Rect::new(x0, y0.min(y1), (x1 - x0).abs(), (y1 - y0).abs());
                assert!(
                    legend.rect.intersection(&bar).area() <= 1e-9,
                    "legend overlaps a bar in {}",
                    labels[index]
                );
            }
        }
    }

    #[test]
    fn a_hundred_entries_shrink_to_fit_the_panel() {
        let mut axes = Axes::new();
        for index in 0..100u8 {
            let y = f64::from(index);
            axes.line(&[0.0, 1.0], &[y, y + 1.0])
                .label(format!("s{index}"));
        }
        let prepared = axes
            .prepare(Rect::new(0.0, 0.0, 200.0, 220.0), &Theme::paper())
            .expect("layout");
        let legend = prepared.legend.expect("legend");
        assert_eq!(legend.entries.len(), 100);
        assert!(legend.rect.x >= prepared.panel.x - 1e-9);
        assert!(legend.rect.right() <= prepared.panel.right() + 1e-9);
        assert!(legend.rect.y >= prepared.panel.y - 1e-9);
        assert!(legend.rect.bottom() <= prepared.panel.bottom() + 1e-9);
        let last_row = legend.rect.y + 3.0 + legend.line_height * (legend.rows as f64 - 0.5);
        assert!(last_row <= legend.rect.bottom() + 1e-9);
    }

    #[test]
    fn tall_legends_wrap_into_columns_and_stay_inside() {
        let mut axes = Axes::new();
        let x: Vec<f64> = (0..24).map(f64::from).collect();
        for index in 0..24u8 {
            let y: Vec<f64> = x
                .iter()
                .map(|value| value.sin() + f64::from(index))
                .collect();
            axes.line(&x, &y).label(format!("s{index}"));
        }
        let prepared = axes
            .prepare(Rect::new(0.0, 0.0, 400.0, 220.0), &Theme::paper())
            .expect("layout");
        let legend = prepared.legend.expect("legend");
        assert_eq!(legend.entries.len(), 24);
        assert!(legend.rows < 24, "legend did not wrap");
        assert!(legend.rect.x >= prepared.panel.x - 1e-9);
        assert!(legend.rect.right() <= prepared.panel.right() + 1e-9);
        assert!(legend.rect.y >= prepared.panel.y - 1e-9);
        assert!(legend.rect.bottom() <= prepared.panel.bottom() + 1e-9);
        assert!(legend.rect.h <= prepared.panel.h + 1e-9);
    }

    #[test]
    fn empty_data_keeps_the_preferred_corner() {
        let mut axes = Axes::new();
        axes.line(&[], &[]).label("empty");
        let prepared = axes.prepare(cell(), &Theme::paper()).expect("layout");
        let legend = prepared.legend.expect("legend");
        assert!(legend.rect.center_x() > prepared.panel.center_x());
        assert!(legend.rect.center_y() < prepared.panel.center_y());
    }

    #[test]
    fn explicit_corners_are_exact() {
        for position in [
            LegendPos::UpperLeft,
            LegendPos::UpperRight,
            LegendPos::LowerLeft,
            LegendPos::LowerRight,
        ] {
            let mut axes = Axes::new();
            axes.line(&[0.0, 1.0], &[0.0, 1.0]).label("line");
            axes.legend_pos = position;
            let prepared = axes.prepare(cell(), &Theme::paper()).expect("layout");
            let legend = prepared.legend.expect("legend");
            let left = matches!(position, LegendPos::UpperLeft | LegendPos::LowerLeft);
            let top = matches!(position, LegendPos::UpperLeft | LegendPos::UpperRight);
            let x = if left {
                prepared.panel.x + 4.0
            } else {
                prepared.panel.right() - legend.rect.w - 4.0
            };
            let y = if top {
                prepared.panel.y + 4.0
            } else {
                prepared.panel.bottom() - legend.rect.h - 4.0
            };
            assert!((legend.rect.x - x).abs() < 1e-9);
            assert!((legend.rect.y - y).abs() < 1e-9);
        }
    }

    #[test]
    fn placement_is_deterministic() {
        let mut axes = Axes::new();
        let x: Vec<f64> = (0..40).map(|i| f64::from(i) / 10.0).collect();
        let y: Vec<f64> = x.iter().map(|v| v.sin()).collect();
        axes.line(&x, &y).label("wave");
        let first = axes.prepare(cell(), &Theme::paper()).expect("layout");
        let second = axes.prepare(cell(), &Theme::paper()).expect("layout");
        assert_eq!(
            first.legend.expect("legend").rect,
            second.legend.expect("legend").rect
        );
    }

    #[test]
    fn a_large_labelled_line_stays_bounded() {
        let x: Vec<f64> = (0..100_000).map(|i| f64::from(i) / 1000.0).collect();
        let y: Vec<f64> = x.iter().map(|v| v.sin()).collect();
        let mut axes = Axes::new();
        axes.line(&x, &y).label("large");
        let prepared = axes.prepare(cell(), &Theme::paper()).expect("layout");
        let legend = prepared.legend.expect("legend");
        assert!(legend.rect.x >= prepared.panel.x);
        assert!(legend.rect.right() <= prepared.panel.right() + 1e-9);
    }
}
