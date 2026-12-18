//! Figure assembly: page size, subplot grid, suptitle, and the exports.
//!
//! A figure is a description, not a renderer: [`Figure::scene`] lays the panels
//! out and returns the device-space [`Scene`]; [`Figure::svg`] and
//! [`Figure::pdf`] hand that scene to a backend. Because both backends consume
//! the same scene, an SVG and a PDF of one figure agree by construction.
//!
//! ```
//! use plotforge::{Figure, Theme};
//!
//! let mut fig = Figure::new(6.4, 4.0)
//!     .theme(Theme::paper())
//!     .title("Two panels")
//!     .subplots(1, 2);
//! fig.axes(0).line(&[0.0, 1.0, 2.0], &[0.0, 1.0, 4.0]).label("quadratic");
//! fig.axes(0).set_xlabel("$x$").legend(true);
//! fig.axes(1).scatter(&[0.0, 1.0, 2.0], &[2.0, 1.5, 0.5]);
//!
//! let svg = fig.svg();
//! assert!(svg.contains("quadratic"));
//! assert!(fig.pdf().starts_with(b"%PDF-1.4"));
//! ```

use mathtext::{LayoutOptions, render_mixed};

use crate::axes::Axes;
use crate::canvas::{Anchor, Primitive, Rect, Scene};
use crate::pdf;
use crate::svg;
use crate::theme::Theme;

use std::io;
use std::path::Path;

/// Outer page margins in points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Margins {
    /// Space on the left of the plot area.
    pub left: f64,
    /// Space on the right.
    pub right: f64,
    /// Space above the plot area (below which the suptitle sits).
    pub top: f64,
    /// Space below the plot area.
    pub bottom: f64,
}

impl Default for Margins {
    fn default() -> Self {
        Self {
            left: 6.0,
            right: 10.0,
            top: 6.0,
            bottom: 6.0,
        }
    }
}

impl Margins {
    /// Equal margins on every side.
    #[must_use]
    pub fn uniform(value: f64) -> Self {
        let value = if value.is_finite() {
            value.max(0.0)
        } else {
            0.0
        };
        Self {
            left: value,
            right: value,
            top: value,
            bottom: value,
        }
    }
}

/// A page containing one or more axes panels.
#[derive(Clone, Debug)]
pub struct Figure {
    width: f64,
    height: f64,
    theme: Theme,
    title: Option<String>,
    subtitle: Option<String>,
    rows: usize,
    cols: usize,
    axes: Vec<Axes>,
    margins: Margins,
    gutter: (f64, f64),
}

impl Figure {
    /// A figure of `width_in` × `height_in` inches with one empty panel.
    ///
    /// Sizes are clamped to at least half an inch so a typo cannot produce an
    /// empty document.
    ///
    /// ```
    /// use plotforge::Figure;
    /// let fig = Figure::new(4.0, 3.0);
    /// assert!((fig.width() - 288.0).abs() < 1e-9);
    /// assert_eq!(fig.axes_count(), 1);
    /// ```
    #[must_use]
    pub fn new(width_in: f64, height_in: f64) -> Self {
        Self {
            width: inches(width_in),
            height: inches(height_in),
            theme: Theme::paper(),
            title: None,
            subtitle: None,
            rows: 1,
            cols: 1,
            axes: vec![Axes::new()],
            margins: Margins::default(),
            gutter: (16.0, 14.0),
        }
    }

    /// Replace the theme.
    #[must_use]
    pub fn theme(mut self, theme: Theme) -> Self {
        self.theme = theme;
        self
    }

    /// Set the figure (suptitle) text.
    #[must_use]
    pub fn title(mut self, text: impl Into<String>) -> Self {
        self.title = Some(text.into());
        self
    }

    /// Set the figure subtitle, drawn centred below the title.
    ///
    /// The subtitle reserves its own space above the panels, so the titles and
    /// panels never overlap. Without a subtitle the layout is unchanged.
    ///
    /// ```
    /// use plotforge::Figure;
    /// let svg = Figure::new(4.0, 3.0)
    ///     .title("Global temperature")
    ///     .subtitle("Annual mean, 1880–2025")
    ///     .svg();
    /// assert!(svg.contains("Annual mean"));
    /// ```
    #[must_use]
    pub fn subtitle(mut self, text: impl Into<String>) -> Self {
        self.subtitle = Some(text.into());
        self
    }

    /// Set the subplot grid. Existing panels are kept.
    ///
    /// ```
    /// use plotforge::Figure;
    /// let mut fig = Figure::new(5.0, 3.0).subplots(2, 2);
    /// assert_eq!(fig.axes_count(), 4);
    /// fig.axes(3).line(&[0.0, 1.0], &[0.0, 1.0]);
    /// ```
    #[must_use]
    pub fn subplots(mut self, rows: usize, cols: usize) -> Self {
        self.rows = rows.max(1);
        self.cols = cols.max(1);
        let wanted = self.rows * self.cols;
        while self.axes.len() < wanted {
            self.axes.push(Axes::new());
        }
        self
    }

    /// Set the outer margins in points.
    #[must_use]
    pub fn margins(mut self, margins: Margins) -> Self {
        self.margins = margins;
        self
    }

    /// Set the horizontal and vertical gap between panels, in points.
    #[must_use]
    pub fn gutter(mut self, horizontal: f64, vertical: f64) -> Self {
        if horizontal.is_finite() && horizontal >= 0.0 {
            self.gutter.0 = horizontal;
        }
        if vertical.is_finite() && vertical >= 0.0 {
            self.gutter.1 = vertical;
        }
        self
    }

    /// Panel `index`, creating it (and any gaps) when it does not exist yet.
    ///
    /// Out-of-range indices grow the figure instead of panicking, which keeps
    /// `fig.axes(3)` safe in generated code.
    pub fn axes(&mut self, index: usize) -> &mut Axes {
        while self.axes.len() <= index {
            self.axes.push(Axes::new());
        }
        // `index` is now in range by construction.
        &mut self.axes[index]
    }

    /// Number of panels.
    #[must_use]
    pub fn axes_count(&self) -> usize {
        self.axes.len()
    }

    /// Page width in points.
    #[must_use]
    pub fn width(&self) -> f64 {
        self.width
    }

    /// Page height in points.
    #[must_use]
    pub fn height(&self) -> f64 {
        self.height
    }

    /// The active theme.
    #[must_use]
    pub fn theme_ref(&self) -> &Theme {
        &self.theme
    }

    /// Lay the figure out and return the device-space scene.
    ///
    /// The scene is built on demand, so it always matches the current axes.
    #[must_use]
    pub fn scene(&self) -> Scene {
        let mut scene = Scene::new(self.width, self.height);
        scene.background = Some(self.theme.background);

        let margins = self.margins;
        let mut area = Rect::new(
            margins.left,
            margins.top,
            (self.width - margins.left - margins.right).max(1.0),
            (self.height - margins.top - margins.bottom).max(1.0),
        );

        if let Some(title) = &self.title {
            let size = (self.theme.title_size * 1.3).max(1.0);
            let baseline = area.y + size;
            scene.push(text(
                self.width * 0.5,
                baseline,
                title,
                size,
                &self.theme,
                self.theme.figure_text,
                Anchor::Middle,
            ));
            let used = size * 1.7;
            area.y += used;
            area.h = (area.h - used).max(1.0);
        }

        if let Some(subtitle) = &self.subtitle {
            let size = (self.theme.title_size * 1.08).max(1.0);
            let baseline = area.y + size * 0.8;
            scene.push(text(
                self.width * 0.5,
                baseline,
                subtitle,
                size,
                &self.theme,
                self.theme.axis_text,
                Anchor::Middle,
            ));
            let used = size * 1.55;
            area.y += used;
            area.h = (area.h - used).max(1.0);
        }

        let count = self.axes.len();
        let mut rows = self.rows.max(1);
        let cols = self.cols.max(1);
        while rows * cols < count {
            rows += 1;
        }

        let cell_w = (area.w - self.gutter.0 * (cols.saturating_sub(1)) as f64) / cols as f64;
        let cell_h = (area.h - self.gutter.1 * (rows.saturating_sub(1)) as f64) / rows as f64;
        if !(cell_w.is_finite() && cell_h.is_finite()) || cell_w < 12.0 || cell_h < 12.0 {
            return scene;
        }

        for (index, axes) in self.axes.iter().enumerate() {
            let row = index / cols;
            let col = index % cols;
            let cell = Rect::new(
                area.x + col as f64 * (cell_w + self.gutter.0),
                area.y + row as f64 * (cell_h + self.gutter.1),
                cell_w,
                cell_h,
            );
            if let Some(prepared) = axes.prepare(cell, &self.theme) {
                axes.draw(prepared, &mut scene, &self.theme);
            }
        }

        scene
    }

    /// Render to a standalone SVG document.
    #[must_use]
    pub fn svg(&self) -> String {
        svg::render(&self.scene())
    }

    /// Render to a single-page PDF 1.4 document.
    #[must_use]
    pub fn pdf(&self) -> Vec<u8> {
        pdf::render(&self.scene())
    }

    /// Write the SVG to `path`.
    ///
    /// # Errors
    ///
    /// Returns the underlying I/O error when the file cannot be written.
    pub fn save_svg(&self, path: impl AsRef<Path>) -> io::Result<()> {
        std::fs::write(path, self.svg())
    }

    /// Write the PDF to `path`.
    ///
    /// # Errors
    ///
    /// Returns the underlying I/O error when the file cannot be written.
    pub fn save_pdf(&self, path: impl AsRef<Path>) -> io::Result<()> {
        std::fs::write(path, self.pdf())
    }
}

fn inches(value: f64) -> f64 {
    let value = if value.is_finite() && value > 0.0 {
        value
    } else {
        4.0
    };
    (value * 72.0).max(36.0)
}

fn text(
    x: f64,
    baseline: f64,
    content: &str,
    size: f64,
    theme: &Theme,
    color: crate::color::Color,
    anchor: Anchor,
) -> Primitive {
    let laid = render_mixed(
        content,
        &LayoutOptions {
            font_size: size,
            face: theme.face,
            display: false,
        },
    );
    Primitive::text(x, baseline, &laid, anchor, 0.0, color)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::color::Color;

    #[test]
    fn size_is_in_points_and_clamped() {
        let fig = Figure::new(2.0, 1.0);
        assert!((fig.width() - 144.0).abs() < 1e-9);
        assert!((fig.height() - 72.0).abs() < 1e-9);
        let tiny = Figure::new(0.0, f64::NAN);
        assert!(tiny.width() >= 36.0);
        assert!(tiny.height() >= 36.0);
    }

    #[test]
    fn axes_grow_without_panicking() {
        let mut fig = Figure::new(4.0, 8.0);
        fig.axes(3).line(&[0.0, 1.0], &[0.0, 1.0]);
        assert_eq!(fig.axes_count(), 4);
        let scene = fig.scene();
        assert!(!scene.is_empty());
    }

    #[test]
    fn scene_is_deterministic() {
        let mut fig = Figure::new(4.0, 3.0);
        fig.axes(0)
            .line(&[0.0, 1.0, 2.0], &[0.0, 1.0, 0.0])
            .label("x");
        assert_eq!(fig.svg(), fig.svg());
        assert_eq!(fig.pdf(), fig.pdf());
    }

    #[test]
    fn suptitle_takes_space_at_the_top() {
        let plain = Figure::new(4.0, 3.0).scene();
        let mut titled = Figure::new(4.0, 3.0);
        titled.title = Some("Result".into());
        let with_title = titled.scene();
        assert!(with_title.op_count() > plain.op_count());
    }

    #[test]
    fn subtitle_takes_its_own_space_below_the_title() {
        let plain = Figure::new(4.0, 3.0).title("Result");
        let subtitled = Figure::new(4.0, 3.0).title("Result").subtitle("Detail");
        let plain_scene = plain.scene();
        let subtitle_scene = subtitled.scene();
        assert!(subtitle_scene.op_count() > plain_scene.op_count());
        let svg = subtitled.svg();
        assert!(svg.contains("Detail"));
    }

    #[test]
    fn subplots_layout_all_panels() {
        let mut fig = Figure::new(7.0, 5.0).subplots(2, 2);
        for index in 0..4 {
            fig.axes(index).line(&[0.0, 1.0], &[0.0, 1.0]);
            fig.axes(index).set_title(format!("panel {index}"));
        }
        let svg = fig.svg();
        for index in 0..4 {
            assert!(
                svg.contains(&format!("panel {index}")),
                "missing panel {index}"
            );
        }
    }

    #[test]
    fn empty_figure_still_has_a_frame() {
        let fig = Figure::new(3.0, 2.0);
        assert!(fig.svg().contains("<svg"));
        assert!(fig.scene().op_count() > 0);
    }

    #[test]
    fn theme_background_reaches_the_scene() {
        let fig = Figure::new(3.0, 2.0).theme(Theme::dark());
        assert_eq!(fig.scene().background, Some(Color::rgb(17, 20, 24)));
    }

    #[test]
    fn save_writes_both_formats() {
        let mut fig = Figure::new(3.0, 2.0);
        fig.axes(0).line(&[0.0, 1.0], &[0.0, 1.0]);
        let dir = std::env::temp_dir().join("plotforge-save-test");
        std::fs::create_dir_all(&dir).unwrap();
        let svg_path = dir.join("fig.svg");
        let pdf_path = dir.join("fig.pdf");
        fig.save_svg(&svg_path).unwrap();
        fig.save_pdf(&pdf_path).unwrap();
        let svg_bytes = std::fs::read(&svg_path).unwrap();
        let pdf_bytes = std::fs::read(&pdf_path).unwrap();
        assert!(svg_bytes.starts_with(b"<?xml"));
        assert!(pdf_bytes.starts_with(b"%PDF-1.4"));
    }

    #[test]
    fn nan_data_still_renders() {
        let mut fig = Figure::new(3.0, 2.0);
        fig.axes(0)
            .line(&[0.0, f64::NAN, 2.0], &[0.0, 1.0, f64::INFINITY]);
        let svg = fig.svg();
        assert!(!svg.contains("NaN"));
        assert!(!svg.contains("inf"));
    }
}
