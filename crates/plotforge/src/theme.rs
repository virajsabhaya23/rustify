//! Visual themes.
//!
//! A theme is a plain struct of colours, sizes and switches. The six built-ins
//! cover the styles most papers and reports ask for; anything else is a struct
//! update away:
//!
//! ```
//! use plotforge::{Color, Theme};
//!
//! let mut theme = Theme::paper();
//! theme.axis_text = Color::hex("#333333");
//! theme.grid = None;
//! ```
//!
//! Text sizes are in points at the figure's native size, so a 5-inch figure has
//! 9 pt ticks and a 16-inch poster figure should scale the theme up explicitly.

use mathtext::FontFace;

use crate::color::{Color, ColorMap, OKABE_ITO};

/// Colours, fonts and sizes for a figure.
#[derive(Clone, Debug, PartialEq)]
pub struct Theme {
    /// Page background.
    pub background: Color,
    /// Title and suptitle colour.
    pub figure_text: Color,
    /// Tick and axis-label colour.
    pub axis_text: Color,
    /// Spine and tick-mark colour.
    pub axis_line: Color,
    /// Grid colour; `None` disables the grid.
    pub grid: Option<Color>,
    /// Grid line width.
    pub grid_width: f64,
    /// Spine width.
    pub spine_width: f64,
    /// Panel background; `None` leaves the page background showing.
    pub panel: Option<Color>,
    /// Base font family.
    pub face: FontFace,
    /// Base font size for labels.
    pub base_size: f64,
    /// Figure and axes title size.
    pub title_size: f64,
    /// Axis-label size.
    pub label_size: f64,
    /// Tick-label size.
    pub tick_size: f64,
    /// Legend text size.
    pub legend_size: f64,
    /// Series colours, cycled by layer index.
    pub palette: Vec<Color>,
    /// Default marker radius.
    pub marker_size: f64,
    /// Default line width.
    pub line_width: f64,
    /// Major tick length.
    pub tick_len: f64,
    /// Minor tick length.
    pub minor_tick_len: f64,
    /// Draw the top and right spines.
    pub frame: bool,
    /// Draw a legend background box.
    pub legend_background: Option<Color>,
    /// Draw a legend border.
    pub legend_border: Option<Color>,
    /// Render titles in bold.
    pub title_bold: bool,
    /// Centre axes titles instead of left-aligning them.
    pub title_centered: bool,
    /// Default colour map for heatmaps.
    pub cmap: ColorMap,
}

impl Default for Theme {
    fn default() -> Self {
        Self::paper()
    }
}

impl Theme {
    /// Journal-style serif figure: white, thin rules, no grid, Okabe–Ito.
    #[must_use]
    pub fn paper() -> Self {
        Self {
            background: Color::WHITE,
            figure_text: Color::rgb(20, 20, 20),
            axis_text: Color::rgb(40, 40, 40),
            axis_line: Color::rgb(60, 60, 60),
            grid: None,
            grid_width: 0.4,
            spine_width: 0.6,
            panel: None,
            face: FontFace::Serif,
            base_size: 9.0,
            title_size: 11.0,
            label_size: 9.0,
            tick_size: 8.0,
            legend_size: 8.0,
            palette: OKABE_ITO.to_vec(),
            marker_size: 2.6,
            line_width: 1.2,
            tick_len: 3.0,
            minor_tick_len: 1.6,
            frame: false,
            legend_background: None,
            legend_border: None,
            title_bold: false,
            title_centered: false,
            cmap: ColorMap::Viridis,
        }
    }

    /// Light-grey panel with white grid lines, sans-serif.
    #[must_use]
    pub fn ggplot() -> Self {
        Self {
            background: Color::rgb(235, 235, 235),
            panel: Some(Color::rgb(235, 235, 235)),
            figure_text: Color::rgb(30, 30, 30),
            axis_text: Color::rgb(70, 70, 70),
            axis_line: Color::rgb(120, 120, 120),
            grid: Some(Color::WHITE),
            grid_width: 0.8,
            spine_width: 0.0,
            face: FontFace::SansSerif,
            base_size: 9.5,
            title_size: 11.5,
            label_size: 9.5,
            tick_size: 8.5,
            legend_size: 8.5,
            palette: vec![
                Color::rgb(248, 118, 109),
                Color::rgb(0, 186, 56),
                Color::rgb(97, 156, 255),
                Color::rgb(204, 121, 167),
                Color::rgb(0, 191, 196),
                Color::rgb(230, 159, 0),
            ],
            marker_size: 2.8,
            line_width: 1.1,
            tick_len: 3.0,
            minor_tick_len: 1.6,
            frame: false,
            legend_background: None,
            legend_border: None,
            title_bold: false,
            title_centered: false,
            cmap: ColorMap::Viridis,
        }
    }

    /// Dark background for slides and screens.
    #[must_use]
    pub fn dark() -> Self {
        Self {
            background: Color::rgb(17, 20, 24),
            figure_text: Color::rgb(232, 232, 232),
            axis_text: Color::rgb(210, 210, 210),
            axis_line: Color::rgb(110, 118, 128),
            grid: Some(Color::rgb(44, 50, 58)),
            grid_width: 0.5,
            spine_width: 0.6,
            panel: None,
            face: FontFace::SansSerif,
            base_size: 9.5,
            title_size: 12.0,
            label_size: 9.5,
            tick_size: 8.5,
            legend_size: 8.5,
            palette: vec![
                Color::rgb(86, 180, 233),
                Color::rgb(230, 159, 0),
                Color::rgb(0, 158, 115),
                Color::rgb(240, 228, 66),
                Color::rgb(213, 94, 0),
                Color::rgb(204, 121, 167),
            ],
            marker_size: 2.8,
            line_width: 1.3,
            tick_len: 3.0,
            minor_tick_len: 1.6,
            frame: false,
            legend_background: Some(Color::rgb(24, 28, 33)),
            legend_border: Some(Color::rgb(60, 66, 74)),
            title_bold: true,
            title_centered: false,
            cmap: ColorMap::Cividis,
        }
    }

    /// Minimal: hairlines, no grid, maximum data-to-ink ratio.
    #[must_use]
    pub fn minimal() -> Self {
        Self {
            background: Color::WHITE,
            figure_text: Color::rgb(25, 25, 25),
            axis_text: Color::rgb(70, 70, 70),
            axis_line: Color::rgb(120, 120, 120),
            grid: None,
            grid_width: 0.3,
            spine_width: 0.4,
            panel: None,
            face: FontFace::SansSerif,
            base_size: 9.0,
            title_size: 10.5,
            label_size: 9.0,
            tick_size: 8.0,
            legend_size: 8.0,
            palette: OKABE_ITO.to_vec(),
            marker_size: 2.4,
            line_width: 1.0,
            tick_len: 2.5,
            minor_tick_len: 1.2,
            frame: false,
            legend_background: None,
            legend_border: None,
            title_bold: false,
            title_centered: false,
            cmap: ColorMap::Greys,
        }
    }

    /// Newsroom style: warm paper, red accent, no frame.
    #[must_use]
    pub fn economist() -> Self {
        Self {
            background: Color::rgb(242, 239, 233),
            figure_text: Color::rgb(18, 18, 18),
            axis_text: Color::rgb(60, 60, 60),
            axis_line: Color::rgb(120, 116, 108),
            grid: Some(Color::rgb(214, 210, 202)),
            grid_width: 0.4,
            spine_width: 0.0,
            panel: None,
            face: FontFace::SansSerif,
            base_size: 9.5,
            title_size: 12.5,
            label_size: 9.5,
            tick_size: 8.5,
            legend_size: 8.5,
            palette: vec![
                Color::rgb(227, 18, 11),
                Color::rgb(0, 96, 148),
                Color::rgb(0, 122, 90),
                Color::rgb(232, 119, 34),
                Color::rgb(107, 76, 154),
                Color::rgb(90, 90, 90),
            ],
            marker_size: 2.6,
            line_width: 1.5,
            tick_len: 3.0,
            minor_tick_len: 1.6,
            frame: false,
            legend_background: None,
            legend_border: None,
            title_bold: true,
            title_centered: false,
            cmap: ColorMap::RdBu,
        }
    }

    /// Editorial press figure: sans-serif on white, cool ink, muted grid,
    /// and a colour-blind-safe six-colour palette for direct labels.
    ///
    /// Text is one step larger than [`Theme::paper`], the grid is light enough
    /// to sit behind the data, and the frame is off. Use it for report and
    /// newsroom figures that carry a takeaway title and a subtitle.
    #[must_use]
    pub fn press() -> Self {
        Self {
            background: Color::WHITE,
            figure_text: Color::hex("#131a27"),
            axis_text: Color::hex("#354153"),
            axis_line: Color::hex("#8a96a8"),
            grid: Some(Color::hex("#dce3ec")),
            grid_width: 0.55,
            spine_width: 0.7,
            panel: None,
            face: FontFace::SansSerif,
            base_size: 10.0,
            title_size: 11.5,
            label_size: 9.5,
            tick_size: 8.5,
            legend_size: 8.5,
            palette: vec![
                Color::hex("#1f4e79"),
                Color::hex("#a3005a"),
                Color::hex("#965d0c"),
                Color::hex("#1b7a70"),
                Color::hex("#5f6b7a"),
                Color::hex("#6d4b8a"),
            ],
            marker_size: 2.6,
            line_width: 1.4,
            tick_len: 3.0,
            minor_tick_len: 1.6,
            frame: false,
            legend_background: None,
            legend_border: None,
            title_bold: false,
            title_centered: false,
            cmap: ColorMap::RdBu,
        }
    }

    /// Replace the series palette.
    #[must_use]
    pub fn with_palette(mut self, palette: Vec<Color>) -> Self {
        if !palette.is_empty() {
            self.palette = palette;
        }
        self
    }

    /// Colour for layer `index`, cycling through the palette.
    #[must_use]
    pub fn series_color(&self, index: usize) -> Color {
        if self.palette.is_empty() {
            return Color::BLACK;
        }
        self.palette[index % self.palette.len()]
    }

    /// Font size for tick labels.
    #[must_use]
    pub fn tick_font(&self) -> f64 {
        self.tick_size
    }

    /// Whether a panel background differs from the page background.
    #[must_use]
    pub fn has_panel(&self) -> bool {
        self.panel.is_some_and(|panel| panel != self.background)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_themes_have_readable_contrast() {
        for theme in [
            Theme::paper(),
            Theme::ggplot(),
            Theme::dark(),
            Theme::minimal(),
            Theme::economist(),
            Theme::press(),
        ] {
            let ratio = theme.axis_text.contrast_ratio(theme.background);
            assert!(ratio >= 4.5, "axis text contrast {ratio} in {theme:?}");
        }
    }

    #[test]
    fn press_palette_has_readable_contrast() {
        let theme = Theme::press();
        for (index, color) in theme.palette.iter().enumerate() {
            let ratio = color.contrast_ratio(theme.background);
            assert!(
                ratio >= 4.5,
                "press palette colour {index} contrast {ratio}"
            );
        }
    }

    #[test]
    fn palettes_are_never_empty() {
        for theme in [
            Theme::paper(),
            Theme::ggplot(),
            Theme::dark(),
            Theme::minimal(),
            Theme::economist(),
            Theme::press(),
        ] {
            assert_ne!(theme.palette.len(), 0);
            assert_ne!(theme.series_color(0), theme.series_color(1));
        }
    }

    #[test]
    fn series_colors_cycle() {
        let theme = Theme::paper();
        let n = theme.palette.len();
        assert_eq!(theme.series_color(0), theme.series_color(n));
        assert_eq!(theme.series_color(n + 3), theme.series_color(3));
    }

    #[test]
    fn custom_palette_is_respected() {
        let theme = Theme::paper().with_palette(vec![Color::rgb(1, 2, 3)]);
        assert_eq!(theme.series_color(5), Color::rgb(1, 2, 3));
        let unchanged = Theme::paper().with_palette(Vec::new());
        assert_ne!(unchanged.palette.len(), 0);
    }

    #[test]
    fn default_is_paper() {
        assert_eq!(Theme::default(), Theme::paper());
    }

    #[test]
    fn sizes_are_positive() {
        for theme in [Theme::paper(), Theme::dark()] {
            assert!(theme.base_size > 0.0);
            assert!(theme.tick_len > 0.0);
            assert!(theme.line_width > 0.0);
            assert!(theme.spine_width >= 0.0);
        }
    }
}
