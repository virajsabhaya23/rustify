//! TeX-subset math layout and text metrics for Rust figures.
//!
//! `mathtext` turns strings such as `"$\\frac{\\partial L}{\\partial w}$"` into
//! positioned text runs plus the strokes needed for fraction bars, radicals and
//! accents. It has **no rendering backend and no dependencies**: a plotting crate
//! maps [`PlacedText`] onto its own canvas, which is what lets the same layout
//! drive SVG, PDF or a terminal.
//!
//! # Example
//!
//! ```
//! use mathtext::{render_mixed, LayoutOptions};
//!
//! let laid = render_mixed("Area $\\pi r^2$", &LayoutOptions::default());
//! assert!(laid.width > 0.0);
//! assert!(laid.runs.iter().any(|run| run.text.contains('π')));
//! assert_eq!(laid.runs.len(), 4); // "Area ", "π", "r", "2"
//! ```
//!
//! # What is supported
//!
//! * Greek letters (`\alpha` … `\Omega`), common operators and relations,
//!   arrows, delimiters and large operators (`\sum`, `\prod`, `\int`).
//! * Superscripts, subscripts, `\frac`, `\sqrt`, `\sqrt[n]{…}`, `\hat`,
//!   `\bar`, `\vec`, `\dot`, `\tilde`, and the style commands `\mathrm`,
//!   `\mathbf`, `\mathit`, `\mathsf`, `\mathtt`, `\text`.
//! * `\left…\right` delimiters, sized by scaling the base glyph. A one-line
//!   `(x)` keeps the text size; a fraction gets a taller glyph. This is not
//!   TeX's stacked extension construction, so very tall delimiters are a scaled
//!   glyph rather than a built-up piece (documented limitation).
//! * Spacing commands `\,`, `\;`, `\:`, `\!`, `\quad`, `\qquad`, `~`.
//! * Inline math inside prose, delimited by `$…$`; `\$` is a literal dollar.
//!
//! # What is not supported (by design, in 0.1)
//!
//! * Environments (`\begin{align}`), matrices, colour and font packages.
//!   Unknown commands degrade to literal text and are reported as
//!   [`MathWarning`]s rather than failing.
//! * Full OpenType shaping: metrics come from the built-in Adobe base-14 width
//!   tables, accurate to roughly 3% for ASCII. There is no kerning table and no
//!   ligature substitution, which is invisible at plot-label sizes and wrong for
//!   body text.
//! * Glyph outlines: this crate produces *text runs*, so the backend's font
//!   substitution (and therefore the final glyph shapes) is the backend's
//!   business.
//!
//! # Determinism
//!
//! Layout is pure arithmetic over `f64`; the same input always produces the
//! same runs. Backends are expected to round coordinates when serialising so
//! that golden files are stable.
// Numeric and graphics code: casts are deliberate and bounded by the call site,
// dispatch tables read better as separate arms, and error conditions are
// documented in each function's prose rather than in a repeated `# Errors`
// heading. Everything outside this list is denied in CI.
// See docs/lints.md for the rationale behind each exception.
#![allow(
    clippy::assert_is_empty,
    clippy::manual_assert_eq,
    clippy::match_same_arms,
    clippy::similar_names,
    clippy::single_match_else,
    clippy::struct_excessive_bools
)]

mod layout;
mod parser;
mod symbols;

use std::fmt;

/// Typeface family used for a run.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "snake_case"))]
pub enum FontFace {
    /// Serif face (Times metrics): the default for math.
    #[default]
    Serif,
    /// Sans-serif face (Helvetica metrics).
    SansSerif,
    /// Monospaced face (Courier metrics).
    Mono,
}

impl FontFace {
    /// PostScript base-14 font name used by the PDF backend.
    #[must_use]
    pub fn base14_name(self, bold: bool, italic: bool) -> &'static str {
        match (self, bold, italic) {
            (FontFace::Serif, false, false) => "Times-Roman",
            (FontFace::Serif, false, true) => "Times-Italic",
            (FontFace::Serif, true, false) => "Times-Bold",
            (FontFace::Serif, true, true) => "Times-BoldItalic",
            (FontFace::SansSerif, false, false) => "Helvetica",
            (FontFace::SansSerif, false, true) => "Helvetica-Oblique",
            (FontFace::SansSerif, true, false) => "Helvetica-Bold",
            (FontFace::SansSerif, true, true) => "Helvetica-BoldOblique",
            (FontFace::Mono, false, false) => "Courier",
            (FontFace::Mono, false, true) => "Courier-Oblique",
            (FontFace::Mono, true, false) => "Courier-Bold",
            (FontFace::Mono, true, true) => "Courier-BoldOblique",
        }
    }
}

/// Layout options.
#[derive(Clone, Copy, Debug)]
pub struct LayoutOptions {
    /// Base font size in points.
    pub font_size: f64,
    /// Face used for math and for prose without a style command.
    pub face: FontFace,
    /// Display style: fractions keep full size and large operators take limits
    /// above and below instead of to the side.
    pub display: bool,
}

impl Default for LayoutOptions {
    fn default() -> Self {
        Self {
            font_size: 10.0,
            face: FontFace::Serif,
            display: false,
        }
    }
}

/// One positioned run of text.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct TextRun {
    /// Left edge, in points, relative to the layout origin.
    pub x: f64,
    /// Baseline offset from the top edge of the layout, in points (y grows down).
    pub baseline: f64,
    /// The characters to draw.
    pub text: String,
    /// Face to draw with.
    pub face: FontFace,
    /// Font size in points.
    pub size: f64,
    /// Whether to synthesise an oblique face.
    pub italic: bool,
    /// Whether to synthesise a bold face.
    pub bold: bool,
}

/// A stroked polyline: fraction bars, radical overbars, hats and arrows.
#[derive(Clone, Debug, PartialEq)]
pub struct Stroke {
    /// Polyline vertices in layout space (points, y grows down).
    pub points: Vec<(f64, f64)>,
    /// Stroke width in points.
    pub thickness: f64,
}

/// The result of laying out a string.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PlacedText {
    /// Positioned text runs.
    pub runs: Vec<TextRun>,
    /// Positioned strokes.
    pub strokes: Vec<Stroke>,
    /// Total advance width in points.
    pub width: f64,
    /// Height above the first baseline in points.
    pub ascent: f64,
    /// Depth below the last baseline in points.
    pub descent: f64,
}

impl PlacedText {
    /// Total height, ascent plus descent, in points.
    #[must_use]
    pub fn height(&self) -> f64 {
        self.ascent + self.descent
    }
}

/// A fatal layout error. Only produced by the strict entry points.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MathError {
    /// The input could not be laid out as written.
    Syntax(String),
}

impl fmt::Display for MathError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            MathError::Syntax(message) => write!(f, "math syntax error: {message}"),
        }
    }
}

impl std::error::Error for MathError {}

/// A non-fatal problem found while parsing. Rendering continues.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MathWarning {
    /// A command the crate does not know; rendered literally.
    UnknownCommand(String),
    /// A `{` that was never closed.
    UnbalancedBrace,
    /// A `$` with no closing `$`; the remainder is rendered as text.
    UnterminatedMath,
    /// A trailing backslash at the end of the input.
    TrailingBackslash,
    /// A command that needs an argument did not get one.
    MissingArgument,
    /// A construct that parses but is not laid out specially.
    Unsupported(String),
    /// A `\left` without `\right`, or a stray `\right`.
    UnbalancedDelimiter,
}

impl fmt::Display for MathWarning {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            MathWarning::UnknownCommand(name) => write!(f, "unknown command `{name}`"),
            MathWarning::UnbalancedBrace => write!(f, "unbalanced `{{`"),
            MathWarning::UnterminatedMath => write!(f, "unterminated `$`"),
            MathWarning::TrailingBackslash => write!(f, "trailing backslash"),
            MathWarning::MissingArgument => write!(f, "missing argument"),
            MathWarning::Unsupported(what) => write!(f, "unsupported construct `{what}`"),
            MathWarning::UnbalancedDelimiter => write!(f, "unbalanced `\\left`/`\\right`"),
        }
    }
}

/// Advance width of a plain (non-math) string in points.
///
/// ```
/// use mathtext::{text_width, FontFace};
/// let w = text_width("Hello", FontFace::Serif, 10.0, false);
/// assert!((w - 22.22).abs() < 0.01);
/// ```
#[must_use]
pub fn text_width(text: &str, face: FontFace, size: f64, bold: bool) -> f64 {
    text.chars()
        .map(|c| symbols::em_width(c, face, bold))
        .sum::<f64>()
        * size
}

/// Whether `input` contains at least one `$…$` math segment.
///
/// ```
/// assert!(mathtext::has_math("area $A$"));
/// assert!(!mathtext::has_math("area A"));
/// ```
#[must_use]
pub fn has_math(input: &str) -> bool {
    let mut chars = input.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\\' if chars.peek() == Some(&'$') => {
                chars.next();
            }
            '$' => return true,
            _ => {}
        }
    }
    false
}

/// Lay out a pure math string (without `$` delimiters).
///
/// ```
/// use mathtext::{render_math, LayoutOptions};
/// let laid = render_math(r"\frac{a}{b}", &LayoutOptions::default());
/// assert_eq!(laid.strokes.len(), 1);
/// ```
#[must_use]
pub fn render_math(input: &str, opts: &LayoutOptions) -> PlacedText {
    let parsed = parser::parse(input);
    layout::render(&parser::Node::Seq(parsed.nodes), opts)
}

/// Like [`render_math`], but also returns the warnings found while parsing.
#[must_use]
pub fn render_math_diagnosed(input: &str, opts: &LayoutOptions) -> (PlacedText, Vec<MathWarning>) {
    let parsed = parser::parse(input);
    let text = layout::render(&parser::Node::Seq(parsed.nodes), opts);
    (text, parsed.warnings)
}

/// Lay out a string that may contain inline `$…$` segments.
///
/// ```
/// use mathtext::{render_mixed, LayoutOptions};
/// let laid = render_mixed("speed $v$ (m/s)", &LayoutOptions::default());
/// assert!(laid.width > 0.0);
/// ```
#[must_use]
pub fn render_mixed(input: &str, opts: &LayoutOptions) -> PlacedText {
    render_mixed_diagnosed(input, opts).0
}

/// Like [`render_mixed`], but also returns the warnings found while parsing.
#[must_use]
pub fn render_mixed_diagnosed(input: &str, opts: &LayoutOptions) -> (PlacedText, Vec<MathWarning>) {
    let (segments, mut warnings) = split_segments(input);
    let mut parts = Vec::with_capacity(segments.len());
    for segment in segments {
        if segment.math {
            let parsed = parser::parse(&segment.text);
            warnings.extend(parsed.warnings);
            parts.push(layout::render(&parser::Node::Seq(parsed.nodes), opts));
        } else {
            parts.push(layout::render_plain(&segment.text, opts));
        }
    }
    (layout::merge(parts), warnings)
}

/// Strict variant: rejects unknown commands and malformed input instead of
/// degrading to literal text.
///
/// # Errors
///
/// Returns [`MathError::Syntax`] describing the **first** warning produced by
/// parsing: an unknown command, an unclosed group or a missing operand. Layout
/// itself does not warn.
///
/// ```
/// use mathtext::{render_mixed_strict, LayoutOptions};
/// assert!(render_mixed_strict(r"$\frac{a}{b}$", &LayoutOptions::default()).is_ok());
/// assert!(render_mixed_strict(r"$\nosuchcommand$", &LayoutOptions::default()).is_err());
/// ```
pub fn render_mixed_strict(input: &str, opts: &LayoutOptions) -> Result<PlacedText, MathError> {
    let (text, warnings) = render_mixed_diagnosed(input, opts);
    match warnings.first() {
        Some(warning) => Err(MathError::Syntax(warning.to_string())),
        None => Ok(text),
    }
}

struct Segment {
    math: bool,
    text: String,
}

fn split_segments(input: &str) -> (Vec<Segment>, Vec<MathWarning>) {
    let mut segments = Vec::new();
    let mut warnings = Vec::new();
    let mut buffer = String::new();
    let mut in_math = false;
    let mut chars = input.chars().peekable();

    while let Some(c) = chars.next() {
        match c {
            '\\' if chars.peek() == Some(&'$') => {
                chars.next();
                buffer.push('$');
            }
            '$' => {
                if !buffer.is_empty() {
                    segments.push(Segment {
                        math: in_math,
                        text: std::mem::take(&mut buffer),
                    });
                }
                in_math = !in_math;
            }
            _ => buffer.push(c),
        }
    }

    if in_math {
        warnings.push(MathWarning::UnterminatedMath);
        if !buffer.is_empty() {
            segments.push(Segment {
                math: false,
                text: format!("${buffer}"),
            });
        }
    } else if !buffer.is_empty() {
        segments.push(Segment {
            math: false,
            text: buffer,
        });
    }

    (segments, warnings)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn has_math_ignores_escaped_dollar() {
        assert!(has_math("$x$"));
        assert!(!has_math("\\$5"));
        assert!(!has_math("plain"));
    }

    #[test]
    fn escaped_dollar_is_literal() {
        let (text, warnings) = render_mixed_diagnosed("costs \\$5", &LayoutOptions::default());
        assert!(warnings.is_empty());
        assert_eq!(text.runs.len(), 1);
        assert!(text.runs[0].text.contains('$'));
    }

    #[test]
    fn unterminated_math_warns_but_renders() {
        let (text, warnings) = render_mixed_diagnosed("area $x^2", &LayoutOptions::default());
        assert!(warnings.contains(&MathWarning::UnterminatedMath));
        assert!(text.width > 0.0);
    }

    #[test]
    fn mixed_segments_share_a_baseline() {
        let text = render_mixed("H$_2$O", &LayoutOptions::default());
        // "H", "2" (subscript), "O"
        assert_eq!(text.runs.len(), 3);
        let sub = &text.runs[1];
        assert!(sub.baseline > text.runs[0].baseline);
    }

    #[test]
    fn strict_accepts_valid_input() {
        assert!(render_mixed_strict("$\\sqrt{x}$", &LayoutOptions::default()).is_ok());
    }

    #[test]
    fn strict_rejects_unknown_command() {
        let err = render_mixed_strict("$\\nope$", &LayoutOptions::default()).unwrap_err();
        assert!(err.to_string().contains("unknown command"));
    }

    #[test]
    fn text_width_matches_afm() {
        assert!((text_width("Hello", FontFace::Serif, 10.0, false) - 22.22).abs() < 0.01);
    }

    #[test]
    fn font_names_are_base14() {
        assert_eq!(FontFace::Serif.base14_name(false, true), "Times-Italic");
        assert_eq!(
            FontFace::SansSerif.base14_name(true, false),
            "Helvetica-Bold"
        );
        assert_eq!(FontFace::Mono.base14_name(false, false), "Courier");
    }
}
