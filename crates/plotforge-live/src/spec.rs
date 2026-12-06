//! Plot specifications: what to draw, from which table columns.
//!
//! Specs are declarative so the document can be cloned, re-rendered per request
//! and diffed in tests. They deliberately carry no styling: the document's
//! theme is a `plotforge` concern.

use crate::table::Table;

/// The `(x, y)` limits a plot resolves to: `(xmin, xmax)` and `(ymin, ymax)`.
pub(crate) type Limits = (Option<(f64, f64)>, Option<(f64, f64)>);

/// The kind of mark a plot draws.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlotKind {
    /// Connected line through `(x, y)`.
    Line,
    /// Unconnected points at `(x, y)`.
    Scatter,
    /// Bars from a categorical or numeric `x` column.
    Bar,
    /// Histogram of the `x` column.
    Hist,
}

/// A declarative plot backed by table columns.
#[derive(Clone, Debug, PartialEq)]
pub struct PlotSpec {
    pub(crate) kind: PlotKind,
    pub(crate) table: String,
    pub(crate) x: String,
    pub(crate) y: Option<String>,
    pub(crate) title: String,
    pub(crate) xlabel: String,
    pub(crate) ylabel: String,
    pub(crate) xlim: Option<(f64, f64)>,
    pub(crate) ylim: Option<(f64, f64)>,
    pub(crate) log_y: bool,
    pub(crate) tip_column: Option<String>,
    pub(crate) bins: usize,
    pub(crate) width_in: f64,
    pub(crate) height_in: f64,
}

impl PlotSpec {
    fn base(kind: PlotKind, table: &str, x: &str, y: Option<&str>) -> Self {
        Self {
            kind,
            table: table.to_string(),
            x: x.to_string(),
            y: y.map(ToString::to_string),
            title: String::new(),
            xlabel: x.to_string(),
            ylabel: y.unwrap_or("").to_string(),
            xlim: None,
            ylim: None,
            log_y: false,
            tip_column: None,
            bins: 20,
            width_in: 6.4,
            height_in: 3.6,
        }
    }

    /// A line plot of `y` against `x`.
    #[must_use]
    pub fn line(table: &str, x: &str, y: &str) -> Self {
        Self::base(PlotKind::Line, table, x, Some(y))
    }

    /// A scatter plot of `y` against `x`.
    #[must_use]
    pub fn scatter(table: &str, x: &str, y: &str) -> Self {
        Self::base(PlotKind::Scatter, table, x, Some(y))
    }

    /// A bar chart of `y` over the categories in `x`.
    #[must_use]
    pub fn bar(table: &str, x: &str, y: &str) -> Self {
        Self::base(PlotKind::Bar, table, x, Some(y))
    }

    /// A histogram of the numeric column `x`.
    #[must_use]
    pub fn hist(table: &str, x: &str) -> Self {
        Self::base(PlotKind::Hist, table, x, None)
    }

    /// Set the plot title.
    #[must_use]
    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.title = title.into();
        self
    }

    /// Set the x-axis label.
    #[must_use]
    pub fn xlabel(mut self, label: impl Into<String>) -> Self {
        self.xlabel = label.into();
        self
    }

    /// Set the y-axis label.
    #[must_use]
    pub fn ylabel(mut self, label: impl Into<String>) -> Self {
        self.ylabel = label.into();
        self
    }

    /// Fix the x limits, disabling zoom on that axis until reset.
    #[must_use]
    pub fn xlim(mut self, lo: f64, hi: f64) -> Self {
        self.xlim = Some((lo.min(hi), lo.max(hi)));
        self
    }

    /// Fix the y limits, disabling zoom on that axis until reset.
    #[must_use]
    pub fn ylim(mut self, lo: f64, hi: f64) -> Self {
        self.ylim = Some((lo.min(hi), lo.max(hi)));
        self
    }

    /// Use a logarithmic y axis.
    #[must_use]
    pub fn log_y(mut self, on: bool) -> Self {
        self.log_y = on;
        self
    }

    /// Use a text column as per-point hover labels.
    #[must_use]
    pub fn tips(mut self, column: &str) -> Self {
        self.tip_column = Some(column.to_string());
        self
    }

    /// Number of histogram bins (ignored by other plot kinds).
    #[must_use]
    pub fn bins(mut self, bins: usize) -> Self {
        self.bins = bins.max(1);
        self
    }

    /// Figure size in inches.
    #[must_use]
    pub fn size(mut self, width_in: f64, height_in: f64) -> Self {
        if width_in.is_finite() && width_in > 0.0 {
            self.width_in = width_in;
        }
        if height_in.is_finite() && height_in > 0.0 {
            self.height_in = height_in;
        }
        self
    }

    /// The kind of mark this spec draws.
    #[must_use]
    pub fn kind(&self) -> PlotKind {
        self.kind
    }

    /// The table this spec reads.
    #[must_use]
    pub fn table(&self) -> &str {
        &self.table
    }

    /// The x column name.
    #[must_use]
    pub fn x(&self) -> &str {
        &self.x
    }

    /// The y column name, if any.
    #[must_use]
    pub fn y(&self) -> Option<&str> {
        self.y.as_deref()
    }

    /// The plot title.
    #[must_use]
    pub fn title_text(&self) -> &str {
        &self.title
    }

    /// Whether zoom should apply to this plot. Fixed limits win over zoom.
    pub(crate) fn effective_limits(
        &self,
        table: &Table,
        zoom: Option<&crate::widgets::WidgetState>,
    ) -> Limits {
        let mut xlim = self.xlim;
        let mut ylim = self.ylim;
        if let Some(state) = zoom {
            if xlim.is_none() {
                xlim = state.f64_pair(crate::widgets::RESERVED_XMIN, crate::widgets::RESERVED_XMAX);
            }
            if ylim.is_none() {
                ylim = state.f64_pair(crate::widgets::RESERVED_YMIN, crate::widgets::RESERVED_YMAX);
            }
        }
        if xlim.is_none() || ylim.is_none() {
            if let Ok((xmin, xmax)) = table.extent(&self.x) {
                if xlim.is_none() && xmin < xmax {
                    xlim = Some((xmin, xmax));
                }
            }
        }
        if ylim.is_none() {
            if let Some(y) = &self.y {
                if let Ok((ymin, ymax)) = table.extent(y) {
                    if ymin < ymax {
                        ylim = Some((ymin, ymax));
                    }
                }
            } else if let Ok((ymin, ymax)) = table.extent(&self.x) {
                if ymin < ymax {
                    ylim = Some((ymin, ymax));
                }
            }
        }
        (xlim, ylim)
    }
}

/// Format a number for a categorical axis label or a tooltip.
pub(crate) fn format_number(value: f64) -> String {
    if !value.is_finite() {
        return "NaN".to_string();
    }
    if value.abs() >= 1e6 || (value != 0.0 && value.abs() < 1e-4) {
        format!("{value:.3e}")
    } else if value.fract() == 0.0 {
        format!("{value:.0}")
    } else {
        let rendered = format!("{value:.3}");
        rendered
            .trim_end_matches('0')
            .trim_end_matches('.')
            .to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builders_set_fields() {
        let spec = PlotSpec::line("t", "x", "y")
            .title("Revenue")
            .xlabel("day")
            .ylabel("USD")
            .log_y(true)
            .size(4.0, 2.0)
            .bins(9);
        assert_eq!(spec.kind(), PlotKind::Line);
        assert_eq!(spec.title_text(), "Revenue");
        assert_eq!(spec.table(), "t");
        assert_eq!(spec.x(), "x");
        assert_eq!(spec.y(), Some("y"));
        assert!((spec.width_in - 4.0).abs() < 1e-12);
        assert_eq!(spec.bins, 9);
    }

    #[test]
    fn limits_are_sorted() {
        let spec = PlotSpec::scatter("t", "x", "y").xlim(10.0, 1.0);
        assert_eq!(spec.xlim, Some((1.0, 10.0)));
    }

    #[test]
    fn invalid_size_is_ignored() {
        let spec = PlotSpec::line("t", "x", "y").size(-1.0, f64::NAN);
        assert!((spec.width_in - 6.4).abs() < 1e-12);
        assert!((spec.height_in - 3.6).abs() < 1e-12);
    }

    #[test]
    fn number_formatting_is_stable() {
        assert_eq!(format_number(3.0), "3");
        assert_eq!(format_number(std::f64::consts::PI), "3.142");
        assert_eq!(format_number(1.0e7), "1.000e7");
        assert_eq!(format_number(f64::NAN), "NaN");
    }
}
