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

use crate::canvas::{Primitive, Rect, Scene, StrokeStyle};
use crate::fmt;
use crate::geo::GeoProjection;
use crate::mark::{BarKind, ColorbarOrientation, Layer, LayerKind, StepWhere};
use crate::scale::{self, Scale, ScaleKind, Ticks};
use crate::stats::{self, StreamBaseline};
use crate::theme::Theme;

mod colorbar;
mod legend;
mod marks;
mod placement;
mod polar;
mod ticks;

use self::colorbar::Colorbar;
use self::legend::LegendBox;
pub use self::legend::LegendPos;
use self::marks::{BarContext, draw_layer};
use self::polar::PolarGeometry;
pub use self::ticks::TickFormat;
use self::ticks::{text_width, tick_text};

const TICK_PAD: f64 = 2.5;
const LABEL_PAD: f64 = 5.0;
const MIN_PANEL: f64 = 24.0;

/// One axes panel: data layers plus presentation settings.
//
// The bools are independent display switches, not a state machine; a
// two-variant enum per switch would make the public surface harder to read.
#[allow(clippy::struct_excessive_bools)]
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
    /// Whether to draw vertical grid lines when the grid is on.
    pub show_x_grid: bool,
    /// Whether to draw horizontal grid lines when the grid is on.
    pub show_y_grid: bool,
    /// Explicit x tick labels; `None` derives them.
    pub xticklabels: Option<Vec<String>>,
    /// Explicit y tick labels; `None` derives them.
    pub yticklabels: Option<Vec<String>>,
    /// Draw minor ticks on a linear axis. Log axes always draw their `2…9`
    /// minors, and explicit ticks suppress minors. Off by default.
    pub show_minor_ticks: bool,
    /// Draw grid lines at minor tick positions. On a linear axis this also
    /// enables the minor ticks, and the theme must define a grid colour. Off
    /// by default.
    pub show_minor_grid: bool,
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
    /// Draw in polar coordinates: `x` is the angle in radians and `y` is the
    /// radius. Use [`Axes::polar`] to turn it on.
    pub polar: bool,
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
            show_x_grid: true,
            show_y_grid: true,
            xticklabels: None,
            yticklabels: None,
            show_minor_ticks: false,
            show_minor_grid: false,
            x_format: TickFormat::Auto,
            y_format: TickFormat::Auto,
            xticks: None,
            yticks: None,
            geo: None,
            aspect: None,
            polar: false,
            layers: Vec::new(),
            next_index: 0,
        }
    }

    /// The layers in paint order.
    #[must_use]
    pub fn layers(&self) -> &[Layer] {
        &self.layers
    }

    /// The layers in paint order, mutable for per-layer styling.
    ///
    /// Use this for a mark that adds several layers at once, such as
    /// [`Axes::stream`], when each band needs its own colour or fill opacity.
    #[must_use]
    pub fn layers_mut(&mut self) -> &mut [Layer] {
        &mut self.layers
    }

    /// Draw a colour bar for the first supported layer.
    ///
    /// A heatmap, 2D histogram, hexbin, contour or value-coloured geographic
    /// scatter layer on an axes with a projection carries the value range and
    /// colour map. This is a convenience for the common case where the axes
    /// has one such layer; use [`Layer::colorbar`] to choose another layer
    /// when there are several. The bar is vertical by default; call
    /// [`Axes::colorbar_orientation`] to place it horizontally. One bar is
    /// drawn per axes, from the first layer with a usable range; polar panels,
    /// degenerate ranges, geographic scatter without a projection and panels
    /// too small for the strip draw none. Call [`Axes::colorbar_label`] to add
    /// a label. The flag is off by default.
    ///
    /// ```
    /// use plotforge::Figure;
    /// let mut fig = Figure::new(4.0, 2.5);
    /// fig.axes(0).heatmap(
    ///     &[0.0, 1.0, 2.0],
    ///     &[0.0, 1.0],
    ///     &[vec![0.0, 1.0, 2.0], vec![2.0, 1.0, 0.0]],
    /// );
    /// fig.axes(0).colorbar();
    /// assert!(fig.svg().contains("<svg"));
    /// ```
    pub fn colorbar(&mut self) -> &mut Self {
        let has_geo = self.geo.is_some();
        if self
            .layers
            .iter()
            .any(|layer| layer.colorbar_active(has_geo))
        {
            return self;
        }
        if let Some(layer) = self
            .layers
            .iter_mut()
            .find(|layer| layer.supports_colorbar(has_geo))
        {
            layer.colorbar = true;
        }
        self
    }

    /// Place the colour bar vertically or horizontally for the first supported
    /// layer.
    ///
    /// The default is [`ColorbarOrientation::Vertical`]. A vertical bar sits in
    /// a strip to the right of the panel; a horizontal bar sits in a strip
    /// below the panel and its x-axis labels. This is the same shortcut as
    /// [`Axes::colorbar`]: it uses the first flagged usable layer when one
    /// exists, otherwise the first usable layer, and turns the bar on. Polar
    /// panels and unsupported layers draw no bar.
    ///
    /// ```
    /// use plotforge::{ColorbarOrientation, Figure};
    /// let mut fig = Figure::new(4.0, 2.5);
    /// fig.axes(0).heatmap(
    ///     &[0.0, 1.0, 2.0],
    ///     &[0.0, 1.0],
    ///     &[vec![0.0, 1.0, 2.0], vec![2.0, 1.0, 0.0]],
    /// );
    /// fig.axes(0).colorbar_orientation(ColorbarOrientation::Horizontal);
    /// assert!(fig.svg().contains("<svg"));
    /// ```
    pub fn colorbar_orientation(&mut self, orientation: ColorbarOrientation) -> &mut Self {
        self.colorbar();
        let has_geo = self.geo.is_some();
        if let Some(index) = self
            .layers
            .iter()
            .position(|layer| layer.colorbar_active(has_geo))
        {
            self.layers[index].colorbar_orientation(orientation);
        }
        self
    }

    /// Draw a colour bar with an optional label for the first supported layer.
    ///
    /// The label may include units, for example `"Temperature (K)"`. For a
    /// vertical bar it is rotated and placed to the right of the tick labels;
    /// for a horizontal bar it is centred below the tick labels. This is the
    /// same shortcut as [`Axes::colorbar`]: it uses the first flagged usable
    /// layer when one exists, otherwise the first usable layer. An empty or
    /// whitespace-only label clears the label but keeps the bar. A label that
    /// does not fit is omitted; the bar remains when it fits without the label.
    ///
    /// ```
    /// use plotforge::Figure;
    /// let mut fig = Figure::new(4.0, 2.5);
    /// fig.axes(0).heatmap(
    ///     &[0.0, 1.0, 2.0],
    ///     &[0.0, 1.0],
    ///     &[vec![0.0, 1.0, 2.0], vec![2.0, 1.0, 0.0]],
    /// );
    /// fig.axes(0).colorbar_label("Temperature (K)");
    /// assert!(fig.svg().contains("Temperature"));
    /// ```
    pub fn colorbar_label(&mut self, label: impl Into<String>) -> &mut Self {
        let label = label.into();
        self.colorbar();
        let has_geo = self.geo.is_some();
        if let Some(index) = self
            .layers
            .iter()
            .position(|layer| layer.colorbar_active(has_geo))
        {
            self.layers[index].colorbar_label(label);
        }
        self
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

    /// Add a stream graph, one filled band per `(label, values)` series.
    ///
    /// This is shorthand for [`Axes::stream_with_baseline`] with
    /// [`StreamBaseline::Wiggle`]. The bands follow
    /// `matplotlib.axes.Axes.stackplot(..., baseline="wiggle")`: the baseline
    /// is `-(1/m) * sum_i y_i * (m - 0.5 - i)`, and each series is filled
    /// between its cumulative lower and upper edge. One layer per series keeps
    /// the theme colours and legend keys separate; [`Axes::layers_mut`] styles
    /// individual bands. A single series is a band centred on zero. Series are
    /// truncated to the shortest length.
    ///
    /// ```
    /// use plotforge::Figure;
    /// let mut fig = Figure::new(3.0, 2.0);
    /// fig.axes(0).stream(
    ///     &[0.0, 1.0, 2.0],
    ///     &[
    ///         ("A".to_string(), vec![1.0, 2.0, 1.0]),
    ///         ("B".to_string(), vec![2.0, 1.0, 3.0]),
    ///     ],
    /// );
    /// fig.axes(0).layers_mut()[0].fill_alpha(0.5);
    /// assert!(fig.svg().contains("<svg"));
    /// ```
    pub fn stream(&mut self, x: &[f64], series: &[(String, Vec<f64>)]) -> &mut Self {
        self.stream_with_baseline(x, series, StreamBaseline::Wiggle)
    }

    /// Add a stream graph with an explicit baseline rule.
    ///
    /// This adds one filled band per `(label, values)` series, with the layout
    /// chosen by `baseline`: `Zero` is a plain stacked area, `Sym` centres the
    /// stack on zero, `Wiggle` minimises squared slopes, and `WeightedWiggle`
    /// weights the slopes by each layer's thickness. All four follow
    /// matplotlib's `stackplot`. One layer per series keeps the theme colours
    /// and legend keys separate; [`Axes::layers_mut`] styles individual bands.
    /// Series are truncated to the shortest length.
    ///
    /// ```
    /// use plotforge::{Figure, StreamBaseline};
    /// let mut fig = Figure::new(3.0, 2.0);
    /// fig.axes(0).stream_with_baseline(
    ///     &[0.0, 1.0, 2.0],
    ///     &[("A".to_string(), vec![1.0, 2.0, 1.0])],
    ///     StreamBaseline::Zero,
    /// );
    /// assert_eq!(fig.axes(0).layers()[0].bounds(), Some((0.0, 2.0, 0.0, 2.0)));
    /// assert!(fig.svg().contains("<svg"));
    /// ```
    pub fn stream_with_baseline(
        &mut self,
        x: &[f64],
        series: &[(String, Vec<f64>)],
        baseline: StreamBaseline,
    ) -> &mut Self {
        let n = series
            .iter()
            .map(|(_, values)| values.len())
            .min()
            .unwrap_or(0)
            .min(x.len());
        let values: Vec<Vec<f64>> = series
            .iter()
            .map(|(_, samples)| samples[..n].to_vec())
            .collect();
        let bands = stats::stream_bands_with(&values, baseline);
        for ((label, _), (lo, hi)) in series.iter().zip(bands.lower.into_iter().zip(bands.upper)) {
            self.push(LayerKind::Stream {
                x: x[..n].to_vec(),
                lo,
                hi,
            })
            .label(label.clone());
        }
        self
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

    /// Add a 2D histogram; `0` on either axis selects Freedman–Diaconis.
    ///
    /// Cells are coloured by count through the theme's colour map, empty cells
    /// included, as matplotlib's `hist2d` does. [`Layer::cmap`] overrides the
    /// map for one layer, and [`Layer::color_norm`] with [`crate::ColorNorm::Log`]
    /// omits empty cells and colours by the positive count range.
    ///
    /// ```
    /// use plotforge::Figure;
    /// let mut fig = Figure::new(3.0, 2.0);
    /// fig.axes(0).hist2d(&[0.0, 0.5, 1.0], &[0.0, 0.5, 1.0], 4, 4);
    /// assert!(fig.svg().contains("<svg"));
    /// ```
    pub fn hist2d(&mut self, x: &[f64], y: &[f64], bins_x: usize, bins_y: usize) -> &mut Layer {
        let n = x.len().min(y.len());
        self.push(LayerKind::Hist2d {
            x: x[..n].to_vec(),
            y: y[..n].to_vec(),
            bins_x,
            bins_y,
        })
    }

    /// Add a hexagonal binning plot; `gridsize == 0` selects 100 columns.
    ///
    /// The row count is `floor(gridsize / sqrt(3))`, so the hexagons are
    /// approximately regular, and empty cells are coloured like the lowest
    /// count, matching matplotlib's `hexbin`. [`Layer::cmap`] overrides the map,
    /// and [`Layer::color_norm`] with [`crate::ColorNorm::Log`] omits empty
    /// cells.
    ///
    /// ```
    /// use plotforge::Figure;
    /// let mut fig = Figure::new(3.0, 2.0);
    /// fig.axes(0).hexbin(&[0.0, 0.5, 1.0], &[0.0, 0.5, 1.0], 6);
    /// assert!(fig.svg().contains("<svg"));
    /// ```
    pub fn hexbin(&mut self, x: &[f64], y: &[f64], gridsize: usize) -> &mut Layer {
        let n = x.len().min(y.len());
        self.push(LayerKind::HexBin {
            x: x[..n].to_vec(),
            y: y[..n].to_vec(),
            gridsize,
        })
    }

    /// Add box-and-whisker plots, one per `(label, samples)` group.
    pub fn boxplot(&mut self, groups: &[(String, Vec<f64>)]) -> &mut Layer {
        self.push(LayerKind::Box {
            groups: groups.to_vec(),
        })
    }

    /// Add kernel-density violins, one per `(label, samples)` group.
    ///
    /// Each violin is scaled to its own peak density, so widths are comparable
    /// within a group but not across groups. The fill is 30 % opaque by default;
    /// [`Layer::fill_alpha`] overrides it. The density uses
    /// [`crate::stats::gaussian_kde`] (Scott's rule) on 64 points; a group with
    /// fewer than two finite values or no spread draws nothing.
    pub fn violin(&mut self, groups: &[(String, Vec<f64>)]) -> &mut Layer {
        self.push(LayerKind::Violin {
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

    /// Add a text annotation with an explicit label offset in points.
    ///
    /// The text baseline starts `dx` points right and `dy` points down from
    /// the scaled data point, so negative `dy` lifts the label. Use
    /// [`Layer::color`] to set the label colour.
    ///
    /// ```
    /// use plotforge::Figure;
    /// let mut fig = Figure::new(3.0, 2.0);
    /// fig.axes(0).line(&[0.0, 1.0], &[0.0, 1.0]);
    /// fig.axes(0).annotate_offset(1.0, 1.0, -30.0, -6.0, "peak");
    /// assert!(fig.svg().contains("peak"));
    /// ```
    pub fn annotate_offset(
        &mut self,
        x: f64,
        y: f64,
        dx: f64,
        dy: f64,
        text: impl Into<String>,
    ) -> &mut Layer {
        let dx = if dx.is_finite() { dx } else { 4.0 };
        let dy = if dy.is_finite() { dy } else { -4.0 };
        self.push(LayerKind::Annotate {
            x,
            y,
            text: text.into(),
            dx,
            dy,
        })
    }

    /// Add geographic polylines (degrees) for the active projection.
    pub fn geo_line(&mut self, lines: Vec<Vec<geoproj::LonLat>>) -> &mut Layer {
        self.push(LayerKind::GeoLine { lines })
    }

    /// Add geographic points (degrees) for the active projection.
    ///
    /// These points have one flat colour: [`Layer::color`] if set, otherwise
    /// the theme series colour. Use [`Axes::geo_scatter_values`] to colour
    /// points by value and attach a colour bar.
    pub fn geo_scatter(&mut self, points: Vec<geoproj::LonLat>) -> &mut Layer {
        self.push(LayerKind::GeoScatter {
            points,
            values: Vec::new(),
        })
    }

    /// Add geographic points (degrees) coloured by values.
    ///
    /// Values match points by index, and the shorter length wins. The theme
    /// colour map and a linear norm apply unless [`Layer::cmap`] or
    /// [`Layer::color_norm`] overrides them. A non-finite value, or a
    /// non-positive value under [`crate::ColorNorm::Log`], omits that point.
    /// Attach a bar with [`Layer::colorbar`] or [`Axes::colorbar`]; a bar is
    /// drawn only on an axes with a geographic projection and when the values
    /// have a non-zero colour range.
    ///
    /// ```
    /// use geoproj::LonLat;
    /// use plotforge::{ColorMap, ColorNorm, Figure};
    /// let mut fig = Figure::new(4.5, 3.0);
    /// fig.axes(0).geo(plotforge::geo::GeoProjection::robinson());
    /// fig.axes(0)
    ///     .geo_scatter_values(
    ///         &[LonLat::new(-74.0, 40.7), LonLat::new(139.7, 35.7)],
    ///         &[1.0, 100.0],
    ///     )
    ///     .cmap(ColorMap::Magma)
    ///     .color_norm(ColorNorm::Log)
    ///     .colorbar();
    /// assert!(fig.svg().contains("<svg"));
    /// ```
    pub fn geo_scatter_values(&mut self, points: &[geoproj::LonLat], values: &[f64]) -> &mut Layer {
        let n = points.len().min(values.len());
        self.push(LayerKind::GeoScatter {
            points: points[..n].to_vec(),
            values: values[..n].to_vec(),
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

    /// Show or hide vertical grid lines. The grid must also be on.
    pub fn x_grid(&mut self, on: bool) -> &mut Self {
        self.show_x_grid = on;
        self
    }

    /// Show or hide horizontal grid lines. The grid must also be on.
    pub fn y_grid(&mut self, on: bool) -> &mut Self {
        self.show_y_grid = on;
        self
    }

    /// Draw minor ticks on a linear axis.
    ///
    /// The positions follow matplotlib's `AutoMinorLocator`: 5 subdivisions
    /// between major ticks when the step is 1, 2.5, 5 or 10 times a power of
    /// ten, and 4 otherwise. Log axes always draw their `2…9` minors, and an
    /// explicit [`Axes::set_xticks`]/[`Axes::set_yticks`] suppresses minors.
    /// Off by default.
    ///
    /// ```
    /// use plotforge::Figure;
    /// let mut fig = Figure::new(3.6, 2.4);
    /// fig.axes(0).line(&[0.0, 10.0], &[0.0, 1.0]);
    /// fig.axes(0).set_xlim(0.0, 10.0).minor_ticks(true);
    /// assert!(fig.svg().contains("<path"));
    /// ```
    pub fn minor_ticks(&mut self, on: bool) -> &mut Self {
        self.show_minor_ticks = on;
        self
    }

    /// Draw grid lines at minor tick positions.
    ///
    /// The lines use half the major grid width, and the theme must set a grid
    /// colour. On a linear axis this also enables the minor ticks, because the
    /// grid has no other positions to use. Polar panels draw their own grid.
    pub fn minor_grid(&mut self, on: bool) -> &mut Self {
        self.show_minor_grid = on;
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

    /// Replace x tick labels in order, starting from the first tick.
    ///
    /// Pair this with [`Axes::set_xticks`] to label chosen positions, for
    /// example month names or decade years. Missing entries keep the numeric
    /// labels; extra entries are ignored.
    ///
    /// ```
    /// use plotforge::Figure;
    /// let mut fig = Figure::new(3.0, 2.0);
    /// fig.axes(0).line(&[0.0, 1.0, 2.0], &[0.0, 1.0, 0.5]);
    /// fig.axes(0)
    ///     .set_xticks(vec![0.0, 1.0, 2.0])
    ///     .set_xticklabels(&["A", "B", "C"]);
    /// assert!(fig.svg().contains(">B<"));
    /// ```
    pub fn set_xticklabels<S: AsRef<str>>(&mut self, labels: &[S]) -> &mut Self {
        self.xticklabels = Some(
            labels
                .iter()
                .map(|label| label.as_ref().to_string())
                .collect(),
        );
        self
    }

    /// Replace y tick labels in order, starting from the first tick.
    pub fn set_yticklabels<S: AsRef<str>>(&mut self, labels: &[S]) -> &mut Self {
        self.yticklabels = Some(
            labels
                .iter()
                .map(|label| label.as_ref().to_string())
                .collect(),
        );
        self
    }

    /// Use a map projection for this panel.
    pub fn geo(&mut self, projection: GeoProjection) -> &mut Self {
        self.geo = Some(projection);
        self
    }

    /// Draw this panel in polar coordinates.
    ///
    /// `x` is the angle in radians and `y` is the radius. Angle zero points
    /// right and angles increase counter-clockwise; angles outside `0..2π`
    /// wrap. The panel is always a full circle, so `set_xlim` does not apply.
    /// The radial axis starts at zero (or a positive low `set_ylim` bound) and
    /// ends at the high bound, or 5 % above the data maximum.
    ///
    /// The default theta ticks are every 45° and are labelled in whole
    /// degrees; an explicit [`Axes::set_xticks`] is also read as radians, and
    /// a full turn stays `360°` instead of wrapping to `0°`. The default
    /// radial ticks are chosen by the usual tick algorithm and labelled with
    /// `set_yticks`/`y_format`.
    ///
    /// Samples whose radius is outside the radial range, or is negative, are
    /// not drawn. A line is not clipped at the rim: a sample outside the range
    /// splits it.
    ///
    /// `line`, `scatter` and `step` draw in a polar panel. Other marks have no
    /// polar geometry and are skipped. Set `axes.polar = false` to return to a
    /// Cartesian panel.
    ///
    /// ```
    /// use plotforge::Figure;
    /// use std::f64::consts::TAU;
    /// let theta: Vec<f64> = (0..49).map(|i| f64::from(i) / 48.0 * TAU).collect();
    /// let radius: Vec<f64> = theta.iter().map(|t| 1.0 + 0.3 * (3.0 * t).cos()).collect();
    /// let mut fig = Figure::new(3.5, 3.5);
    /// fig.axes(0).polar().line(&theta, &radius).label("rose");
    /// fig.axes(0).grid(true);
    /// assert!(fig.svg().contains("rose"));
    /// ```
    pub fn polar(&mut self) -> &mut Self {
        self.polar = true;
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

/// Everything needed to paint one axes.
#[derive(Debug)]
pub(crate) struct Prepared {
    pub panel: Rect,
    pub x: Scale,
    pub y: Scale,
    pub x_positions: Vec<f64>,
    pub y_positions: Vec<f64>,
    pub x_labels: Vec<String>,
    pub y_labels: Vec<String>,
    pub x_minor: Vec<f64>,
    pub y_minor: Vec<f64>,
    pub legend: Option<LegendBox>,
    /// Device-space mark geometry, built once and moved into the scene.
    pub marks: Vec<Primitive>,
    /// Set when the panel is drawn in polar coordinates.
    pub polar: Option<PolarGeometry>,
    /// Colour-bar geometry and ticks, when the axes asked for one.
    pub colorbar: Option<Colorbar>,
}

impl Axes {
    pub(super) fn data_bounds(&self) -> Option<(f64, f64, f64, f64)> {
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
        if self.polar {
            return polar::prepare(self, cell, theme);
        }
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

        // Linear minor ticks are opt-in; log ticks arrive with their minors
        // and explicit ticks opt out. Sqrt and symlog axes are not linear in
        // data space, so they do not get these positions.
        let x_is_linear = matches!(self.xscale, ScaleKind::Linear | ScaleKind::Reverse);
        let y_is_linear = matches!(self.yscale, ScaleKind::Linear | ScaleKind::Reverse);
        let mut x_minor = x_minor;
        let mut y_minor = y_minor;
        if x_is_linear
            && self.geo.is_none()
            && self.xticks.is_none()
            && (self.show_minor_ticks || self.show_minor_grid)
        {
            x_minor = scale::minor_ticks(&x_ticks, xlim.0, xlim.1);
        }
        if y_is_linear
            && self.geo.is_none()
            && self.yticks.is_none()
            && (self.show_minor_ticks || self.show_minor_grid)
        {
            y_minor = scale::minor_ticks(&y_ticks, ylim.0, ylim.1);
        }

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
                // Slot indices are not on the data scale; a numeric minor
                // position would fall between categories.
                x_minor.clear();
            }
        }
        if let Some(labels) = &self.xticklabels {
            for (label, custom) in x_labels.iter_mut().zip(labels) {
                label.clone_from(custom);
            }
        }
        if let Some(labels) = &self.yticklabels {
            for (label, custom) in y_labels.iter_mut().zip(labels) {
                label.clone_from(custom);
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
        let (right, panel_bottom, colorbar_plan) = colorbar::plan(
            self,
            theme,
            left,
            cell.right() - 6.0,
            top,
            bottom,
            cell.bottom(),
        );
        if right - left < MIN_PANEL || panel_bottom - top < MIN_PANEL {
            return None;
        }
        let panel = Rect::new(left, top, right - left, panel_bottom - top);
        let colorbar = colorbar_plan.map(|plan| plan.build(panel, theme));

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

        // Minor ticks carry no labels, so they only need the panel clip
        // (projection bounds can still put one outside the view).
        let clip = |values: &mut Vec<f64>, scale: &Scale, lo: f64, hi: f64| {
            values.retain(|value| {
                scale
                    .forward(*value)
                    .is_some_and(|p| p >= lo - 1.0 && p <= hi + 1.0)
            });
        };
        clip(&mut x_minor, &x, panel.x, panel.right());
        clip(&mut y_minor, &y, panel.y, panel.bottom());

        // Build the marks once. The legend solver measures the ink from the
        // same geometry the renderer will paint.
        let probe = Prepared {
            panel,
            x,
            y,
            x_positions: Vec::new(),
            y_positions: Vec::new(),
            x_labels: Vec::new(),
            y_labels: Vec::new(),
            x_minor: Vec::new(),
            y_minor: Vec::new(),
            legend: None,
            marks: Vec::new(),
            polar: None,
            colorbar: None,
        };
        let marks = self.mark_primitives(&probe, theme);
        let legend = if self.show_legend {
            self.place_legend(&panel, theme, &marks)
        } else {
            None
        };

        Some(Prepared {
            panel,
            x,
            y,
            x_positions,
            y_positions,
            x_labels,
            y_labels,
            x_minor,
            y_minor,
            legend,
            marks,
            polar: None,
            colorbar,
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
                LayerKind::Violin { groups } if !groups.is_empty() => {
                    return Some(groups.iter().map(|(label, _)| label.clone()).collect());
                }
                _ => {}
            }
        }
        None
    }

    /// Every visible mark as device-space primitives, in paint order.
    fn mark_primitives(&self, prepared: &Prepared, theme: &Theme) -> Vec<Primitive> {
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
        marks
    }

    /// Paint this axes into `scene` using a [`Prepared`] layout.
    pub(crate) fn draw(&self, mut prepared: Prepared, scene: &mut Scene, theme: &Theme) {
        let panel = prepared.panel;
        if let Some(polar) = prepared.polar {
            polar::draw(self, &prepared, polar, scene, theme);
            return;
        }
        scene.push(Primitive::Rect {
            rect: panel,
            fill: theme.panel,
            stroke: None,
        });

        if self.show_grid {
            if let Some(grid_color) = theme.grid {
                let stroke = StrokeStyle::new(theme.grid_width, grid_color);
                if self.show_x_grid {
                    draw_grid_lines(scene, &prepared, &prepared.x_positions, true, &stroke);
                }
                if self.show_y_grid {
                    draw_grid_lines(scene, &prepared, &prepared.y_positions, false, &stroke);
                }
            }
        }

        if self.show_minor_grid {
            if let Some(grid_color) = theme.grid {
                let stroke =
                    StrokeStyle::new((theme.grid_width * 0.5).max(0.2), grid_color.fade(0.55));
                if self.show_x_grid {
                    draw_grid_lines(scene, &prepared, &prepared.x_minor, true, &stroke);
                }
                if self.show_y_grid {
                    draw_grid_lines(scene, &prepared, &prepared.y_minor, false, &stroke);
                }
            }
        }

        scene.push(Primitive::Group {
            clip: Some(panel),
            children: std::mem::take(&mut prepared.marks),
        });

        self.draw_geo_graticule(&prepared, theme, scene);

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

        self.draw_ticks(&prepared, theme, scene);
        Self::draw_legend(&prepared, theme, scene);
        colorbar::draw(&prepared, theme, scene);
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
}

fn draw_grid_lines(
    scene: &mut Scene,
    prepared: &Prepared,
    positions: &[f64],
    vertical: bool,
    stroke: &StrokeStyle,
) {
    let panel = prepared.panel;
    for value in positions {
        if vertical {
            if let Some(px) = prepared.x.forward(*value) {
                scene.push(Primitive::segment(
                    (px, panel.y),
                    (px, panel.bottom()),
                    stroke.clone(),
                ));
            }
        } else if let Some(py) = prepared.y.forward(*value) {
            scene.push(Primitive::segment(
                (panel.x, py),
                (panel.right(), py),
                stroke.clone(),
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::ticks::text_metrics;
    use super::*;
    use crate::canvas::PathOp;
    use crate::{Color, Figure};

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
    fn explicit_tick_labels_replace_labels_in_order() {
        let mut axes = axes_with_line();
        axes.set_xticks(vec![0.0, 1.0, 2.0])
            .set_xticklabels(&["a", "b"]);
        let prepared = axes
            .prepare(Rect::new(0.0, 0.0, 300.0, 200.0), &Theme::paper())
            .unwrap();
        assert_eq!(prepared.x_labels, vec!["a", "b", "2"]);
        axes.set_yticks(vec![0.0, 2.0, 4.0])
            .set_yticklabels(&["low", "mid", "high"]);
        let prepared = axes
            .prepare(Rect::new(0.0, 0.0, 300.0, 200.0), &Theme::paper())
            .unwrap();
        assert_eq!(prepared.y_labels, vec!["low", "mid", "high"]);
    }

    fn grid_line_counts(axes: &Axes, theme: &Theme) -> (usize, usize) {
        let prepared = axes
            .prepare(Rect::new(0.0, 0.0, 320.0, 220.0), theme)
            .unwrap();
        let mut scene = Scene::new(320.0, 220.0);
        axes.draw(prepared, &mut scene, theme);
        let grid = theme.grid.expect("theme has a grid colour");
        let mut vertical = 0usize;
        let mut horizontal = 0usize;
        for primitive in &scene.primitives {
            let Primitive::Path {
                ops,
                stroke: Some(stroke),
                ..
            } = primitive
            else {
                continue;
            };
            if (stroke.color.r, stroke.color.g, stroke.color.b) != (grid.r, grid.g, grid.b) {
                continue;
            }
            if let (Some(PathOp::MoveTo(x1, y1)), Some(PathOp::LineTo(x2, y2))) =
                (ops.first(), ops.get(1))
            {
                if (x1 - x2).abs() < 1e-9 {
                    vertical += 1;
                } else if (y1 - y2).abs() < 1e-9 {
                    horizontal += 1;
                }
            }
        }
        (vertical, horizontal)
    }

    #[test]
    fn grid_switches_gate_major_and_minor_lines() {
        let theme = Theme::press();
        let mut axes = axes_with_line();
        axes.grid(true);
        let (vertical, horizontal) = grid_line_counts(&axes, &theme);
        assert!(vertical > 0 && horizontal > 0);
        let mut no_x = axes.clone();
        no_x.x_grid(false);
        let (vertical, horizontal) = grid_line_counts(&no_x, &theme);
        assert_eq!(vertical, 0);
        assert!(horizontal > 0);
        let mut no_y = axes.clone();
        no_y.y_grid(false);
        let (vertical, horizontal) = grid_line_counts(&no_y, &theme);
        assert!(vertical > 0);
        assert_eq!(horizontal, 0);

        let mut minor = axes_with_line();
        minor.minor_grid(true);
        let (vertical, horizontal) = grid_line_counts(&minor, &theme);
        assert!(vertical > 0 && horizontal > 0);
        minor.x_grid(false);
        let (vertical, horizontal) = grid_line_counts(&minor, &theme);
        assert_eq!(vertical, 0);
        assert!(horizontal > 0);
        minor.y_grid(false);
        assert_eq!(grid_line_counts(&minor, &theme), (0, 0));
    }

    fn find_text_by_color(primitives: &[Primitive], color: Color) -> Option<(f64, f64)> {
        for primitive in primitives {
            match primitive {
                Primitive::Text {
                    x,
                    y,
                    color: text_color,
                    ..
                } if *text_color == color => return Some((*x, *y)),
                Primitive::Group { children, .. } => {
                    if let Some(found) = find_text_by_color(children, color) {
                        return Some(found);
                    }
                }
                _ => {}
            }
        }
        None
    }

    #[test]
    fn annotation_offset_and_color_reach_the_scene() {
        let accent = Color::hex("#a3005a");
        let mut base = Figure::new(4.0, 3.0).theme(Theme::press());
        base.axes(0).line(&[0.0, 1.0], &[0.0, 1.0]);
        base.axes(0)
            .annotate_offset(0.5, 0.5, 0.0, 0.0, "peak")
            .color(accent);
        let base_pos = find_text_by_color(&base.scene().primitives, accent).unwrap();
        let mut shifted = Figure::new(4.0, 3.0).theme(Theme::press());
        shifted.axes(0).line(&[0.0, 1.0], &[0.0, 1.0]);
        shifted
            .axes(0)
            .annotate_offset(0.5, 0.5, 12.0, -8.0, "peak")
            .color(accent);
        let shifted_pos = find_text_by_color(&shifted.scene().primitives, accent).unwrap();
        assert!((shifted_pos.0 - base_pos.0 - 12.0).abs() < 1e-9);
        assert!((shifted_pos.1 - base_pos.1 + 8.0).abs() < 1e-9);
        let svg = shifted.svg();
        assert!(svg.contains("peak"));
        assert!(svg.contains("#a3005a"));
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
        axes.draw(prepared, &mut scene, &Theme::paper());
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

    fn heatmap_axes() -> Axes {
        let mut axes = Axes::new();
        axes.heatmap(
            &[0.0, 1.0, 2.0],
            &[0.0, 1.0],
            &[vec![0.0, 1.0, 2.0], vec![3.0, 4.0, 5.0]],
        );
        axes
    }

    #[test]
    fn colorbar_is_opt_in_and_reserves_the_right_strip() {
        let theme = Theme::paper();
        let cell = Rect::new(0.0, 0.0, 400.0, 280.0);
        let mut axes = heatmap_axes();
        let plain = axes.prepare(cell, &theme).expect("plain panel fits");
        assert!(plain.colorbar.is_none());
        axes.colorbar();
        let with = axes.prepare(cell, &theme).expect("colour-bar panel fits");
        let colorbar = with.colorbar.as_ref().expect("colour bar is present");
        assert!(with.panel.right() < plain.panel.right());
        assert!((colorbar.bar.y - with.panel.y).abs() < 1e-12);
        assert!((colorbar.bar.h - with.panel.h).abs() < 1e-12);
        assert!(colorbar.bar.x >= with.panel.right());
        assert_eq!(
            colorbar.scale.domain,
            axes.layers()[0].color_range().unwrap()
        );
        assert_eq!(colorbar.cmap, theme.cmap);
        assert!(colorbar.ticks.len() >= 4);
        for (value, label) in &colorbar.ticks {
            assert_ne!(label.as_str(), "");
            let y = colorbar.scale.forward(*value).expect("tick maps");
            assert!(y >= colorbar.bar.y - 1e-9);
            assert!(y <= colorbar.bar.bottom() + 1e-9);
        }
    }

    #[test]
    fn horizontal_colorbar_shares_panel_width_and_sits_below_axes() {
        let theme = Theme::paper();
        let cell = Rect::new(0.0, 0.0, 420.0, 320.0);
        let mut axes = heatmap_axes();
        axes.set_xlabel("column").set_ylabel("row");
        let plain = axes.prepare(cell, &theme).expect("plain panel fits");

        axes.colorbar_orientation(ColorbarOrientation::Horizontal);
        let prepared = axes
            .prepare(cell, &theme)
            .expect("horizontal bar panel fits");
        let colorbar = prepared.colorbar.as_ref().expect("horizontal colour bar");
        assert_eq!(colorbar.orientation, ColorbarOrientation::Horizontal);
        assert!((prepared.panel.x - plain.panel.x).abs() < 1e-12);
        assert!((prepared.panel.right() - plain.panel.right()).abs() < 1e-12);
        assert!(
            prepared.panel.bottom() < plain.panel.bottom(),
            "the bar reserves height below the panel"
        );
        assert!((colorbar.bar.x - prepared.panel.x).abs() < 1e-12);
        assert!((colorbar.bar.right() - prepared.panel.right()).abs() < 1e-12);
        assert!((colorbar.bar.h - 9.0).abs() < 1e-12);
        let (_, _, xlabel_descent) = text_metrics("column", theme.face, theme.label_size);
        let xlabel_baseline =
            prepared.panel.bottom() + theme.tick_len + theme.tick_size * 2.4 + theme.label_size;
        assert!(
            colorbar.bar.y > xlabel_baseline + xlabel_descent,
            "the horizontal bar sits below the x label"
        );
        assert_eq!(
            colorbar.scale.domain,
            axes.layers()[0].color_range().unwrap()
        );
        let (low, high) = colorbar.scale.domain;
        assert!((colorbar.scale.forward(low).unwrap() - colorbar.bar.x).abs() < 1e-9);
        assert!((colorbar.scale.forward(high).unwrap() - colorbar.bar.right()).abs() < 1e-9);
        assert!(colorbar.ticks.len() >= 3);
        let mut previous_x = f64::NEG_INFINITY;
        let mut previous_right = f64::NEG_INFINITY;
        for (value, label) in &colorbar.ticks {
            assert_ne!(label, "");
            let x = colorbar.scale.forward(*value).expect("tick maps");
            assert!(x >= colorbar.bar.x - 1e-9);
            assert!(x <= colorbar.bar.right() + 1e-9);
            assert!(x > previous_x, "ticks must increase left to right");
            let (width, _, _) = text_metrics(label, theme.face, theme.tick_size);
            let left = x - width * 0.5;
            assert!(
                left >= previous_right + 4.0 - 1e-9,
                "tick labels must not overlap: {label}"
            );
            previous_x = x;
            previous_right = x + width * 0.5;
        }
    }

    #[test]
    fn horizontal_colorbar_label_centres_below_ticks_and_reserves_height() {
        let theme = Theme::paper();
        let cell = Rect::new(0.0, 0.0, 420.0, 340.0);
        let mut bare_axes = heatmap_axes();
        bare_axes.colorbar_orientation(ColorbarOrientation::Horizontal);
        let bare = bare_axes
            .prepare(cell, &theme)
            .expect("bare horizontal bar fits");

        let mut axes = heatmap_axes();
        axes.colorbar_label("Temperature (K)");
        axes.colorbar_orientation(ColorbarOrientation::Horizontal);
        let prepared = axes.prepare(cell, &theme).expect("labelled bar fits");
        let colorbar = prepared.colorbar.as_ref().expect("colour bar");
        let label = colorbar.label.as_ref().expect("label");
        assert_eq!(label.text, "Temperature (K)");
        assert!(
            prepared.panel.bottom() < bare.panel.bottom(),
            "the label must claim height"
        );
        assert!((colorbar.bar.w - prepared.panel.w).abs() < 1e-12);
        assert!((label.x - colorbar.bar.center_x()).abs() < 1e-12);
        let (_, ascent, descent) = text_metrics(&label.text, theme.face, theme.label_size);
        let mut tick_ascent = 0.0_f64;
        let mut tick_descent = 0.0_f64;
        for (_, text) in &colorbar.ticks {
            let (_, ascent, descent) = text_metrics(text, theme.face, theme.tick_size);
            tick_ascent = tick_ascent.max(ascent);
            tick_descent = tick_descent.max(descent);
        }
        let tick_bottom =
            colorbar.bar.bottom() + theme.tick_len + TICK_PAD + tick_ascent + tick_descent;
        assert!(
            label.y - ascent >= tick_bottom + 6.0 - 1e-9,
            "the label must clear the tick labels"
        );
        assert!(
            label.y + descent <= cell.bottom() + 1e-9,
            "the label must stay inside the cell"
        );
    }

    #[test]
    fn horizontal_colorbar_drops_a_label_that_is_too_wide_or_too_tall() {
        let theme = Theme::paper();
        let cell = Rect::new(0.0, 0.0, 400.0, 300.0);
        let mut bare_axes = heatmap_axes();
        bare_axes.colorbar_orientation(ColorbarOrientation::Horizontal);
        let bare = bare_axes.prepare(cell, &theme).expect("bare bar fits");

        let mut axes = heatmap_axes();
        axes.colorbar_orientation(ColorbarOrientation::Horizontal)
            .colorbar_label("Long label ".repeat(30));
        let wide = axes.prepare(cell, &theme).expect("panel fits");
        let wide_bar = wide.colorbar.as_ref().expect("bar still fits");
        assert!(wide_bar.label.is_none(), "a too-wide label is dropped");
        assert_eq!(wide.panel, bare.panel);
        assert_eq!(wide_bar.bar, bare.colorbar.as_ref().unwrap().bar);

        let mut found = false;
        for height in 80..160 {
            let cell = Rect::new(0.0, 0.0, 300.0, f64::from(height));
            let mut bare_axes = heatmap_axes();
            bare_axes.colorbar_orientation(ColorbarOrientation::Horizontal);
            let bare = bare_axes.prepare(cell, &theme);
            let mut labelled_axes = heatmap_axes();
            labelled_axes
                .colorbar_orientation(ColorbarOrientation::Horizontal)
                .colorbar_label("Temperature (K)");
            let labelled = labelled_axes.prepare(cell, &theme);
            if let (Some(bare), Some(labelled)) = (bare, labelled) {
                if bare.colorbar.is_some()
                    && labelled
                        .colorbar
                        .as_ref()
                        .is_some_and(|bar| bar.label.is_none())
                {
                    found = true;
                    break;
                }
            }
        }
        assert!(
            found,
            "a label that no longer fits must fall back to the bar"
        );
    }

    #[test]
    fn horizontal_colorbar_is_skipped_when_the_panel_is_too_short() {
        let mut axes = heatmap_axes();
        axes.colorbar_orientation(ColorbarOrientation::Horizontal);
        let cell = Rect::new(0.0, 0.0, 400.0, 70.0);
        let prepared = axes
            .prepare(cell, &Theme::paper())
            .expect("the panel still fits without the bar");
        assert!(prepared.colorbar.is_none());
        assert!(prepared.panel.h > 0.0);
    }

    #[test]
    fn colorbar_orientation_targets_the_active_layer() {
        let mut axes = Axes::new();
        axes.heatmap(
            &[0.0, 1.0, 2.0],
            &[0.0, 1.0],
            &[vec![0.0, 1.0, 2.0], vec![3.0, 4.0, 5.0]],
        );
        axes.contour(
            &[0.0, 1.0, 2.0],
            &[0.0, 1.0],
            &[vec![0.0, 1.0, 2.0], vec![3.0, 4.0, 5.0]],
            &[1.0, 3.0],
        );
        axes.layers_mut()[1].colorbar();
        axes.colorbar_orientation(ColorbarOrientation::Horizontal);
        assert_eq!(
            axes.layers()[0].colorbar_orientation,
            ColorbarOrientation::Vertical
        );
        assert_eq!(
            axes.layers()[1].colorbar_orientation,
            ColorbarOrientation::Horizontal
        );
        let prepared = axes
            .prepare(Rect::new(0.0, 0.0, 400.0, 300.0), &Theme::paper())
            .expect("panel fits");
        assert_eq!(
            prepared.colorbar.unwrap().orientation,
            ColorbarOrientation::Horizontal
        );

        let mut fresh = heatmap_axes();
        fresh.colorbar_orientation(ColorbarOrientation::Horizontal);
        assert!(fresh.layers()[0].colorbar);
        assert_eq!(
            fresh.layers()[0].colorbar_orientation,
            ColorbarOrientation::Horizontal
        );
    }

    #[test]
    fn horizontal_log_colorbar_uses_log_scale_and_thins_decades() {
        let mut axes = Axes::new();
        axes.heatmap(
            &[0.0, 1.0, 2.0],
            &[0.0, 1.0],
            &[vec![1.0, 10.0, 100.0], vec![10.0, 100.0, 1000.0]],
        );
        axes.layers_mut()[0]
            .cmap(crate::ColorMap::Magma)
            .color_norm(crate::ColorNorm::Log);
        axes.colorbar_orientation(ColorbarOrientation::Horizontal);
        let prepared = axes
            .prepare(Rect::new(0.0, 0.0, 420.0, 280.0), &Theme::paper())
            .expect("panel fits");
        let colorbar = prepared.colorbar.as_ref().expect("log colour bar");
        assert_eq!(colorbar.cmap, crate::ColorMap::Magma);
        assert_eq!(colorbar.scale.kind, ScaleKind::Log10);
        assert_eq!(colorbar.scale.domain, (1.0, 1000.0));
        let values: Vec<f64> = colorbar.ticks.iter().map(|(value, _)| *value).collect();
        assert_eq!(values, vec![1.0, 10.0, 100.0, 1000.0]);
        assert!((colorbar.scale.forward(1.0).unwrap() - colorbar.bar.x).abs() < 1e-9);
        assert!((colorbar.scale.forward(1000.0).unwrap() - colorbar.bar.right()).abs() < 1e-9);
        assert!(
            (colorbar.scale.forward(10.0).unwrap() - (colorbar.bar.x + colorbar.bar.w / 3.0)).abs()
                < 1e-9
        );

        let mut wide = Axes::new();
        wide.heatmap(
            &[0.0, 1.0],
            &[0.0, 1.0],
            &[vec![1.0e-8, 1.0e8], vec![1.0, 100.0]],
        );
        wide.layers_mut()[0].color_norm(crate::ColorNorm::Log);
        wide.colorbar_orientation(ColorbarOrientation::Horizontal);
        let prepared = wide
            .prepare(Rect::new(0.0, 0.0, 420.0, 280.0), &Theme::paper())
            .expect("wide log panel fits");
        let colorbar = prepared.colorbar.as_ref().expect("wide log bar");
        let values: Vec<f64> = colorbar.ticks.iter().map(|(value, _)| *value).collect();
        assert!(
            (3..=8).contains(&values.len()),
            "wide range must thin to the width budget: {values:?}"
        );
        let gaps: Vec<f64> = values
            .windows(2)
            .map(|pair| (pair[1] / pair[0]).log10().round())
            .collect();
        assert!(gaps.iter().all(|gap| *gap >= 2.0), "{values:?}");
        assert!(
            gaps.iter().all(|gap| (gap - gaps[0]).abs() < 1e-9),
            "decade spacing must be uniform: {values:?}"
        );
        for value in values {
            let x = colorbar.scale.forward(value).expect("tick maps");
            assert!(x >= colorbar.bar.x - 1e-9);
            assert!(x <= colorbar.bar.right() + 1e-9);
        }
    }

    #[test]
    fn colorbar_label_widens_the_strip_and_clears_the_ticks() {
        let theme = Theme::paper();
        let cell = Rect::new(0.0, 0.0, 440.0, 300.0);
        let mut bare_axes = heatmap_axes();
        bare_axes.colorbar();
        let bare = bare_axes
            .prepare(cell, &theme)
            .expect("bare colour bar fits");

        let mut axes = heatmap_axes();
        axes.colorbar_label("Temperature (K)");
        let prepared = axes.prepare(cell, &theme).expect("labelled bar fits");
        let colorbar = prepared.colorbar.as_ref().expect("colour bar");
        let label = colorbar.label.as_ref().expect("label");
        assert_eq!(label.text, "Temperature (K)");
        assert!(
            prepared.panel.right() < bare.panel.right(),
            "the label must claim width"
        );
        assert!((colorbar.bar.h - bare.colorbar.as_ref().unwrap().bar.h).abs() < 1e-12);

        let tick_right = colorbar
            .ticks
            .iter()
            .map(|(_, text)| text_width(text, theme.face, theme.tick_size))
            .fold(0.0_f64, f64::max)
            + colorbar.bar.right()
            + theme.tick_len
            + TICK_PAD;
        let (_, ascent, descent) = text_metrics(&label.text, theme.face, theme.label_size);
        assert!(
            label.x - ascent > tick_right,
            "the label must clear the tick labels"
        );
        assert!(
            label.x + descent <= cell.right() - 6.0 + 1e-9,
            "the label must stay in the strip"
        );
        assert!((label.y - colorbar.bar.center_y()).abs() < 1e-12);
    }

    #[test]
    fn colorbar_label_taller_than_the_panel_is_dropped() {
        let theme = Theme::paper();
        let cell = Rect::new(0.0, 0.0, 400.0, 280.0);
        let mut bare_axes = heatmap_axes();
        bare_axes.colorbar();
        let bare = bare_axes.prepare(cell, &theme).expect("bare bar fits");

        let mut axes = heatmap_axes();
        axes.colorbar_label("Long label ".repeat(30));
        let prepared = axes.prepare(cell, &theme).expect("panel fits");
        let colorbar = prepared.colorbar.as_ref().expect("bar still fits");
        assert!(colorbar.label.is_none(), "the long label must be dropped");
        assert_eq!(prepared.panel, bare.panel);
        assert_eq!(colorbar.bar, bare.colorbar.as_ref().unwrap().bar);
    }

    #[test]
    fn narrow_panel_falls_back_to_an_unlabelled_bar() {
        let theme = Theme::paper();
        let mut found = false;
        for width in 60..200 {
            let cell = Rect::new(0.0, 0.0, f64::from(width), 200.0);
            let mut bare_axes = heatmap_axes();
            bare_axes.colorbar();
            let bare = bare_axes.prepare(cell, &theme);
            let mut labelled_axes = heatmap_axes();
            labelled_axes.colorbar_label("Temperature (K)");
            let labelled = labelled_axes.prepare(cell, &theme);
            if let (Some(bare), Some(labelled)) = (bare, labelled) {
                if bare.colorbar.is_some()
                    && labelled
                        .colorbar
                        .as_ref()
                        .is_some_and(|bar| bar.label.is_none())
                {
                    found = true;
                    break;
                }
            }
        }
        assert!(
            found,
            "a label that no longer fits must fall back to the bar"
        );
    }

    #[test]
    fn colorbar_label_is_optional_and_empty_clears_it() {
        let theme = Theme::paper();
        let cell = Rect::new(0.0, 0.0, 400.0, 280.0);
        let mut bare_axes = heatmap_axes();
        bare_axes.colorbar();
        let bare = bare_axes.prepare(cell, &theme).expect("bare bar fits");

        let mut empty_axes = heatmap_axes();
        empty_axes.colorbar_label("Counts");
        empty_axes.colorbar_label("   ");
        let empty = empty_axes.prepare(cell, &theme).expect("empty bar fits");
        assert!(bare.colorbar.as_ref().unwrap().label.is_none());
        assert!(empty.colorbar.as_ref().unwrap().label.is_none());
        assert_eq!(empty.panel, bare.panel);
        assert_eq!(
            empty.colorbar.as_ref().unwrap().bar,
            bare.colorbar.as_ref().unwrap().bar
        );
        assert_eq!(
            empty.colorbar.as_ref().unwrap().ticks,
            bare.colorbar.as_ref().unwrap().ticks
        );
    }

    #[test]
    fn axes_colorbar_label_targets_the_first_flagged_layer() {
        let mut axes = Axes::new();
        axes.heatmap(
            &[0.0, 1.0, 2.0],
            &[0.0, 1.0],
            &[vec![0.0, 1.0, 2.0], vec![3.0, 4.0, 5.0]],
        );
        axes.contour(
            &[0.0, 1.0, 2.0],
            &[0.0, 1.0],
            &[vec![0.0, 1.0, 2.0], vec![3.0, 4.0, 5.0]],
            &[1.0, 3.0],
        );
        axes.layers_mut()[1].colorbar();
        axes.colorbar_label("Counts");
        assert!(axes.layers()[0].colorbar_label.is_none());
        assert_eq!(axes.layers()[1].colorbar_label.as_deref(), Some("Counts"));
        let prepared = axes
            .prepare(Rect::new(0.0, 0.0, 400.0, 280.0), &Theme::paper())
            .expect("panel fits");
        assert_eq!(prepared.colorbar.unwrap().label.unwrap().text, "Counts");
    }

    #[test]
    fn axes_colorbar_chooses_the_first_colour_layer() {
        let mut axes = Axes::new();
        axes.line(&[0.0, 1.0], &[0.0, 1.0]);
        axes.heatmap(
            &[0.0, 1.0, 2.0],
            &[0.0, 1.0],
            &[vec![0.0, 1.0, 2.0], vec![3.0, 4.0, 5.0]],
        );
        axes.contour(
            &[0.0, 1.0, 2.0],
            &[0.0, 1.0],
            &[vec![0.0, 1.0, 2.0], vec![3.0, 4.0, 5.0]],
            &[1.0, 3.0],
        );
        axes.colorbar();
        assert!(
            !axes.layers()[0].colorbar,
            "the flag goes to the first supported layer"
        );
        assert!(axes.layers()[1].colorbar);
        assert!(!axes.layers()[2].colorbar);
        // A second flagged layer must not replace the first one.
        axes.layers_mut()[2].colorbar();
        let prepared = axes
            .prepare(Rect::new(0.0, 0.0, 400.0, 280.0), &Theme::paper())
            .expect("panel fits");
        let colorbar = prepared.colorbar.as_ref().expect("first layer wins");
        assert_eq!(
            colorbar.scale.domain,
            axes.layers()[1].color_range().unwrap(),
            "the heatmap range must win"
        );
        assert_ne!(
            colorbar.scale.domain,
            axes.layers()[2].color_range().unwrap()
        );
    }

    #[test]
    fn colorbar_skips_unusable_layers_for_a_later_one() {
        let mut axes = Axes::new();
        axes.geo_scatter_values(&[geoproj::LonLat::new(0.0, 0.0)], &[1.0, 10.0]);
        axes.heatmap(
            &[0.0, 1.0, 2.0],
            &[0.0, 1.0],
            &[vec![1.0, 1.0, 1.0], vec![1.0, 1.0, 1.0]],
        );
        axes.contour(
            &[0.0, 1.0, 2.0],
            &[0.0, 1.0],
            &[vec![0.0, 1.0, 2.0], vec![3.0, 4.0, 5.0]],
            &[1.0, 3.0],
        );
        axes.colorbar();
        assert!(!axes.layers()[0].colorbar, "unprojected GeoScatter");
        assert!(!axes.layers()[1].colorbar, "constant heatmap");
        assert!(axes.layers()[2].colorbar, "the contour is usable");
        let prepared = axes
            .prepare(Rect::new(0.0, 0.0, 400.0, 280.0), &Theme::paper())
            .expect("panel fits");
        let colorbar = prepared.colorbar.as_ref().expect("contour bar");
        assert_eq!(colorbar.scale.domain, (1.0, 3.0));
    }

    #[test]
    fn automatic_contour_bar_uses_the_level_span() {
        let mut axes = Axes::new();
        axes.contour(
            &[0.0, 1.0, 2.0],
            &[0.0, 1.0],
            &[vec![0.0, 1.0, 2.0], vec![3.0, 4.0, 5.0]],
            &[],
        );
        axes.colorbar();
        let levels = axes.layers()[0]
            .contour_levels()
            .expect("automatic levels resolve");
        assert_eq!(levels.len(), 6);
        let expected = (levels[0], levels[5]);
        assert_eq!(axes.layers()[0].value_range(), Some(expected));
        assert_eq!(axes.layers()[0].color_range(), Some(expected));
        assert!(expected.0 > 0.0 && expected.1 < 5.0, "inside the z range");
        let prepared = axes
            .prepare(Rect::new(0.0, 0.0, 400.0, 280.0), &Theme::paper())
            .expect("panel fits");
        let colorbar = prepared.colorbar.as_ref().expect("contour bar");
        assert_eq!(colorbar.scale.domain, expected);
    }

    #[test]
    fn constant_range_draws_no_colorbar() {
        let mut axes = Axes::new();
        axes.heatmap(&[0.0, 1.0], &[0.0, 1.0], &[vec![1.0, 1.0], vec![1.0, 1.0]]);
        axes.colorbar();
        assert!(
            axes.prepare(Rect::new(0.0, 0.0, 300.0, 200.0), &Theme::paper())
                .expect("panel fits")
                .colorbar
                .is_none()
        );
    }

    #[test]
    fn polar_panel_draws_no_colorbar() {
        for orientation in [
            ColorbarOrientation::Vertical,
            ColorbarOrientation::Horizontal,
        ] {
            let mut axes = heatmap_axes();
            axes.layers_mut()[0].colorbar_orientation(orientation);
            axes.polar();
            assert!(
                axes.prepare(Rect::new(0.0, 0.0, 320.0, 320.0), &Theme::paper())
                    .expect("polar panel fits")
                    .colorbar
                    .is_none()
            );
        }
    }

    #[test]
    fn every_colour_mapped_mark_can_attach_a_colorbar() {
        let theme = Theme::paper();
        let cell = Rect::new(0.0, 0.0, 400.0, 280.0);
        let mut histogram = Axes::new();
        histogram.hist2d(&[0.0, 0.5, 1.0, 1.0], &[0.0, 0.5, 1.0, 1.0], 4, 4);
        histogram.colorbar_label("Count");
        let histogram = histogram.prepare(cell, &theme).expect("hist2d fits");
        assert_eq!(histogram.colorbar.unwrap().label.unwrap().text, "Count");
        let mut hexbin = Axes::new();
        hexbin.hexbin(&[0.0, 0.5, 1.0, 1.0], &[0.0, 0.5, 1.0, 1.0], 6);
        hexbin.colorbar_label("Count");
        let hexbin = hexbin.prepare(cell, &theme).expect("hexbin fits");
        assert_eq!(hexbin.colorbar.unwrap().label.unwrap().text, "Count");
        let mut contour = Axes::new();
        contour.contour(
            &[0.0, 1.0, 2.0],
            &[0.0, 1.0],
            &[vec![0.0, 1.0, 2.0], vec![3.0, 4.0, 5.0]],
            &[1.0, 3.0],
        );
        contour.colorbar_label("Level");
        let contour = contour.prepare(cell, &theme).expect("contour fits");
        assert_eq!(contour.colorbar.unwrap().label.unwrap().text, "Level");
    }

    #[test]
    fn every_colour_mapped_mark_accepts_horizontal_orientation() {
        let theme = Theme::paper();
        let cell = Rect::new(0.0, 0.0, 400.0, 300.0);
        let mut histogram = Axes::new();
        histogram.hist2d(&[0.0, 0.5, 1.0, 1.0], &[0.0, 0.5, 1.0, 1.0], 4, 4);
        let mut hexbin = Axes::new();
        hexbin.hexbin(&[0.0, 0.5, 1.0, 1.0], &[0.0, 0.5, 1.0, 1.0], 6);
        let mut contour = Axes::new();
        contour.contour(
            &[0.0, 1.0, 2.0],
            &[0.0, 1.0],
            &[vec![0.0, 1.0, 2.0], vec![3.0, 4.0, 5.0]],
            &[1.0, 3.0],
        );
        let mut geo = Axes::new();
        geo.geo(GeoProjection::robinson());
        geo.geo_scatter_values(
            &[
                geoproj::LonLat::new(-74.0, 40.7),
                geoproj::LonLat::new(139.7, 35.7),
            ],
            &[1.0, 100.0],
        );
        for mut axes in [heatmap_axes(), histogram, hexbin, contour, geo] {
            axes.colorbar_orientation(ColorbarOrientation::Horizontal);
            let prepared = axes.prepare(cell, &theme).expect("panel fits");
            let colorbar = prepared.colorbar.expect("horizontal bar");
            assert_eq!(colorbar.orientation, ColorbarOrientation::Horizontal);
            assert!((colorbar.bar.x - prepared.panel.x).abs() < 1e-12);
            assert!((colorbar.bar.right() - prepared.panel.right()).abs() < 1e-12);
        }
    }

    #[test]
    fn unsupported_layer_colorbar_is_ignored() {
        let mut axes = Axes::new();
        axes.line(&[0.0, 1.0], &[0.0, 1.0]).colorbar_label("Counts");
        let prepared = axes
            .prepare(Rect::new(0.0, 0.0, 300.0, 200.0), &Theme::paper())
            .expect("line panel fits");
        assert!(prepared.colorbar.is_none());
        axes.colorbar();
        assert!(
            axes.prepare(Rect::new(0.0, 0.0, 300.0, 200.0), &Theme::paper())
                .expect("line panel still fits")
                .colorbar
                .is_none()
        );
    }

    #[test]
    fn colorbar_is_skipped_when_the_panel_cannot_fit() {
        let mut axes = heatmap_axes();
        axes.colorbar();
        let prepared = axes
            .prepare(Rect::new(0.0, 0.0, 60.0, 200.0), &Theme::paper())
            .expect("the panel still fits without the bar");
        assert!(prepared.colorbar.is_none());
    }

    #[test]
    fn log_colorbar_uses_log_scale_and_decade_ticks() {
        let mut axes = Axes::new();
        axes.heatmap(
            &[0.0, 1.0, 2.0],
            &[0.0, 1.0],
            &[vec![1.0, 10.0, 100.0], vec![10.0, 100.0, 1000.0]],
        );
        axes.layers_mut()[0]
            .cmap(crate::ColorMap::Magma)
            .color_norm(crate::ColorNorm::Log);
        axes.colorbar();
        let prepared = axes
            .prepare(Rect::new(0.0, 0.0, 400.0, 280.0), &Theme::paper())
            .expect("panel fits");
        let colorbar = prepared.colorbar.as_ref().expect("log colour bar");
        assert_eq!(colorbar.cmap, crate::ColorMap::Magma);
        assert_eq!(colorbar.scale.kind, ScaleKind::Log10);
        assert_eq!(colorbar.scale.domain, (1.0, 1000.0));
        let values: Vec<f64> = colorbar.ticks.iter().map(|(value, _)| *value).collect();
        assert_eq!(values, vec![1.0, 10.0, 100.0, 1000.0]);
        let labels: Vec<&str> = colorbar
            .ticks
            .iter()
            .map(|(_, label)| label.as_str())
            .collect();
        assert_eq!(labels, vec!["1", "10", "100", "1000"]);
        for value in values {
            let y = colorbar.scale.forward(value).expect("tick maps");
            assert!(
                (y - (colorbar.bar.bottom() - (value.log10() / 3.0) * colorbar.bar.h)).abs() < 1e-9
            );
        }
    }

    #[test]
    fn log_colorbar_skips_a_layer_without_positive_values() {
        let mut axes = Axes::new();
        axes.heatmap(
            &[0.0, 1.0],
            &[0.0, 1.0],
            &[vec![0.0, -1.0], vec![-2.0, 0.0]],
        );
        axes.layers_mut()[0].color_norm(crate::ColorNorm::Log);
        axes.colorbar();
        let prepared = axes
            .prepare(Rect::new(0.0, 0.0, 400.0, 280.0), &Theme::paper())
            .expect("panel still fits");
        assert!(prepared.colorbar.is_none());
    }

    #[test]
    fn wide_log_colorbar_thins_decades_to_the_tick_budget() {
        let mut axes = Axes::new();
        axes.heatmap(
            &[0.0, 1.0],
            &[0.0, 1.0],
            &[vec![1.0e-8, 1.0e8], vec![1.0, 100.0]],
        );
        axes.layers_mut()[0].color_norm(crate::ColorNorm::Log);
        axes.colorbar();
        let prepared = axes
            .prepare(Rect::new(0.0, 0.0, 400.0, 200.0), &Theme::paper())
            .expect("panel fits");
        let colorbar = prepared.colorbar.as_ref().expect("log colour bar");
        let values: Vec<f64> = colorbar.ticks.iter().map(|(value, _)| *value).collect();
        assert!(
            (3..=8).contains(&values.len()),
            "wide range must thin to the tick budget: {values:?}"
        );
        let gaps: Vec<f64> = values
            .windows(2)
            .map(|pair| (pair[1] / pair[0]).log10().round())
            .collect();
        assert!(gaps.iter().all(|gap| *gap >= 2.0), "{values:?}");
        assert!(
            gaps.iter().all(|gap| (gap - gaps[0]).abs() < 1e-9),
            "decade spacing must be uniform: {values:?}"
        );
        assert!(*values.first().unwrap() >= 1.0e-8 * (1.0 - 1e-9));
        assert!(*values.last().unwrap() <= 1.0e8 * (1.0 + 1e-9));
        for value in &values {
            assert!(colorbar.scale.forward(*value).is_some());
        }
    }

    #[test]
    fn error_bars_boxes_and_stream_draw() {
        let theme = Theme::paper();
        let mut axes = Axes::new();
        axes.errorbar(&[1.0, 2.0], &[1.0, 2.0], &[0.2, 0.3]);
        axes.boxplot(&[("a".into(), vec![1.0, 2.0, 3.0, 4.0])]);
        axes.stream(
            &[0.0, 1.0],
            &[("s".into(), vec![1.0, 2.0]), ("t".into(), vec![2.0, 1.0])],
        );
        let prepared = axes
            .prepare(Rect::new(0.0, 0.0, 320.0, 220.0), &theme)
            .unwrap();
        let mut scene = Scene::new(320.0, 220.0);
        axes.draw(prepared, &mut scene, &theme);
        assert!(scene.op_count() > 10);
    }
}
