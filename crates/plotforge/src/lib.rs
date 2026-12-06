//! Publication-quality vector figures in pure Rust.
//!
//! `plotforge` renders figures to **SVG** and **PDF** with no Python, no
//! JavaScript, no browser and no LaTeX installation. It is built on two small
//! crates that are useful on their own: [`mathtext`] for TeX-subset math in
//! labels, and [`geoproj`] for map projections.
//!
//! # Quick start
//!
//! ```
//! use plotforge::{Figure, Theme};
//!
//! let x: Vec<f64> = (0..64).map(|i| f64::from(i) / 8.0).collect();
//! let y: Vec<f64> = x.iter().map(|v| v.sin()).collect();
//!
//! let mut fig = Figure::new(5.0, 3.2);
//! fig.axes(0)
//!     .line(&x, &y)
//!     .color(plotforge::Color::hex("#0072B2"))
//!     .width(1.6)
//!     .label("signal");
//! fig.axes(0)
//!     .set_xlabel("time $t$ (s)")
//!     .set_ylabel("amplitude $\\sin(t)$")
//!     .legend(true)
//!     .grid(true);
//!
//! let svg = fig.svg();
//! assert!(svg.contains("<svg"));
//! let pdf = fig.pdf();
//! assert!(pdf.starts_with(b"%PDF-1.4"));
//! ```
//!
//! # Why a scene graph
//!
//! ```text
//! Figure ──layout──> Scene { primitives } ──backend──> SVG | PDF
//! ```
//!
//! The figure produces a backend-independent [`Scene`] of device-space
//! primitives; both backends consume it. That is why an SVG and a PDF of the
//! same figure agree, and why the golden tests can compare exact bytes.
//!
//! # Determinism
//!
//! All coordinates are rounded to three decimals through [`fmt::num`], colours
//! are serialised from `u8` channels, and no layer iterates a hash map. Two
//! renders of the same figure are byte-identical.
//!
//! # Honest limitations (0.1)
//!
//! * **No raster output.** PNG/JPEG need a text rasteriser; use `resvg` on the
//!   SVG if you need one. This crate deliberately does not ship a half-quality
//!   rasteriser.
//! * **Base-14 fonts only in PDF.** Text uses the reader's Times/Helvetica/
//!   Courier; no font embedding, so PDF glyph metrics can differ slightly from
//!   SVG.
//! * **No 3D, no animations, no interactive widgets** (see `plotforge-live` for
//!   server-rendered interactivity).
//! * **Legend placement is heuristic.** It avoids the densest data corner; it
//!   does not solve the exact non-overlap problem.
//! * **Projections are spherical**, not ellipsoidal (see [`geoproj`]).
//! * **Mathtext is a subset.** No `\begin{align}`, no `\left…\right` sizing, no
//!   colour commands.
//! * **No automatic text collision avoidance** for annotations.
// Numeric and graphics code: casts are deliberate and bounded by the call site,
// dispatch tables read better as separate arms, and error conditions are
// documented in each function's prose rather than in a repeated `# Errors`
// heading. Everything outside this list is denied in CI.
#![allow(
    clippy::assert_is_empty,
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    clippy::format_push_string,
    clippy::manual_assert_eq,
    clippy::manual_midpoint,
    clippy::many_single_char_names,
    clippy::match_same_arms,
    clippy::missing_errors_doc,
    clippy::similar_names,
    clippy::single_match_else,
    clippy::struct_excessive_bools,
    clippy::suboptimal_flops,
    clippy::too_many_lines,
    // Backends emit line-oriented text formats (SVG/PDF operators); explicit
    // newlines in the format string are clearer than a second writeln! call.
    clippy::write_with_newline,
    clippy::too_many_arguments
)]
#![forbid(unsafe_code)]

pub mod axes;
pub mod canvas;
pub mod color;
pub mod figure;
pub mod fmt;
pub mod geo;
pub mod mark;
pub mod pdf;
pub mod scale;
pub mod stats;
pub mod svg;
pub mod theme;

pub use axes::{Axes, LegendPos, TickFormat};
pub use canvas::{Anchor, Dash, PathOp, Primitive, Rect, Scene, StrokeStyle};
pub use color::{Color, ColorMap, OKABE_ITO};
pub use figure::{Figure, Margins};
pub use geo::GeoProjection;
pub use mark::{BarKind, Layer, Marker, Style};
pub use scale::{Scale, ScaleKind, Ticks};
pub use theme::Theme;

use std::fmt as stdfmt;
use std::io;

/// Errors from validation and I/O.
#[derive(Debug)]
pub enum Error {
    /// An I/O failure while saving a figure.
    Io(io::Error),
    /// Input that cannot be rendered as given.
    InvalidInput(String),
}

impl stdfmt::Display for Error {
    fn fmt(&self, f: &mut stdfmt::Formatter<'_>) -> stdfmt::Result {
        match self {
            Error::Io(error) => write!(f, "io error: {error}"),
            Error::InvalidInput(message) => write!(f, "invalid input: {message}"),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Error::Io(error) => Some(error),
            Error::InvalidInput(_) => None,
        }
    }
}

impl From<io::Error> for Error {
    fn from(error: io::Error) -> Self {
        Error::Io(error)
    }
}

/// Convenience result type for this crate.
pub type Result<T> = std::result::Result<T, Error>;

/// Everything a caller usually needs.
///
/// ```
/// use plotforge::prelude::*;
///
/// let mut fig = Figure::new(3.0, 2.0);
/// fig.axes(0).line(&[0.0, 1.0], &[1.0, 0.0]);
/// assert!(!fig.svg().is_empty());
/// ```
pub mod prelude {
    pub use crate::axes::{Axes, LegendPos, TickFormat};
    pub use crate::canvas::{Anchor, Dash, PathOp, Primitive, Rect, Scene, StrokeStyle};
    pub use crate::color::{Color, ColorMap, OKABE_ITO};
    pub use crate::figure::Figure;
    pub use crate::geo::GeoProjection;
    pub use crate::mark::{BarKind, Layer, Marker, Style};
    pub use crate::scale::{Scale, ScaleKind, Ticks};
    pub use crate::theme::Theme;
}
