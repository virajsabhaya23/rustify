//! Marks: the data a layer carries, plus its style.
//!
//! A [`Layer`] is one dataset drawn on an [`crate::Axes`]. The data is kept in
//! data units; the axes own the scales, so a layer never needs to know the pixel
//! geometry. That is what lets `set_xlim` after `line(...)` still work.
//!
//! ```text
//! fig.axes(0)
//!     .line(&x, &y).color(Color::hex("#0072B2")).width(1.4).label("fit");
//! ```

use geoproj::LonLat;

use crate::canvas::Dash;
use crate::color::{Color, ColorMap, ColorNorm};
use crate::theme::Theme;

/// Marker shape for scatter layers and legend keys.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Marker {
    /// Filled circle.
    #[default]
    Circle,
    /// Filled square.
    Square,
    /// Filled diamond.
    Diamond,
    /// Filled triangle.
    Triangle,
    /// X-shaped cross.
    Cross,
    /// Plus sign.
    Plus,
    /// Five-pointed star.
    Star,
    /// No marker (line only).
    None,
}

/// How several bar layers share a categorical slot.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BarKind {
    /// Side-by-side bars, one per layer.
    #[default]
    Grouped,
    /// Bars stacked on top of each other, in layer order.
    Stacked,
}

/// How a colour bar is placed relative to its panel.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ColorbarOrientation {
    /// A strip to the right of the panel, shared top to bottom. The default.
    #[default]
    Vertical,
    /// A strip below the panel and its x-axis labels, shared left to right.
    Horizontal,
}

/// Where a step plot places the vertical segment.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum StepWhere {
    /// Vertical segment at the midpoint between samples.
    #[default]
    Mid,
    /// Vertical segment at the left sample (value holds to the right).
    Pre,
    /// Vertical segment at the right sample (value holds to the left).
    Post,
}

/// Optional style overrides. `None` means "use the theme".
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Style {
    /// Line or fill colour.
    pub color: Option<Color>,
    /// Line width in points.
    pub width: Option<f64>,
    /// Overall opacity multiplier, `0.0..=1.0`.
    pub alpha: Option<f64>,
    /// Marker shape.
    pub marker: Option<Marker>,
    /// Marker radius in points.
    pub marker_size: Option<f64>,
    /// Dash pattern.
    pub dash: Option<Dash>,
    /// Legend label; layers without one are not listed.
    pub label: Option<String>,
    /// Fill opacity for ribbons, bars, boxes, violins and streams.
    pub fill_alpha: Option<f64>,
}

impl Style {
    /// Set the colour.
    #[must_use]
    pub fn color(mut self, color: Color) -> Self {
        self.color = Some(color);
        self
    }

    /// Set the line width.
    #[must_use]
    pub fn width(mut self, width: f64) -> Self {
        self.width = shape_factor(width);
        self
    }

    /// Set the opacity multiplier.
    #[must_use]
    pub fn alpha(mut self, alpha: f64) -> Self {
        self.alpha = Some(alpha.clamp(0.0, 1.0));
        self
    }

    /// Set the marker shape.
    #[must_use]
    pub fn marker(mut self, marker: Marker) -> Self {
        self.marker = Some(marker);
        self
    }

    /// Set the marker radius.
    #[must_use]
    pub fn marker_size(mut self, size: f64) -> Self {
        self.marker_size = Some(shape_factor(size).unwrap_or(2.5));
        self
    }

    /// Set a dash pattern.
    #[must_use]
    pub fn dash(mut self, dash: Dash) -> Self {
        self.dash = Some(dash);
        self
    }

    /// Set the legend label.
    #[must_use]
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// Set the fill opacity.
    #[must_use]
    pub fn fill_alpha(mut self, alpha: f64) -> Self {
        self.fill_alpha = Some(alpha.clamp(0.0, 1.0));
        self
    }
}

/// Keep positive, finite sizes; `None` for nonsense so the theme wins.
fn shape_factor(value: f64) -> Option<f64> {
    if value.is_finite() && value > 0.0 {
        Some(value)
    } else {
        None
    }
}

/// The geometry of a layer, in data units.
#[derive(Clone, Debug)]
pub enum LayerKind {
    /// A polyline through `(x, y)` samples.
    Line {
        /// X samples.
        x: Vec<f64>,
        /// Y samples.
        y: Vec<f64>,
    },
    /// A point cloud.
    Scatter {
        /// X samples.
        x: Vec<f64>,
        /// Y samples.
        y: Vec<f64>,
    },
    /// A step plot through `(x, y)` samples.
    Step {
        /// X samples.
        x: Vec<f64>,
        /// Y samples.
        y: Vec<f64>,
        /// Where the vertical segment sits.
        where_: StepWhere,
    },
    /// A filled band between `lo` and `hi`.
    Ribbon {
        /// X samples.
        x: Vec<f64>,
        /// Lower edge.
        lo: Vec<f64>,
        /// Upper edge.
        hi: Vec<f64>,
    },
    /// One band of a stream graph, between `lo` and `hi`.
    Stream {
        /// X samples.
        x: Vec<f64>,
        /// Lower edge.
        lo: Vec<f64>,
        /// Upper edge.
        hi: Vec<f64>,
    },
    /// Symmetric or asymmetric error bars.
    ErrorBar {
        /// X samples.
        x: Vec<f64>,
        /// Y samples.
        y: Vec<f64>,
        /// Lower y error (non-negative).
        yerr_lo: Vec<f64>,
        /// Upper y error (non-negative).
        yerr_hi: Vec<f64>,
        /// Horizontal error, drawn when non-empty.
        xerr: Vec<f64>,
    },
    /// Categorical bars.
    Bar {
        /// Category labels, in slot order.
        labels: Vec<String>,
        /// Bar heights.
        values: Vec<f64>,
        /// Grouped or stacked.
        kind: BarKind,
    },
    /// A histogram of raw values.
    Hist {
        /// Raw samples; non-finite values are dropped.
        values: Vec<f64>,
        /// Requested bin count; `0` selects Freedman–Diaconis.
        bins: usize,
    },
    /// A 2D histogram of paired samples.
    Hist2d {
        /// X samples.
        x: Vec<f64>,
        /// Y samples.
        y: Vec<f64>,
        /// Requested x bin count; `0` selects Freedman–Diaconis.
        bins_x: usize,
        /// Requested y bin count; `0` selects Freedman–Diaconis.
        bins_y: usize,
    },
    /// Hexagonal binning of paired samples.
    HexBin {
        /// X samples.
        x: Vec<f64>,
        /// Y samples.
        y: Vec<f64>,
        /// Hexagon columns; `0` selects the matplotlib default of 100.
        gridsize: usize,
    },
    /// Box-and-whisker plots, one per group.
    Box {
        /// `(label, samples)` pairs.
        groups: Vec<(String, Vec<f64>)>,
    },
    /// Kernel-density violins, one per group.
    Violin {
        /// `(label, samples)` pairs.
        groups: Vec<(String, Vec<f64>)>,
    },
    /// A coloured cell grid.
    Heatmap {
        /// Column coordinates.
        x: Vec<f64>,
        /// Row coordinates, ascending.
        y: Vec<f64>,
        /// `z[row][col]` values.
        z: Vec<Vec<f64>>,
        /// Lower colour limit; `None` uses the data minimum.
        vmin: Option<f64>,
        /// Upper colour limit; `None` uses the data maximum.
        vmax: Option<f64>,
        /// Colour map override.
        cmap: Option<ColorMap>,
    },
    /// Marching-squares contours of a grid.
    Contour {
        /// Column coordinates.
        x: Vec<f64>,
        /// Row coordinates, ascending.
        y: Vec<f64>,
        /// `z[row][col]` values.
        z: Vec<Vec<f64>>,
        /// Explicit levels; empty selects six evenly spaced levels.
        levels: Vec<f64>,
        /// Colour map override.
        cmap: Option<ColorMap>,
    },
    /// A horizontal reference line at `y`.
    HLine {
        /// Y position in data units.
        y: f64,
    },
    /// A vertical reference line at `x`.
    VLine {
        /// X position in data units.
        x: f64,
    },
    /// A text annotation anchored at a data position.
    Annotate {
        /// Anchor x.
        x: f64,
        /// Anchor y.
        y: f64,
        /// Text, with `$…$` math allowed.
        text: String,
        /// Offset in points.
        dx: f64,
        /// Offset in points.
        dy: f64,
    },
    /// Geographic polylines, projected by the axes.
    GeoLine {
        /// One entry per polyline, in degrees.
        lines: Vec<Vec<LonLat>>,
    },
    /// Geographic points, projected by the axes.
    GeoScatter {
        /// Points in degrees.
        points: Vec<LonLat>,
        /// Optional values used to colour the points.
        values: Vec<f64>,
    },
}

impl LayerKind {
    /// Whether this mark has polar geometry. Only lines, points and steps do;
    /// filled, categorical and geographic marks are skipped in a polar panel.
    #[must_use]
    pub(crate) fn supports_polar(&self) -> bool {
        matches!(
            self,
            LayerKind::Line { .. } | LayerKind::Scatter { .. } | LayerKind::Step { .. }
        )
    }
}

/// A dataset plus its style.
#[derive(Clone, Debug)]
pub struct Layer {
    pub(crate) kind: LayerKind,
    pub(crate) style: Style,
    pub(crate) index: usize,
    /// Whether this layer asked for a colour bar.
    pub(crate) colorbar: bool,
    /// Optional colour-bar label; units are part of the string.
    pub(crate) colorbar_label: Option<String>,
    /// Where the colour bar sits relative to the panel.
    pub(crate) colorbar_orientation: ColorbarOrientation,
    /// Optional per-layer colour map override.
    pub(crate) cmap: Option<ColorMap>,
    /// How this layer maps values to colour.
    pub(crate) color_norm: ColorNorm,
}

impl Layer {
    pub(crate) fn new(kind: LayerKind, index: usize) -> Self {
        Self {
            kind,
            style: Style::default(),
            index,
            colorbar: false,
            colorbar_label: None,
            colorbar_orientation: ColorbarOrientation::Vertical,
            cmap: None,
            color_norm: ColorNorm::Linear,
        }
    }

    /// The layer geometry.
    #[must_use]
    pub fn kind(&self) -> &LayerKind {
        &self.kind
    }

    /// The style overrides.
    #[must_use]
    pub fn style(&self) -> &Style {
        &self.style
    }

    /// Set the colour.
    pub fn color(&mut self, color: Color) -> &mut Self {
        self.style.color = Some(color);
        self
    }

    /// Set the line width in points.
    pub fn width(&mut self, width: f64) -> &mut Self {
        self.style.width = shape_factor(width);
        self
    }

    /// Set the opacity multiplier.
    pub fn alpha(&mut self, alpha: f64) -> &mut Self {
        self.style.alpha = Some(alpha.clamp(0.0, 1.0));
        self
    }

    /// Set the marker shape.
    pub fn marker(&mut self, marker: Marker) -> &mut Self {
        self.style.marker = Some(marker);
        self
    }

    /// Set the marker radius in points.
    pub fn marker_size(&mut self, size: f64) -> &mut Self {
        self.style.marker_size = shape_factor(size);
        self
    }

    /// Set a dash pattern.
    pub fn dash(&mut self, dash: Dash) -> &mut Self {
        self.style.dash = Some(dash);
        self
    }

    /// Set the legend label.
    pub fn label(&mut self, label: impl Into<String>) -> &mut Self {
        self.style.label = Some(label.into());
        self
    }

    /// Set the fill opacity.
    pub fn fill_alpha(&mut self, alpha: f64) -> &mut Self {
        self.style.fill_alpha = Some(alpha.clamp(0.0, 1.0));
        self
    }

    /// Draw a colour bar for this layer's value range.
    ///
    /// Heatmap, 2D-histogram, hexbin, contour and value-coloured
    /// geographic-scatter layers support a bar; other layers ignore the flag.
    /// An axes draws one bar, from the first flagged layer that supports it.
    /// The bar is vertical by default; call [`Layer::colorbar_orientation`]
    /// to place it horizontally. A layer whose range has no width,
    /// value-coloured geographic scatter on an axes without a projection, a
    /// panel too small for the strip, or a polar panel draws no bar. Call
    /// [`Layer::colorbar_label`] to add a label. The bar is off by default, so
    /// figures that do not ask for one are unchanged.
    ///
    /// ```
    /// use plotforge::Figure;
    /// let mut fig = Figure::new(4.0, 2.5);
    /// fig.axes(0)
    ///     .heatmap(&[0.0, 1.0, 2.0], &[0.0, 1.0], &[vec![0.0, 1.0, 2.0], vec![2.0, 1.0, 0.0]])
    ///     .colorbar();
    /// assert!(fig.svg().contains("<svg"));
    /// ```
    pub fn colorbar(&mut self) -> &mut Self {
        self.colorbar = true;
        self
    }

    /// Place the colour bar vertically or horizontally and turn it on.
    ///
    /// The default is [`ColorbarOrientation::Vertical`]. A vertical bar sits in
    /// a strip to the right of the panel; a horizontal bar sits in a strip
    /// below the panel and its x-axis labels. Calling this method turns the bar
    /// on, like [`Layer::colorbar`]. Unsupported layers and polar panels draw
    /// no bar.
    ///
    /// ```
    /// use plotforge::{ColorbarOrientation, Figure};
    /// let mut fig = Figure::new(4.0, 2.5);
    /// fig.axes(0)
    ///     .heatmap(&[0.0, 1.0, 2.0], &[0.0, 1.0], &[vec![0.0, 1.0, 2.0], vec![2.0, 1.0, 0.0]])
    ///     .colorbar_orientation(ColorbarOrientation::Horizontal);
    /// assert!(fig.svg().contains("<svg"));
    /// ```
    pub fn colorbar_orientation(&mut self, orientation: ColorbarOrientation) -> &mut Self {
        self.colorbar = true;
        self.colorbar_orientation = orientation;
        self
    }

    /// Whether this layer can draw a colour bar on an axes.
    ///
    /// Supported layers need a finite range with non-zero width; a
    /// `GeoScatter` also needs an active geographic projection. Unvalued
    /// scatter and unsupported marks return false.
    #[must_use]
    pub(crate) fn supports_colorbar(&self, has_geo: bool) -> bool {
        let supported = match &self.kind {
            LayerKind::Heatmap { .. }
            | LayerKind::Hist2d { .. }
            | LayerKind::HexBin { .. }
            | LayerKind::Contour { .. } => true,
            LayerKind::GeoScatter { .. } => has_geo,
            _ => false,
        };
        if !supported {
            return false;
        }
        let Some((low, high)) = self.color_range() else {
            return false;
        };
        low.is_finite() && high.is_finite() && high - low > 1e-12
    }

    /// Whether this layer contributes the axes colour bar.
    pub(crate) fn colorbar_active(&self, has_geo: bool) -> bool {
        self.colorbar && self.supports_colorbar(has_geo)
    }

    /// Draw a colour bar with an optional label.
    ///
    /// The label may include units, for example `"Temperature (K)"`. For a
    /// vertical bar it is rotated and placed to the right of the tick labels;
    /// for a horizontal bar it is centred below the tick labels. Calling this
    /// method turns the bar on; an empty or whitespace-only label clears the
    /// label but keeps the bar. A label that does not fit is omitted; the bar
    /// remains when it fits without the label.
    ///
    /// ```
    /// use plotforge::Figure;
    /// let mut fig = Figure::new(4.0, 2.5);
    /// fig.axes(0)
    ///     .heatmap(&[0.0, 1.0, 2.0], &[0.0, 1.0], &[vec![0.0, 1.0, 2.0], vec![2.0, 1.0, 0.0]])
    ///     .colorbar_label("Temperature (K)");
    /// assert!(fig.svg().contains("Temperature"));
    /// ```
    pub fn colorbar_label(&mut self, label: impl Into<String>) -> &mut Self {
        let label = label.into();
        self.colorbar = true;
        self.colorbar_label = (!label.trim().is_empty()).then_some(label);
        self
    }

    /// Set the colour map for this layer's colour-mapped data.
    ///
    /// Applies to heatmap, 2D-histogram, hexbin, contour and value-coloured
    /// geographic-scatter layers; an unvalued `GeoScatter` and other marks
    /// ignore it. A colour bar attached to the layer uses the same map.
    ///
    /// ```
    /// use plotforge::{ColorMap, Figure};
    /// let mut fig = Figure::new(4.0, 2.5);
    /// fig.axes(0)
    ///     .heatmap(
    ///         &[0.0, 1.0, 2.0],
    ///         &[0.0, 1.0],
    ///         &[vec![1.0, 2.0, 3.0], vec![4.0, 5.0, 6.0]],
    ///     )
    ///     .cmap(ColorMap::Magma)
    ///     .colorbar();
    /// assert!(fig.svg().contains("<svg"));
    /// ```
    pub fn cmap(&mut self, map: ColorMap) -> &mut Self {
        self.cmap = Some(map);
        self
    }

    /// Set how this layer maps values to colour.
    ///
    /// Applies to heatmap, 2D-histogram, hexbin, contour and value-coloured
    /// geographic-scatter layers; an unvalued `GeoScatter` and other marks
    /// ignore it. [`ColorNorm::Log`] spaces colour by `log10`, skips
    /// non-positive values and uses the smallest positive value as the low
    /// limit, matching matplotlib's `LogNorm`. A colour bar attached to the
    /// layer uses the same norm and draws decade ticks. The default is
    /// [`ColorNorm::Linear`].
    ///
    /// ```
    /// use plotforge::{ColorNorm, Figure};
    /// let mut fig = Figure::new(4.0, 2.5);
    /// fig.axes(0)
    ///     .heatmap(
    ///         &[0.0, 1.0, 2.0],
    ///         &[0.0, 1.0],
    ///         &[vec![1.0, 10.0, 100.0], vec![10.0, 100.0, 1000.0]],
    ///     )
    ///     .color_norm(ColorNorm::Log)
    ///     .colorbar();
    /// assert!(fig.svg().contains("<svg"));
    /// ```
    pub fn color_norm(&mut self, norm: ColorNorm) -> &mut Self {
        self.color_norm = norm;
        self
    }

    /// Whether this layer contributes a legend entry.
    #[must_use]
    pub fn legend_label(&self) -> Option<&str> {
        self.style.label.as_deref()
    }

    /// Data bounds as `(x0, x1, y0, y1)`, when the layer has finite data.
    #[must_use]
    #[allow(clippy::too_many_lines)]
    pub fn bounds(&self) -> Option<(f64, f64, f64, f64)> {
        match &self.kind {
            LayerKind::Line { x, y }
            | LayerKind::Scatter { x, y }
            | LayerKind::Step { x, y, .. } => xy_bounds(x, y),
            LayerKind::Ribbon { x, lo, hi } | LayerKind::Stream { x, lo, hi } => {
                let (x0, x1, mut y0, mut y1) = xy_bounds(x, lo)?;
                for value in hi.iter().filter(|v| v.is_finite()) {
                    y0 = y0.min(*value);
                    y1 = y1.max(*value);
                }
                Some((x0, x1, y0, y1))
            }
            LayerKind::ErrorBar {
                x,
                y,
                yerr_lo,
                yerr_hi,
                xerr,
            } => {
                let (x0, x1, mut y0, mut y1) = xy_bounds(x, y)?;
                for (index, value) in y.iter().enumerate() {
                    if !value.is_finite() {
                        continue;
                    }
                    if let Some(error) = yerr_lo.get(index).filter(|e| e.is_finite()) {
                        y0 = y0.min(value - error);
                    }
                    if let Some(error) = yerr_hi.get(index).filter(|e| e.is_finite()) {
                        y1 = y1.max(value + error);
                    }
                }
                let mut low = x0;
                let mut high = x1;
                for (index, value) in x.iter().enumerate() {
                    if let Some(error) = xerr.get(index).filter(|e| e.is_finite()) {
                        low = low.min(value - error);
                        high = high.max(value + error);
                    }
                }
                Some((low, high, y0, y1))
            }
            LayerKind::Bar { values, .. } => {
                if values.is_empty() {
                    return None;
                }
                let mut y0 = 0.0_f64;
                let mut y1 = 0.0_f64;
                for value in values.iter().filter(|v| v.is_finite()) {
                    y0 = y0.min(*value);
                    y1 = y1.max(*value);
                }
                let n = values.len() as f64;
                Some((-0.5, n - 0.5, y0, y1))
            }
            LayerKind::Hist { values, .. } => {
                let hist = crate::stats::histogram(values, 0);
                if hist.edges.len() < 2 {
                    return None;
                }
                let x0 = hist.edges[0];
                let x1 = hist.edges[hist.edges.len() - 1];
                Some((x0, x1, 0.0, hist.counts.iter().copied().fold(0.0, f64::max)))
            }
            LayerKind::Hist2d {
                x,
                y,
                bins_x,
                bins_y,
            } => {
                let hist = crate::stats::histogram2d(x, y, *bins_x, *bins_y);
                if hist.x_edges.len() < 2 || hist.y_edges.len() < 2 {
                    return None;
                }
                Some((
                    hist.x_edges[0],
                    hist.x_edges[hist.x_edges.len() - 1],
                    hist.y_edges[0],
                    hist.y_edges[hist.y_edges.len() - 1],
                ))
            }
            LayerKind::HexBin { x, y, gridsize } => {
                let bins = crate::stats::hexbin(x, y, *gridsize);
                if bins.centers.is_empty() {
                    return None;
                }
                Some(bins.extent)
            }
            LayerKind::Box { groups } => {
                if groups.is_empty() {
                    return None;
                }
                let mut y0 = f64::INFINITY;
                let mut y1 = f64::NEG_INFINITY;
                for (_, samples) in groups {
                    if let Some(stats) = crate::stats::box_stats(samples) {
                        y0 = y0.min(stats.whisker_low);
                        y1 = y1.max(stats.whisker_high);
                    }
                }
                if !(y0.is_finite() && y1.is_finite()) {
                    return None;
                }
                let n = groups.len() as f64;
                Some((-0.5, n - 0.5, y0, y1))
            }
            LayerKind::Violin { groups } => {
                if groups.is_empty() {
                    return None;
                }
                let mut y0 = f64::INFINITY;
                let mut y1 = f64::NEG_INFINITY;
                for (_, samples) in groups {
                    if let Some((low, high)) = crate::stats::min_max(samples) {
                        y0 = y0.min(low);
                        y1 = y1.max(high);
                    }
                }
                if !(y0.is_finite() && y1.is_finite()) {
                    return None;
                }
                let n = groups.len() as f64;
                Some((-0.5, n - 0.5, y0, y1))
            }
            LayerKind::Heatmap { x, y, z, .. } | LayerKind::Contour { x, y, z, .. } => {
                let mut x0 = f64::INFINITY;
                let mut x1 = f64::NEG_INFINITY;
                let mut y0 = f64::INFINITY;
                let mut y1 = f64::NEG_INFINITY;
                for value in x.iter().filter(|v| v.is_finite()) {
                    x0 = x0.min(*value);
                    x1 = x1.max(*value);
                }
                for value in y.iter().filter(|v| v.is_finite()) {
                    y0 = y0.min(*value);
                    y1 = y1.max(*value);
                }
                let mut zmin = f64::INFINITY;
                let mut zmax = f64::NEG_INFINITY;
                for row in z {
                    for value in row.iter().filter(|v| v.is_finite()) {
                        zmin = zmin.min(*value);
                        zmax = zmax.max(*value);
                    }
                }
                if !(x0.is_finite() && x1.is_finite() && y0.is_finite() && y1.is_finite()) {
                    return None;
                }
                let _ = (zmin, zmax);
                Some((x0, x1, y0, y1))
            }
            LayerKind::HLine { y } => y.is_finite().then_some((f64::NAN, f64::NAN, *y, *y)),
            LayerKind::VLine { x } => x.is_finite().then_some((*x, *x, f64::NAN, f64::NAN)),
            LayerKind::Annotate { x, y, .. } => {
                (x.is_finite() && y.is_finite()).then_some((*x, *x, *y, *y))
            }
            LayerKind::GeoLine { .. } | LayerKind::GeoScatter { .. } => None,
        }
    }

    /// Value range for colour-mapped layers.
    ///
    /// For a contour, this is the first-to-last level span; automatic levels
    /// are resolved from the z range first. For geographic scatter, this is
    /// the finite minimum and maximum of its values.
    #[must_use]
    pub fn value_range(&self) -> Option<(f64, f64)> {
        match &self.kind {
            LayerKind::Heatmap { z, vmin, vmax, .. } => {
                let (low, high) = z_range(z)?;
                Some((vmin.unwrap_or(low), vmax.unwrap_or(high)))
            }
            LayerKind::Contour { .. } => {
                let levels = self.contour_levels()?;
                (levels.len() >= 2).then(|| (levels[0], levels[levels.len() - 1]))
            }
            LayerKind::GeoScatter { values, .. } => {
                let mut low = f64::INFINITY;
                let mut high = f64::NEG_INFINITY;
                for value in values.iter().filter(|v| v.is_finite()) {
                    low = low.min(*value);
                    high = high.max(*value);
                }
                (low.is_finite() && high.is_finite()).then_some((low, high))
            }
            LayerKind::Hist2d {
                x,
                y,
                bins_x,
                bins_y,
            } => count_range(
                crate::stats::histogram2d(x, y, *bins_x, *bins_y)
                    .counts
                    .iter()
                    .flatten(),
            ),
            LayerKind::HexBin { x, y, gridsize } => {
                count_range(crate::stats::hexbin(x, y, *gridsize).counts.iter())
            }
            _ => None,
        }
    }

    /// The colour map this layer paints with, when it carries colour data.
    ///
    /// [`Layer::cmap`] wins over a colour-map field on [`LayerKind`], which in
    /// turn wins over the theme map. An unvalued `GeoScatter` is a flat-colour
    /// mark, so it has no colour map.
    #[must_use]
    pub(crate) fn color_map(&self, theme: &Theme) -> Option<ColorMap> {
        let kind_map = match &self.kind {
            LayerKind::Heatmap { cmap, .. } | LayerKind::Contour { cmap, .. } => *cmap,
            LayerKind::Hist2d { .. } | LayerKind::HexBin { .. } => None,
            LayerKind::GeoScatter { values, .. }
                if values.iter().any(|value| value.is_finite()) =>
            {
                None
            }
            _ => return None,
        };
        Some(self.cmap.or(kind_map).unwrap_or(theme.cmap))
    }

    /// The value range this layer normalises colour over.
    ///
    /// Heatmap, 2D-histogram, hexbin, contour and value-coloured `GeoScatter`
    /// layers return their painted span; other layers return `None`. A linear
    /// norm matches [`Layer::value_range`]. A log norm returns the finite
    /// positive range: non-positive values are excluded, and positive
    /// `vmin`/`vmax` overrides win over the data bounds, matching matplotlib's
    /// `LogNorm` autoscale.
    ///
    /// A contour line and its bar must agree, so the range is the first-to-last
    /// resolved level span (the positive levels under a log norm), not the z
    /// data range.
    ///
    /// ```
    /// use plotforge::{ColorNorm, Figure};
    /// let mut fig = Figure::new(4.0, 2.5);
    /// fig.axes(0)
    ///     .heatmap(&[0.0, 1.0, 2.0], &[0.0], &[vec![0.0, 10.0, 100.0]])
    ///     .color_norm(ColorNorm::Log);
    /// assert_eq!(fig.axes(0).layers()[0].color_range(), Some((10.0, 100.0)));
    /// ```
    #[must_use]
    pub fn color_range(&self) -> Option<(f64, f64)> {
        let supported = matches!(
            self.kind,
            LayerKind::Heatmap { .. }
                | LayerKind::Hist2d { .. }
                | LayerKind::HexBin { .. }
                | LayerKind::Contour { .. }
                | LayerKind::GeoScatter { .. }
        );
        if !supported {
            return None;
        }
        if self.color_norm == ColorNorm::Linear {
            return self.value_range();
        }
        match &self.kind {
            LayerKind::Heatmap { z, vmin, vmax, .. } => {
                let positive = positive_z_range(z);
                let low = vmin
                    .filter(|v| v.is_finite() && *v > 0.0)
                    .or_else(|| positive.map(|range| range.0))?;
                let high = vmax
                    .filter(|v| v.is_finite() && *v > 0.0)
                    .or_else(|| positive.map(|range| range.1))?;
                Some((low, high))
            }
            LayerKind::Hist2d {
                x,
                y,
                bins_x,
                bins_y,
            } => positive_range(
                crate::stats::histogram2d(x, y, *bins_x, *bins_y)
                    .counts
                    .iter()
                    .flatten()
                    .copied(),
            ),
            LayerKind::HexBin { x, y, gridsize } => {
                positive_range(crate::stats::hexbin(x, y, *gridsize).counts.iter().copied())
            }
            LayerKind::Contour { .. } => {
                let levels = self.contour_levels()?;
                positive_range(levels.into_iter())
            }
            LayerKind::GeoScatter { values, .. } => positive_range(values.iter().copied()),
            _ => None,
        }
    }

    /// Resolve contour levels: explicit ones verbatim, or six even levels
    /// inside the z range when fewer than two were given.
    #[must_use]
    pub(crate) fn contour_levels(&self) -> Option<Vec<f64>> {
        let LayerKind::Contour { z, levels, .. } = &self.kind else {
            return None;
        };
        if levels.len() >= 2 {
            return Some(levels.clone());
        }
        let (low, high) = z_range(z)?;
        Some(
            (0..6)
                .map(|k| low + (high - low) * (f64::from(k) + 0.5) / 6.0)
                .collect(),
        )
    }
}

/// The finite positive minimum and maximum of a grid's z values.
fn positive_z_range(z: &[Vec<f64>]) -> Option<(f64, f64)> {
    positive_range(z.iter().flatten().copied())
}

/// The finite positive minimum and maximum of a value stream.
fn positive_range(values: impl Iterator<Item = f64>) -> Option<(f64, f64)> {
    let mut low = f64::INFINITY;
    let mut high = f64::NEG_INFINITY;
    let mut seen = false;
    for value in values.filter(|v| v.is_finite() && *v > 0.0) {
        low = low.min(value);
        high = high.max(value);
        seen = true;
    }
    seen.then_some((low, high))
}

/// The finite minimum and maximum of a grid's z values.
fn z_range(z: &[Vec<f64>]) -> Option<(f64, f64)> {
    let mut low = f64::INFINITY;
    let mut high = f64::NEG_INFINITY;
    for row in z {
        for value in row.iter().filter(|v| v.is_finite()) {
            low = low.min(*value);
            high = high.max(*value);
        }
    }
    (low.is_finite() && high.is_finite()).then_some((low, high))
}

/// The finite minimum and maximum of a colour-mapped count field.
fn count_range<'a>(counts: impl Iterator<Item = &'a f64>) -> Option<(f64, f64)> {
    let mut low = f64::INFINITY;
    let mut high = f64::NEG_INFINITY;
    let mut seen = false;
    for value in counts.copied().filter(|v| v.is_finite()) {
        low = low.min(value);
        high = high.max(value);
        seen = true;
    }
    seen.then_some((low, high))
}

fn xy_bounds(x: &[f64], y: &[f64]) -> Option<(f64, f64, f64, f64)> {
    let (mut x0, mut x1) = (f64::INFINITY, f64::NEG_INFINITY);
    let (mut y0, mut y1) = (f64::INFINITY, f64::NEG_INFINITY);
    for (a, b) in x.iter().zip(y.iter()) {
        if a.is_finite() && b.is_finite() {
            x0 = x0.min(*a);
            x1 = x1.max(*a);
            y0 = y0.min(*b);
            y1 = y1.max(*b);
        }
    }
    if x0.is_finite() && x1.is_finite() && y0.is_finite() && y1.is_finite() {
        Some((x0, x1, y0, y1))
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layer(kind: LayerKind) -> Layer {
        Layer::new(kind, 0)
    }

    #[test]
    fn line_bounds_ignore_non_finite() {
        let l = layer(LayerKind::Line {
            x: vec![0.0, 1.0, f64::NAN, 4.0],
            y: vec![2.0, f64::INFINITY, 3.0, -1.0],
        });
        assert_eq!(l.bounds(), Some((0.0, 4.0, -1.0, 2.0)));
    }

    #[test]
    fn empty_layer_has_no_bounds() {
        assert_eq!(
            layer(LayerKind::Line {
                x: vec![],
                y: vec![]
            })
            .bounds(),
            None
        );
    }

    #[test]
    fn bar_bounds_include_zero_and_slots() {
        let l = layer(LayerKind::Bar {
            labels: vec!["a".into(), "b".into()],
            values: vec![3.0, 5.0],
            kind: BarKind::Grouped,
        });
        assert_eq!(l.bounds(), Some((-0.5, 1.5, 0.0, 5.0)));
    }

    #[test]
    fn error_bars_expand_bounds() {
        let l = layer(LayerKind::ErrorBar {
            x: vec![1.0],
            y: vec![10.0],
            yerr_lo: vec![2.0],
            yerr_hi: vec![3.0],
            xerr: vec![],
        });
        assert_eq!(l.bounds(), Some((1.0, 1.0, 8.0, 13.0)));
    }

    #[test]
    fn style_clamps_nonsense() {
        let mut l = layer(LayerKind::Line {
            x: vec![0.0],
            y: vec![0.0],
        });
        l.width(-2.0).alpha(4.0).marker_size(f64::NAN);
        assert_eq!(l.style().width, None);
        assert_eq!(l.style().alpha, Some(1.0));
        assert_eq!(l.style().marker_size, None);
    }

    #[test]
    fn heatmap_value_range_respects_overrides() {
        let l = layer(LayerKind::Heatmap {
            x: vec![0.0, 1.0],
            y: vec![0.0, 1.0],
            z: vec![vec![1.0, 2.0], vec![3.0, 4.0]],
            vmin: Some(0.0),
            vmax: None,
            cmap: None,
        });
        assert_eq!(l.value_range(), Some((0.0, 4.0)));
    }

    #[test]
    fn log_color_range_uses_only_positive_values() {
        let mut l = layer(LayerKind::Heatmap {
            x: vec![0.0, 1.0],
            y: vec![0.0, 1.0],
            z: vec![vec![0.0, -2.0], vec![10.0, 100.0]],
            vmin: None,
            vmax: None,
            cmap: None,
        });
        assert_eq!(l.value_range(), Some((-2.0, 100.0)));
        assert_eq!(l.color_range(), Some((-2.0, 100.0)));
        l.color_norm(ColorNorm::Log);
        assert_eq!(l.color_range(), Some((10.0, 100.0)));
    }

    #[test]
    fn log_color_range_respects_positive_overrides() {
        let mut ignored = layer(LayerKind::Heatmap {
            x: vec![0.0, 1.0],
            y: vec![0.0, 1.0],
            z: vec![vec![-5.0, 0.0], vec![1.0, 1000.0]],
            vmin: Some(0.0),
            vmax: Some(-2.0),
            cmap: None,
        });
        ignored.color_norm(ColorNorm::Log);
        assert_eq!(ignored.color_range(), Some((1.0, 1000.0)));

        let mut explicit = layer(LayerKind::Heatmap {
            x: vec![0.0, 1.0],
            y: vec![0.0, 1.0],
            z: vec![vec![0.0, 0.0], vec![0.0, 0.0]],
            vmin: Some(2.0),
            vmax: Some(50.0),
            cmap: None,
        });
        explicit.color_norm(ColorNorm::Log);
        assert_eq!(explicit.color_range(), Some((2.0, 50.0)));

        let mut one_sided = layer(LayerKind::Heatmap {
            x: vec![0.0, 1.0],
            y: vec![0.0, 1.0],
            z: vec![vec![1.0, 1000.0], vec![1.0, 1000.0]],
            vmin: Some(10.0),
            vmax: None,
            cmap: None,
        });
        one_sided.color_norm(ColorNorm::Log);
        assert_eq!(one_sided.color_range(), Some((10.0, 1000.0)));
    }

    #[test]
    fn cmap_and_norm_are_per_layer_and_ignored_by_other_marks() {
        let mut line = layer(LayerKind::Line {
            x: vec![0.0],
            y: vec![0.0],
        });
        line.cmap(ColorMap::Magma).color_norm(ColorNorm::Log);
        assert_eq!(line.color_map(&Theme::paper()), None);
        assert_eq!(line.color_range(), None);

        let mut heatmap = layer(LayerKind::Heatmap {
            x: vec![0.0, 1.0],
            y: vec![0.0, 1.0],
            z: vec![vec![1.0, 10.0], vec![100.0, 1000.0]],
            vmin: None,
            vmax: None,
            cmap: Some(ColorMap::Inferno),
        });
        assert_eq!(
            heatmap.color_map(&Theme::paper()),
            Some(ColorMap::Inferno),
            "a per-kind map override must still be honoured"
        );
        heatmap.cmap(ColorMap::Magma).color_norm(ColorNorm::Log);
        assert_eq!(heatmap.color_map(&Theme::paper()), Some(ColorMap::Magma));
        assert_eq!(heatmap.color_range(), Some((1.0, 1000.0)));
    }

    #[test]
    fn geoscatter_color_range_map_and_bar_eligibility() {
        let points = vec![
            geoproj::LonLat::new(0.0, 0.0),
            geoproj::LonLat::new(10.0, 10.0),
            geoproj::LonLat::new(20.0, 20.0),
        ];
        let mut scatter = layer(LayerKind::GeoScatter {
            points,
            values: vec![-2.0, 1.0, 100.0],
        });
        assert_eq!(scatter.value_range(), Some((-2.0, 100.0)));
        assert_eq!(scatter.color_range(), Some((-2.0, 100.0)));
        assert_eq!(
            scatter.color_map(&Theme::paper()),
            Some(Theme::paper().cmap)
        );
        assert!(scatter.supports_colorbar(true));
        assert!(!scatter.supports_colorbar(false), "needs a projection");
        scatter.cmap(ColorMap::Magma).color_norm(ColorNorm::Log);
        assert_eq!(scatter.color_range(), Some((1.0, 100.0)));
        assert_eq!(scatter.color_map(&Theme::paper()), Some(ColorMap::Magma));
        assert!(scatter.supports_colorbar(true));

        let mut non_positive = layer(LayerKind::GeoScatter {
            points: vec![
                geoproj::LonLat::new(0.0, 0.0),
                geoproj::LonLat::new(10.0, 10.0),
            ],
            values: vec![-1.0, 0.0],
        });
        non_positive.color_norm(ColorNorm::Log);
        assert_eq!(non_positive.value_range(), Some((-1.0, 0.0)));
        assert_eq!(non_positive.color_range(), None);
        assert!(!non_positive.supports_colorbar(true));

        let constant = layer(LayerKind::GeoScatter {
            points: vec![geoproj::LonLat::new(0.0, 0.0)],
            values: vec![5.0],
        });
        assert_eq!(constant.color_range(), Some((5.0, 5.0)));
        assert!(!constant.supports_colorbar(true), "zero-width range");

        let non_finite = layer(LayerKind::GeoScatter {
            points: vec![geoproj::LonLat::new(0.0, 0.0)],
            values: vec![f64::NAN],
        });
        assert_eq!(non_finite.color_range(), None);
        assert!(!non_finite.supports_colorbar(true));

        let plain = layer(LayerKind::GeoScatter {
            points: vec![geoproj::LonLat::new(0.0, 0.0)],
            values: vec![],
        });
        assert_eq!(plain.color_range(), None);
        assert_eq!(plain.color_map(&Theme::paper()), None);
        assert!(!plain.supports_colorbar(true));
    }

    #[test]
    fn colorbar_orientation_turns_bar_on_and_defaults_vertical() {
        let mut l = layer(LayerKind::Line {
            x: vec![0.0],
            y: vec![0.0],
        });
        assert_eq!(l.colorbar_orientation, ColorbarOrientation::Vertical);
        assert!(!l.colorbar);
        l.colorbar_orientation(ColorbarOrientation::Horizontal);
        assert!(l.colorbar);
        assert_eq!(l.colorbar_orientation, ColorbarOrientation::Horizontal);
        l.colorbar();
        assert_eq!(
            l.colorbar_orientation,
            ColorbarOrientation::Horizontal,
            "colorbar() must keep the chosen orientation"
        );
    }

    #[test]
    fn legend_label_is_optional() {
        let mut l = layer(LayerKind::Line {
            x: vec![0.0],
            y: vec![0.0],
        });
        assert!(l.legend_label().is_none());
        l.label("fit");
        assert_eq!(l.legend_label(), Some("fit"));
    }
}
