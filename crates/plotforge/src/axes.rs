//! Axes: scales, ticks, marks and legends for one panel.
//!
//! An axes owns its data layers and turns them into device-space primitives.
//! Layout runs in two passes so tick labels can claim the space they need:
//!
//! 1. resolve limits from the data (or explicit `set_xlim`), choose ticks,
//!    format and measure them;
//! 2. inset the cell by the measured label widths, build the scales and draw.
//!
//! That is why `set_ylabel("$\\Delta T$ (K)")` never overlaps the tick labels,
//! and why a log axis with `10^-12` ticks still lays out correctly.

use mathtext::{FontFace, LayoutOptions};

use crate::canvas::{Anchor, PathOp, Primitive, Rect, Scene, StrokeStyle};
use crate::color::Color;
use crate::fmt;
use crate::geo::GeoProjection;
use crate::mark::{BarKind, Layer, LayerKind, Marker, StepWhere};
use crate::scale::{self, Scale, ScaleKind, Ticks};
use crate::stats;
use crate::theme::Theme;

const TICK_PAD: f64 = 2.5;
const LABEL_PAD: f64 = 5.0;
const MIN_PANEL: f64 = 24.0;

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

/// One axes panel: data layers plus presentation settings.
#[derive(Clone, Debug)]
pub struct Axes {
    /// Panel title, with `$…$` math allowed.
    pub title: Option<String>,
    /// X axis label.
    pub xlabel: Option<String>,
    /// Y axis label.
    pub ylabel: Option<String>,
    /// Explicit x limits; `None` derives them from the data.
    pub xlim: Option<(f64, f64)>,
    /// Explicit y limits; `None` derives them from the data.
    pub ylim: Option<(f64, f64)>,
    /// X scale family.
    pub xscale: ScaleKind,
    /// Y scale family.
    pub yscale: ScaleKind,
    /// Whether to draw a legend.
    pub show_legend: bool,
    /// Legend corner preference.
    pub legend_pos: LegendPos,
    /// Whether to draw the grid.
    pub show_grid: bool,
    /// X tick label format.
    pub x_format: TickFormat,
    /// Y tick label format.
    pub y_format: TickFormat,
    /// Explicit x tick positions; `None` derives them.
    pub xticks: Option<Vec<f64>>,
    /// Explicit y tick positions; `None` derives them.
    pub yticks: Option<Vec<f64>>,
    /// Optional map projection; when set, geo layers are projected and a
    /// graticule is drawn.
    pub geo: Option<GeoProjection>,
    /// Data aspect ratio (`y units / x units` per point); `None` fills the panel.
    pub aspect: Option<f64>,
    /// Reserved x limits for a shared axis.
    pub(crate) layers: Vec<Layer>,
    pub(crate) next_index: usize,
}

impl Default for Axes {
    fn default() -> Self {
        Self::new()
    }
}

impl Axes {
    /// An empty panel with linear axes, no title and a legend ready to show.
    #[must_use]
    pub fn new() -> Self {
        Self {
            title: None,
            xlabel: None,
            ylabel: None,
            xlim: None,
            ylim: None,
            xscale: ScaleKind::Linear,
            yscale: ScaleKind::Linear,
            show_legend: true,
            legend_pos: LegendPos::Best,
            show_grid: false,
            x_format: TickFormat::Auto,
            y_format: TickFormat::Auto,
            xticks: None,
            yticks: None,
            geo: None,
            aspect: None,
            layers: Vec::new(),
            next_index: 0,
        }
    }

    /// The layers in paint order.
    #[must_use]
    pub fn layers(&self) -> &[Layer] {
        &self.layers
    }

    fn push(&mut self, kind: LayerKind) -> &mut Layer {
        let index = self.next_index;
        self.next_index += 1;
        self.layers.push(Layer::new(kind, index));
        // The vector is non-empty immediately above.
        let last = self.layers.len() - 1;
        &mut self.layers[last]
    }

    /// Add a polyline.
    ///
    /// ```
    /// use plotforge::Figure;
    /// let mut fig = Figure::new(3.0, 2.0);
    /// fig.axes(0).line(&[0.0, 1.0, 2.0], &[0.0, 1.0, 0.5]).width(2.0);
    /// assert!(fig.svg().contains("<path"));
    /// ```
    /// If `x` and `y` differ in length, the shorter length wins: the excess
    /// points are dropped rather than rejected.
    pub fn line(&mut self, x: &[f64], y: &[f64]) -> &mut Layer {
        let n = x.len().min(y.len());
        self.push(LayerKind::Line {
            x: x[..n].to_vec(),
            y: y[..n].to_vec(),
        })
    }

    /// Add a scatter layer.
    /// If `x` and `y` differ in length, the shorter length wins: the excess
    /// points are dropped rather than rejected.
    pub fn scatter(&mut self, x: &[f64], y: &[f64]) -> &mut Layer {
        let n = x.len().min(y.len());
        self.push(LayerKind::Scatter {
            x: x[..n].to_vec(),
            y: y[..n].to_vec(),
        })
    }

    /// Add a step layer.
    pub fn step(&mut self, x: &[f64], y: &[f64], where_: StepWhere) -> &mut Layer {
        let n = x.len().min(y.len());
        self.push(LayerKind::Step {
            x: x[..n].to_vec(),
            y: y[..n].to_vec(),
            where_,
        })
    }

    /// Add a filled band between `lo` and `hi`.
    pub fn ribbon(&mut self, x: &[f64], lo: &[f64], hi: &[f64]) -> &mut Layer {
        let n = x.len().min(lo.len()).min(hi.len());
        self.push(LayerKind::Ribbon {
            x: x[..n].to_vec(),
            lo: lo[..n].to_vec(),
            hi: hi[..n].to_vec(),
        })
    }

    /// Alias for [`Axes::ribbon`], matching the matplotlib name.
    pub fn fill_between(&mut self, x: &[f64], lo: &[f64], hi: &[f64]) -> &mut Layer {
        self.ribbon(x, lo, hi)
    }

    /// Symmetric error bars.
    pub fn errorbar(&mut self, x: &[f64], y: &[f64], yerr: &[f64]) -> &mut Layer {
        let n = x.len().min(y.len());
        let errors: Vec<f64> = (0..n)
            .map(|i| {
                yerr.get(i)
                    .copied()
                    .filter(|e| e.is_finite())
                    .unwrap_or(0.0)
                    .abs()
            })
            .collect();
        self.push(LayerKind::ErrorBar {
            x: x[..n].to_vec(),
            y: y[..n].to_vec(),
            yerr_lo: errors.clone(),
            yerr_hi: errors,
            xerr: Vec::new(),
        })
    }

    /// Asymmetric error bars.
    pub fn errorbar_asym(
        &mut self,
        x: &[f64],
        y: &[f64],
        yerr_lo: &[f64],
        yerr_hi: &[f64],
    ) -> &mut Layer {
        let n = x.len().min(y.len());
        let lo: Vec<f64> = (0..n)
            .map(|i| {
                yerr_lo
                    .get(i)
                    .copied()
                    .filter(|e| e.is_finite())
                    .unwrap_or(0.0)
                    .abs()
            })
            .collect();
        let hi: Vec<f64> = (0..n)
            .map(|i| {
                yerr_hi
                    .get(i)
                    .copied()
                    .filter(|e| e.is_finite())
                    .unwrap_or(0.0)
                    .abs()
            })
            .collect();
        self.push(LayerKind::ErrorBar {
            x: x[..n].to_vec(),
            y: y[..n].to_vec(),
            yerr_lo: lo,
            yerr_hi: hi,
            xerr: Vec::new(),
        })
    }

    /// Add grouped bars.
    pub fn bar(&mut self, labels: &[String], values: &[f64]) -> &mut Layer {
        let n = labels.len().min(values.len());
        self.push(LayerKind::Bar {
            labels: labels[..n].to_vec(),
            values: values[..n].to_vec(),
            kind: BarKind::Grouped,
        })
    }

    /// Add stacked bars; the stack order is layer order.
    pub fn bar_stacked(&mut self, labels: &[String], values: &[f64]) -> &mut Layer {
        let n = labels.len().min(values.len());
        self.push(LayerKind::Bar {
            labels: labels[..n].to_vec(),
            values: values[..n].to_vec(),
            kind: BarKind::Stacked,
        })
    }

    /// Add a histogram; `bins == 0` selects Freedman–Diaconis.
    pub fn hist(&mut self, values: &[f64], bins: usize) -> &mut Layer {
        self.push(LayerKind::Hist {
            values: values.to_vec(),
            bins,
        })
    }

    /// Add box-and-whisker plots, one per `(label, samples)` group.
    pub fn boxplot(&mut self, groups: &[(String, Vec<f64>)]) -> &mut Layer {
        self.push(LayerKind::Box {
            groups: groups.to_vec(),
        })
    }

    /// Add a heatmap grid.
    pub fn heatmap(&mut self, x: &[f64], y: &[f64], z: &[Vec<f64>]) -> &mut Layer {
        self.push(LayerKind::Heatmap {
            x: x.to_vec(),
            y: y.to_vec(),
            z: z.to_vec(),
            vmin: None,
            vmax: None,
            cmap: None,
        })
    }

    /// Add contour lines at explicit levels.
    pub fn contour(&mut self, x: &[f64], y: &[f64], z: &[Vec<f64>], levels: &[f64]) -> &mut Layer {
        self.push(LayerKind::Contour {
            x: x.to_vec(),
            y: y.to_vec(),
            z: z.to_vec(),
            levels: levels.to_vec(),
            cmap: None,
        })
    }

    /// Add a horizontal reference line.
    pub fn hline(&mut self, y: f64) -> &mut Layer {
        self.push(LayerKind::HLine { y })
    }

    /// Add a vertical reference line.
    pub fn vline(&mut self, x: f64) -> &mut Layer {
        self.push(LayerKind::VLine { x })
    }

    /// Add a text annotation at a data position.
    pub fn annotate(&mut self, x: f64, y: f64, text: impl Into<String>) -> &mut Layer {
        self.push(LayerKind::Annotate {
            x,
            y,
            text: text.into(),
            dx: 4.0,
            dy: -4.0,
        })
    }

    /// Add geographic polylines (degrees) for the active projection.
    pub fn geo_line(&mut self, lines: Vec<Vec<geoproj::LonLat>>) -> &mut Layer {
        self.push(LayerKind::GeoLine { lines })
    }

    /// Add geographic points (degrees) for the active projection.
    pub fn geo_scatter(&mut self, points: Vec<geoproj::LonLat>) -> &mut Layer {
        self.push(LayerKind::GeoScatter {
            points,
            values: Vec::new(),
        })
    }

    /// Set the panel title.
    pub fn set_title(&mut self, title: impl Into<String>) -> &mut Self {
        self.title = Some(title.into());
        self
    }

    /// Set the x axis label.
    pub fn set_xlabel(&mut self, label: impl Into<String>) -> &mut Self {
        self.xlabel = Some(label.into());
        self
    }

    /// Set the y axis label.
    pub fn set_ylabel(&mut self, label: impl Into<String>) -> &mut Self {
        self.ylabel = Some(label.into());
        self
    }

    /// Fix the x limits.
    pub fn set_xlim(&mut self, low: f64, high: f64) -> &mut Self {
        if low.is_finite() && high.is_finite() && low < high {
            self.xlim = Some((low, high));
        }
        self
    }

    /// Fix the y limits.
    pub fn set_ylim(&mut self, low: f64, high: f64) -> &mut Self {
        if low.is_finite() && high.is_finite() && low < high {
            self.ylim = Some((low, high));
        }
        self
    }

    /// Set the x scale.
    pub fn set_xscale(&mut self, kind: ScaleKind) -> &mut Self {
        self.xscale = kind;
        self
    }

    /// Set the y scale.
    pub fn set_yscale(&mut self, kind: ScaleKind) -> &mut Self {
        self.yscale = kind;
        self
    }

    /// Show or hide the legend.
    pub fn legend(&mut self, on: bool) -> &mut Self {
        self.show_legend = on;
        self
    }

    /// Show or hide the grid.
    pub fn grid(&mut self, on: bool) -> &mut Self {
        self.show_grid = on;
        self
    }

    /// Set explicit x ticks.
    pub fn set_xticks(&mut self, values: Vec<f64>) -> &mut Self {
        self.xticks = Some(values);
        self
    }

    /// Set explicit y ticks.
    pub fn set_yticks(&mut self, values: Vec<f64>) -> &mut Self {
        self.yticks = Some(values);
        self
    }

    /// Use a map projection for this panel.
    pub fn geo(&mut self, projection: GeoProjection) -> &mut Self {
        self.geo = Some(projection);
        self
    }
}

/// Whether the grid is on. Stored separately from [`Axes::show_grid`] to keep
/// the public struct small in the docs.
impl Axes {
    /// Resolved x limits, including projection bounds.
    #[must_use]
    pub fn resolved_xlim(&self) -> Option<(f64, f64)> {
        self.xlim.or_else(|| {
            let (x0, x1, _, _) = self.geo.as_ref()?.bounds();
            Some((x0, x1))
        })
    }

    /// Resolved y limits, including projection bounds.
    #[must_use]
    pub fn resolved_ylim(&self) -> Option<(f64, f64)> {
        self.ylim.or_else(|| {
            let (_, _, y0, y1) = self.geo.as_ref()?.bounds();
            Some((y0, y1))
        })
    }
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

/// Everything needed to paint one axes.
#[derive(Clone, Debug)]
pub(crate) struct Prepared {
    pub panel: Rect,
    pub x: Scale,
    pub y: Scale,
    pub x_positions: Vec<f64>,
    pub y_positions: Vec<f64>,
    pub x_labels: Vec<String>,
    pub y_labels: Vec<String>,
    pub legend: Option<LegendBox>,
}

fn tick_text(value: f64, step: f64, format: TickFormat) -> String {
    match format {
        TickFormat::Auto => fmt::tick(value, step),
        TickFormat::Si => fmt::si(value),
        TickFormat::Percent => fmt::percent(value, 0),
        TickFormat::Scientific => fmt::scientific(value),
        TickFormat::Fixed(decimals) => fmt::num_prec(value, decimals),
    }
}

fn text_width(text: &str, face: FontFace, size: f64) -> f64 {
    mathtext::render_mixed(
        text,
        &LayoutOptions {
            font_size: size,
            face,
            display: false,
        },
    )
    .width
}

fn text_primitive(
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
    fn data_bounds(&self) -> Option<(f64, f64, f64, f64)> {
        let mut acc: Option<(f64, f64, f64, f64)> = None;
        for layer in &self.layers {
            let Some((x0, x1, y0, y1)) = layer.bounds() else {
                continue;
            };
            let x0 = if x0.is_finite() { x0 } else { continue };
            let x1 = if x1.is_finite() { x1 } else { continue };
            let y0 = if y0.is_finite() { y0 } else { continue };
            let y1 = if y1.is_finite() { y1 } else { continue };
            acc = Some(match acc {
                Some((ax0, ax1, ay0, ay1)) => (ax0.min(x0), ax1.max(x1), ay0.min(y0), ay1.max(y1)),
                None => (x0, x1, y0, y1),
            });
        }
        acc
    }

    fn pad((low, high): (f64, f64)) -> (f64, f64) {
        if !(low.is_finite() && high.is_finite()) {
            return (0.0, 1.0);
        }
        if (high - low).abs() < 1e-12 {
            let pad = if low.abs() > 1e-9 {
                low.abs() * 0.1
            } else {
                1.0
            };
            return (low - pad, high + pad);
        }
        let pad = (high - low) * 0.05;
        (low - pad, high + pad)
    }

    /// Multiplicative padding for log axes: linear padding would cross zero
    /// and collapse the domain onto `MIN_POSITIVE` (hundreds of decade ticks).
    fn log_pad((low, high): (f64, f64)) -> (f64, f64) {
        let low = if low > 0.0 {
            low
        } else if high > 0.0 {
            high * 1e-3
        } else {
            1.0
        };
        let high = if high > low { high } else { low * 10.0 };
        let low = if low.is_finite() && low > 0.0 {
            low
        } else {
            1.0
        };
        let high = if high.is_finite() && high > low {
            high
        } else {
            low * 10.0
        };
        (low / 1.05, high * 1.05)
    }

    fn log_domain((low, high): (f64, f64)) -> (f64, f64) {
        let low = if low > 0.0 { low } else { f64::MIN_POSITIVE };
        let high = if high > low {
            high
        } else {
            (low * 10.0).max(1.0)
        };
        (low, high)
    }

    /// Resolve limits, ticks, labels and the panel rectangle inside `cell`.
    #[allow(clippy::too_many_lines)]
    pub(crate) fn prepare(&self, cell: Rect, theme: &Theme) -> Option<Prepared> {
        let data = self.data_bounds();
        let explicit_x = self.resolved_xlim();
        let explicit_y = self.resolved_ylim();
        let (dx0, dx1, dy0, dy1) = data.unwrap_or((0.0, 1.0, 0.0, 1.0));
        // Log axes pad multiplicatively *before* any linear padding: a linear
        // 5% pad crosses zero and would collapse the domain onto `MIN_POSITIVE`.
        let mut xlim = explicit_x.unwrap_or_else(|| {
            if self.xscale.is_log() {
                Axes::log_pad((dx0, dx1))
            } else {
                Axes::pad((dx0, dx1))
            }
        });
        let mut ylim = explicit_y.unwrap_or_else(|| {
            if self.yscale.is_log() {
                Axes::log_pad((dy0, dy1))
            } else {
                Axes::pad((dy0, dy1))
            }
        });
        if self.xscale.is_log() {
            xlim = Axes::log_domain(xlim);
        }
        if self.yscale.is_log() {
            ylim = Axes::log_domain(ylim);
        }

        // Ticks, before we know the panel: labels decide how much room they need.
        let (x_ticks, x_minor) = if let Some(values) = &self.xticks {
            (Ticks::explicit(values.clone()), Vec::new())
        } else if self.xscale.is_log() {
            scale::log_ticks(xlim.0, xlim.1)
        } else if self.geo.is_some() {
            (Ticks::default(), Vec::new())
        } else {
            (scale::nice_ticks(xlim.0, xlim.1, 5), Vec::new())
        };
        let (y_ticks, y_minor) = if let Some(values) = &self.yticks {
            (Ticks::explicit(values.clone()), Vec::new())
        } else if self.yscale.is_log() {
            scale::log_ticks(ylim.0, ylim.1)
        } else if self.geo.is_some() {
            (Ticks::default(), Vec::new())
        } else {
            (scale::nice_ticks(ylim.0, ylim.1, 5), Vec::new())
        };

        // Categorical bars and boxes substitute slot indices and their labels.
        let mut x_positions = x_ticks.values.clone();
        let mut x_labels: Vec<String> = x_ticks
            .values
            .iter()
            .map(|v| {
                if self.xscale.is_log() {
                    fmt::general(*v)
                } else {
                    tick_text(*v, x_ticks.step, self.x_format)
                }
            })
            .collect();
        let mut y_positions = y_ticks.values.clone();
        let mut y_labels: Vec<String> = y_ticks
            .values
            .iter()
            .map(|v| {
                if self.yscale.is_log() {
                    fmt::general(*v)
                } else {
                    tick_text(*v, y_ticks.step, self.y_format)
                }
            })
            .collect();

        if self.xticks.is_none() {
            if let Some(labels) = self.categorical_labels() {
                x_positions = (0..labels.len()).map(|i| i as f64).collect();
                x_labels = labels;
            }
        }

        let face = theme.face;
        let y_label_width = y_labels
            .iter()
            .map(|label| text_width(label, face, theme.tick_size))
            .fold(0.0_f64, f64::max);
        let y_axis_label_space = if self.ylabel.is_some() {
            theme.label_size * 1.5
        } else {
            0.0
        };
        let x_label_height = if x_labels.is_empty() {
            0.0
        } else {
            theme.tick_size * 1.25
        };
        let x_axis_label_space = if self.xlabel.is_some() {
            theme.label_size * 1.8
        } else {
            0.0
        };
        let title_space = if self.title.is_some() {
            theme.title_size * 1.7
        } else {
            2.0
        };

        let left =
            cell.x + theme.tick_len + TICK_PAD + y_label_width + y_axis_label_space + LABEL_PAD;
        let bottom = cell.bottom()
            - (theme.tick_len + TICK_PAD + x_label_height + x_axis_label_space + LABEL_PAD);
        let top = cell.y + title_space;
        let right = cell.right() - 6.0;
        if right - left < MIN_PANEL || bottom - top < MIN_PANEL {
            return None;
        }
        let panel = Rect::new(left, top, right - left, bottom - top);

        let x = Scale::new(self.xscale, xlim, (panel.x, panel.right()));
        let y = Scale::new(self.yscale, ylim, (panel.bottom(), panel.y));

        // Drop ticks the panel cannot show (projection bounds can clip them).
        let keep = |positions: &mut Vec<f64>,
                    labels: &mut Vec<String>,
                    scale: &Scale,
                    lo: f64,
                    hi: f64| {
            let mut index = 0;
            positions.retain(|value| {
                let inside = scale
                    .forward(*value)
                    .is_some_and(|p| p >= lo - 1.0 && p <= hi + 1.0);
                if inside {
                    index += 1;
                } else {
                    labels.remove(index);
                }
                inside
            });
        };
        keep(&mut x_positions, &mut x_labels, &x, panel.x, panel.right());
        keep(&mut y_positions, &mut y_labels, &y, panel.y, panel.bottom());

        let legend = if self.show_legend {
            self.place_legend(&panel, &x, &y, theme)
        } else {
            None
        };

        let _ = (x_minor, y_minor);
        Some(Prepared {
            panel,
            x,
            y,
            x_positions,
            y_positions,
            x_labels,
            y_labels,
            legend,
        })
    }

    fn categorical_labels(&self) -> Option<Vec<String>> {
        for layer in &self.layers {
            match &layer.kind {
                LayerKind::Bar { labels, .. } if !labels.is_empty() => {
                    return Some(labels.clone());
                }
                LayerKind::Box { groups } if !groups.is_empty() => {
                    return Some(groups.iter().map(|(label, _)| label.clone()).collect());
                }
                _ => {}
            }
        }
        None
    }

    fn legend_entries(&self, theme: &Theme) -> Vec<LegendEntry> {
        let mut entries = Vec::new();
        for layer in &self.layers {
            let Some(label) = layer.legend_label() else {
                continue;
            };
            let color = resolve_color(layer, theme);
            let marker = layer.style.marker.unwrap_or(Marker::Circle);
            let is_patch = matches!(
                layer.kind,
                LayerKind::Bar { .. }
                    | LayerKind::Hist { .. }
                    | LayerKind::Box { .. }
                    | LayerKind::Ribbon { .. }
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

    fn place_legend(&self, panel: &Rect, x: &Scale, y: &Scale, theme: &Theme) -> Option<LegendBox> {
        let entries = self.legend_entries(theme);
        if entries.is_empty() {
            return None;
        }
        let line_height = theme.legend_size * 1.55;
        let text_w = entries
            .iter()
            .map(|entry| text_width(&entry.label, theme.face, theme.legend_size))
            .fold(0.0_f64, f64::max);
        let width = (text_w + 26.0).min(panel.w - 6.0).max(20.0);
        let height = (line_height * entries.len() as f64 + 6.0).min(panel.h - 6.0);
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

    /// Paint this axes into `scene` using a [`Prepared`] layout.
    pub(crate) fn draw(&self, prepared: &Prepared, scene: &mut Scene, theme: &Theme) {
        let panel = prepared.panel;
        scene.push(Primitive::Rect {
            rect: panel,
            fill: theme.panel,
            stroke: None,
        });

        if self.show_grid {
            if let Some(grid_color) = theme.grid {
                let stroke = StrokeStyle::new(theme.grid_width, grid_color);
                for value in &prepared.x_positions {
                    if let Some(px) = prepared.x.forward(*value) {
                        scene.push(Primitive::segment(
                            (px, panel.y),
                            (px, panel.bottom()),
                            stroke.clone(),
                        ));
                    }
                }
                for value in &prepared.y_positions {
                    if let Some(py) = prepared.y.forward(*value) {
                        scene.push(Primitive::segment(
                            (panel.x, py),
                            (panel.right(), py),
                            stroke.clone(),
                        ));
                    }
                }
            }
        }

        let geo = self.geo.as_ref();
        let grouped: Vec<usize> = self
            .layers
            .iter()
            .enumerate()
            .filter(|(_, layer)| {
                matches!(
                    layer.kind,
                    LayerKind::Bar {
                        kind: BarKind::Grouped,
                        ..
                    }
                )
            })
            .map(|(index, _)| index)
            .collect();
        let mut marks = Vec::new();
        for (index, layer) in self.layers.iter().enumerate() {
            let ordinal = grouped.iter().position(|g| *g == index).unwrap_or(0);
            let bars = BarContext {
                count: grouped.len().max(1),
                ordinal,
            };
            draw_layer(layer, prepared, theme, geo, bars, &mut marks);
        }
        scene.push(Primitive::Group {
            clip: Some(panel),
            children: marks,
        });

        self.draw_geo_graticule(prepared, theme, scene);

        let spine = StrokeStyle::new(theme.spine_width, theme.axis_line);
        if theme.spine_width > 0.0 {
            scene.push(Primitive::segment(
                (panel.x, panel.y),
                (panel.x, panel.bottom()),
                spine.clone(),
            ));
            scene.push(Primitive::segment(
                (panel.x, panel.bottom()),
                (panel.right(), panel.bottom()),
                spine.clone(),
            ));
            if theme.frame {
                scene.push(Primitive::segment(
                    (panel.x, panel.y),
                    (panel.right(), panel.y),
                    spine.clone(),
                ));
                scene.push(Primitive::segment(
                    (panel.right(), panel.y),
                    (panel.right(), panel.bottom()),
                    spine.clone(),
                ));
            }
        }

        self.draw_ticks(prepared, theme, scene);
        Self::draw_legend(prepared, theme, scene);
    }

    fn draw_geo_graticule(&self, prepared: &Prepared, theme: &Theme, scene: &mut Scene) {
        let Some(geo) = &self.geo else {
            return;
        };
        let color = theme.grid.unwrap_or(theme.axis_line.fade(0.4));
        let stroke = StrokeStyle::new(theme.grid_width.max(0.3), color);
        let mut lines = Vec::new();
        for line in geo.graticule() {
            let points: Vec<(f64, f64)> = line
                .into_iter()
                .filter_map(|(x, y)| Some((prepared.x.forward(x)?, prepared.y.forward(y)?)))
                .collect();
            if points.len() >= 2 {
                lines.push(Primitive::polyline(&points, stroke.clone()));
            }
        }
        if !lines.is_empty() {
            scene.push(Primitive::Group {
                clip: Some(prepared.panel),
                children: lines,
            });
        }
    }

    fn draw_ticks(&self, prepared: &Prepared, theme: &Theme, scene: &mut Scene) {
        let panel = prepared.panel;
        let tick_stroke = StrokeStyle::new(theme.spine_width.max(0.4), theme.axis_line);
        let mut g = Vec::new();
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

    fn draw_legend(prepared: &Prepared, theme: &Theme, scene: &mut Scene) {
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

fn resolve_color(layer: &Layer, theme: &Theme) -> Color {
    let base = layer
        .style
        .color
        .unwrap_or_else(|| theme.series_color(layer.index));
    match layer.style.alpha {
        Some(alpha) => base.with_alpha(alpha),
        None => base,
    }
}

/// How a marker is painted when it becomes geometry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MarkerPaint {
    /// Closed subpaths, filled.
    Fill,
    /// Open subpaths, stroked at 1.1 pt.
    Stroke,
}

fn marker_paint(marker: Marker) -> Option<MarkerPaint> {
    match marker {
        Marker::None => None,
        Marker::Circle | Marker::Square | Marker::Diamond | Marker::Triangle | Marker::Star => {
            Some(MarkerPaint::Fill)
        }
        Marker::Cross | Marker::Plus => Some(MarkerPaint::Stroke),
    }
}

/// Append one marker to `ops`. `marker_paint` says how to paint the result.
fn push_marker_ops(marker: Marker, center: (f64, f64), radius: f64, ops: &mut Vec<PathOp>) {
    let (cx, cy) = center;
    let r = radius.max(0.4);
    match marker {
        Marker::Circle => Primitive::circle_ops(center, r, ops),
        Marker::Square => {
            ops.push(PathOp::MoveTo(cx - r, cy - r));
            ops.push(PathOp::LineTo(cx + r, cy - r));
            ops.push(PathOp::LineTo(cx + r, cy + r));
            ops.push(PathOp::LineTo(cx - r, cy + r));
            ops.push(PathOp::Close);
        }
        Marker::Diamond => push_polygon_ops(
            &[
                (cx, cy - r * 1.3),
                (cx + r * 1.1, cy),
                (cx, cy + r * 1.3),
                (cx - r * 1.1, cy),
            ],
            ops,
        ),
        Marker::Triangle => push_polygon_ops(
            &[
                (cx, cy - r * 1.25),
                (cx + r * 1.2, cy + r * 0.9),
                (cx - r * 1.2, cy + r * 0.9),
            ],
            ops,
        ),
        Marker::Cross => {
            ops.push(PathOp::MoveTo(cx - r, cy - r));
            ops.push(PathOp::LineTo(cx + r, cy + r));
            ops.push(PathOp::MoveTo(cx - r, cy + r));
            ops.push(PathOp::LineTo(cx + r, cy - r));
        }
        Marker::Plus => {
            ops.push(PathOp::MoveTo(cx - r, cy));
            ops.push(PathOp::LineTo(cx + r, cy));
            ops.push(PathOp::MoveTo(cx, cy - r));
            ops.push(PathOp::LineTo(cx, cy + r));
        }
        Marker::Star => {
            let mut points = Vec::with_capacity(10);
            for k in 0..10 {
                let angle =
                    -std::f64::consts::FRAC_PI_2 + std::f64::consts::PI * f64::from(k) / 5.0;
                let radius = if k % 2 == 0 { r * 1.3 } else { r * 0.55 };
                points.push((cx + radius * angle.cos(), cy + radius * angle.sin()));
            }
            push_polygon_ops(&points, ops);
        }
        Marker::None => {}
    }
}

fn push_polygon_ops(points: &[(f64, f64)], ops: &mut Vec<PathOp>) {
    for (index, (x, y)) in points.iter().enumerate() {
        if index == 0 {
            ops.push(PathOp::MoveTo(*x, *y));
        } else {
            ops.push(PathOp::LineTo(*x, *y));
        }
    }
    ops.push(PathOp::Close);
}

fn marker_path(ops: Vec<PathOp>, paint: MarkerPaint, color: Color) -> Primitive {
    match paint {
        MarkerPaint::Fill => Primitive::Path {
            ops,
            stroke: None,
            fill: Some(color),
        },
        MarkerPaint::Stroke => Primitive::Path {
            ops,
            stroke: Some(StrokeStyle::new(1.1, color)),
            fill: None,
        },
    }
}

fn push_marker(
    out: &mut Vec<Primitive>,
    marker: Marker,
    center: (f64, f64),
    radius: f64,
    color: Color,
) {
    let Some(paint) = marker_paint(marker) else {
        return;
    };
    let mut ops = Vec::with_capacity(6);
    push_marker_ops(marker, center, radius, &mut ops);
    out.push(marker_path(ops, paint, color));
}

/// Draw a point cloud. Fully opaque markers share one path, which keeps the
/// file small; translucent markers stay one element each so overlapping points
/// blend the same way they always did.
fn push_markers(
    out: &mut Vec<Primitive>,
    marker: Marker,
    points: &[(f64, f64)],
    radius: f64,
    color: Color,
) {
    let Some(paint) = marker_paint(marker) else {
        return;
    };
    if color.a == u8::MAX {
        let mut ops = Vec::with_capacity(points.len().saturating_mul(6));
        for &(x, y) in points {
            push_marker_ops(marker, (x, y), radius, &mut ops);
        }
        if !ops.is_empty() {
            out.push(marker_path(ops, paint, color));
        }
    } else {
        for &(x, y) in points {
            push_marker(out, marker, (x, y), radius, color);
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct BarContext {
    count: usize,
    ordinal: usize,
}

#[allow(clippy::too_many_lines)]
fn draw_layer(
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
            let mut top = Vec::new();
            let mut bottom = Vec::new();
            for index in 0..x.len().min(lo.len()).min(hi.len()) {
                if let (Some(px), Some(pl), Some(ph)) = (
                    prepared.x.forward(x[index]),
                    prepared.y.forward(lo[index]),
                    prepared.y.forward(hi[index]),
                ) {
                    top.push((px, ph));
                    bottom.push((px, pl));
                }
            }
            if top.len() >= 2 {
                bottom.reverse();
                top.extend(bottom);
                let fill = layer
                    .style
                    .fill_alpha
                    .map_or(color.with_alpha(0.28), |a| color.with_alpha(a));
                out.push(Primitive::polygon(&top, fill, None));
            }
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
        LayerKind::Heatmap {
            x,
            y,
            z,
            vmin,
            vmax,
            cmap,
        } => {
            let (low, high) = layer.value_range().unwrap_or((0.0, 1.0));
            let low = vmin.unwrap_or(low);
            let high = vmax.unwrap_or(high);
            let map = cmap.unwrap_or(theme.cmap);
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
                    let t = if (high - low).abs() < 1e-15 {
                        0.5
                    } else {
                        (value - low) / (high - low)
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
        LayerKind::Contour {
            x,
            y,
            z,
            levels,
            cmap,
        } => {
            let map = cmap.unwrap_or(theme.cmap);
            let mut resolved = levels.clone();
            if resolved.len() < 2 {
                if let Some((low, high)) = layer.value_range() {
                    resolved = (0..6)
                        .map(|k| low + (high - low) * (f64::from(k) + 0.5) / 6.0)
                        .collect();
                }
            }
            if resolved.len() >= 2 {
                let low = resolved[0];
                let high = resolved[resolved.len() - 1];
                for level in resolved {
                    let t = if (high - low).abs() < 1e-15 {
                        0.5
                    } else {
                        (level - low) / (high - low)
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
                out.push(text_primitive(
                    px + dx,
                    py + dy,
                    text,
                    theme.tick_size,
                    theme.face,
                    theme.axis_text,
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
                let range = layer.value_range();
                for &(index, center) in &placed {
                    let fill = match (range, values.get(index)) {
                        (Some((low, high)), Some(value)) => {
                            let t = if (high - low).abs() < 1e-15 {
                                0.5
                            } else {
                                (value - low) / (high - low)
                            };
                            theme.cmap.sample(t)
                        }
                        _ => color,
                    };
                    push_marker(out, marker, center, marker_size, fill);
                }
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
    let mut points = Vec::new();
    for index in 0..x.len().min(y.len()) {
        let (Some(px), Some(py)) = (sx.forward(x[index]), sy.forward(y[index])) else {
            continue;
        };
        points.push((px, py));
    }
    if points.len() < 2 {
        return Vec::new();
    }
    let mut out = Vec::with_capacity(points.len() * 2);
    out.push(points[0]);
    for pair in points.windows(2) {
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
    vec![out]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn axes_with_line() -> Axes {
        let mut axes = Axes::new();
        axes.line(&[0.0, 1.0, 2.0], &[0.0, 1.0, 4.0]);
        axes
    }

    #[test]
    fn prepare_insets_for_labels() {
        let theme = Theme::paper();
        let cell = Rect::new(0.0, 0.0, 300.0, 200.0);
        let short = axes_with_line().prepare(cell, &theme).unwrap();
        let mut labelled = axes_with_line();
        labelled.set_ylabel(r"$\Delta T$ (K)").set_title("Test");
        let tall = labelled.prepare(cell, &theme).unwrap();
        assert!(tall.panel.x > short.panel.x, "y label needs room");
        assert!(tall.panel.y > short.panel.y, "title needs room");
    }

    #[test]
    fn tiny_cell_is_skipped_not_panicked() {
        let theme = Theme::paper();
        assert!(
            axes_with_line()
                .prepare(Rect::new(0.0, 0.0, 5.0, 5.0), &theme)
                .is_none()
        );
    }

    #[test]
    fn log_scale_ticks_are_decades() {
        let mut axes = axes_with_line();
        axes.set_xscale(ScaleKind::Log10).set_xlim(1.0, 1000.0);
        let prepared = axes
            .prepare(Rect::new(0.0, 0.0, 300.0, 200.0), &Theme::paper())
            .unwrap();
        assert!(prepared.x_labels.contains(&"10".to_string()));
        assert!(prepared.x_labels.contains(&"100".to_string()));
    }

    #[test]
    fn categorical_bars_replace_numeric_ticks() {
        let mut axes = Axes::new();
        axes.bar(
            &["north".into(), "south".into(), "east".into()],
            &[3.0, 5.0, 2.0],
        );
        let prepared = axes
            .prepare(Rect::new(0.0, 0.0, 300.0, 200.0), &Theme::paper())
            .unwrap();
        assert_eq!(prepared.x_labels, vec!["north", "south", "east"]);
        assert_eq!(prepared.x_positions, vec![0.0, 1.0, 2.0]);
    }

    #[test]
    fn legend_avoids_dense_corners() {
        let mut axes = Axes::new();
        let x: Vec<f64> = (0..50).map(|i| f64::from(i) / 50.0).collect();
        let y: Vec<f64> = x.iter().map(|v| v * 10.0).collect();
        axes.line(&x, &y).label("rising");
        let prepared = axes
            .prepare(Rect::new(0.0, 0.0, 300.0, 200.0), &Theme::paper())
            .unwrap();
        let legend = prepared.legend.unwrap();
        // The data rises to the top-right, so the legend should not be there.
        assert!(
            legend.rect.center_x() < prepared.panel.right() - 10.0
                || legend.rect.center_y() > prepared.panel.center_y()
        );
    }

    #[test]
    fn scene_never_contains_non_finite() {
        let mut axes = Axes::new();
        axes.line(&[0.0, f64::NAN, 2.0], &[0.0, 1.0, f64::INFINITY]);
        axes.set_title("nan safe");
        let prepared = axes
            .prepare(Rect::new(0.0, 0.0, 320.0, 200.0), &Theme::paper())
            .unwrap();
        let mut scene = Scene::new(320.0, 200.0);
        axes.draw(&prepared, &mut scene, &Theme::paper());
        assert!(!scene.has_non_finite());
    }

    #[test]
    fn empty_axes_still_draw_a_frame() {
        let axes = Axes::new();
        let prepared = axes
            .prepare(Rect::new(0.0, 0.0, 300.0, 200.0), &Theme::paper())
            .expect("empty axes get 0..1 limits");
        assert!(prepared.panel.w > 0.0);
    }

    #[test]
    fn error_bars_and_boxes_draw() {
        let theme = Theme::paper();
        let mut axes = Axes::new();
        axes.errorbar(&[1.0, 2.0], &[1.0, 2.0], &[0.2, 0.3]);
        axes.boxplot(&[("a".into(), vec![1.0, 2.0, 3.0, 4.0])]);
        let prepared = axes
            .prepare(Rect::new(0.0, 0.0, 320.0, 220.0), &theme)
            .unwrap();
        let mut scene = Scene::new(320.0, 220.0);
        axes.draw(&prepared, &mut scene, &theme);
        assert!(scene.op_count() > 10);
    }

    fn individual_marker_ops(marker: Marker, centers: &[(f64, f64)], radius: f64) -> Vec<PathOp> {
        let mut ops = Vec::new();
        for &center in centers {
            push_marker_ops(marker, center, radius, &mut ops);
        }
        ops
    }

    #[test]
    fn opaque_markers_batch_without_moving_geometry() {
        let centers = [(10.0, 20.0), (30.0, 40.0), (50.0, 60.0)];
        for marker in [
            Marker::Circle,
            Marker::Square,
            Marker::Diamond,
            Marker::Triangle,
            Marker::Cross,
            Marker::Plus,
            Marker::Star,
        ] {
            let mut batched = Vec::new();
            push_markers(&mut batched, marker, &centers, 2.5, Color::BLACK);
            assert_eq!(batched.len(), 1, "{marker:?} should be one path");
            let Primitive::Path { ops, stroke, fill } = &batched[0] else {
                panic!("{marker:?} should emit a path");
            };
            assert_eq!(
                ops,
                &individual_marker_ops(marker, &centers, 2.5),
                "{marker:?} geometry moved"
            );
            match marker_paint(marker) {
                Some(MarkerPaint::Fill) => {
                    assert!(fill.is_some(), "{marker:?} is filled");
                    assert!(stroke.is_none(), "{marker:?} has no stroke");
                }
                Some(MarkerPaint::Stroke) => {
                    assert!(fill.is_none(), "{marker:?} is not filled");
                    assert_eq!(stroke.as_ref().map(|s| s.width), Some(1.1));
                }
                None => panic!("{marker:?} should have paint"),
            }
        }
    }

    #[test]
    fn translucent_markers_keep_one_primitive_each() {
        let centers = [(10.0, 20.0), (30.0, 40.0), (50.0, 60.0)];
        let faded = Color::BLACK.with_alpha(0.5);
        let mut out = Vec::new();
        push_markers(&mut out, Marker::Circle, &centers, 2.5, faded);
        assert_eq!(out.len(), 3);
        assert_eq!(out[0], Primitive::circle(centers[0], 2.5, faded, None));
    }

    #[test]
    fn marker_none_draws_nothing() {
        let mut out = Vec::new();
        push_markers(&mut out, Marker::None, &[(0.0, 0.0)], 2.0, Color::BLACK);
        assert_eq!(out.len(), 0);
    }
}
