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
//! # Scene caching
//!
//! With the optional `serde` feature, [`Scene`] and every type it contains
//! implement `serde::Serialize` and `serde::Deserialize`. Cache a scene inside
//! a `ScenePayload`, which carries `SCENE_FORMAT_VERSION`:
//! `ScenePayload::into_scene` rejects a version it does not know. Field names
//! and enum tags are `snake_case`, and unknown fields are errors. The shape is
//! checked against a JSON fixture built by `scripts/scene_reference.py`, and
//! every golden scene re-renders byte-identically after a round-trip. Floats
//! must round-trip exactly: enable `serde_json`'s `float_roundtrip` feature.
//! Non-finite coordinates have no JSON number and do not survive a round-trip.
//!
//! # Honest limitations (0.1)
//!
//! * **No built-in raster output.** A built-in 8×8 bitmap font failed the text
//!   bar: blocky at 300 DPI and missing 11 of 19 probed math glyphs. Rasterise
//!   the SVG with `resvg`; the [PNG bridge
//!   recipe](https://github.com/virajsabhaya23/rustify/blob/main/docs/png-bridge.md)
//!   is tested. Text there needs installed system fonts.
//! * **Base-14 fonts only in PDF.** Text uses the reader's Times/Helvetica/
//!   Courier; no font embedding, so PDF glyph metrics can differ slightly from
//!   SVG.
//! * **No 3D, no animations, no interactive widgets** (see `plotforge-live` for
//!   server-rendered interactivity).
//! * **Legend placement works on a 2 pt ink grid.** It finds a rectangle with
//!   no mark ink when one exists and otherwise the least-ink one. It stays in
//!   the panel. Type shrinks to 50 % to fit many rows; rows that still do not
//!   fit are not drawn, and a single label can be wider than the panel.
//! * **Minor ticks are opt-in on linear axes.** A log axis draws `2…9` ticks
//!   between decades by default. Call `Axes::minor_ticks(true)` for linear
//!   minors and `Axes::minor_grid(true)` for grid lines at those positions;
//!   explicit ticks suppress minors, and polar panels keep their own grid.
//! * **Colour bars are opt-in and one per axes.** `Layer::colorbar()` supports
//!   heatmaps, 2D histograms, hexbins, contours and value-coloured geographic
//!   scatter on a geographic axes with a non-zero range; the bar is vertical
//!   by default or horizontal with `Layer::colorbar_orientation`, uses a fixed
//!   strip, and takes an optional label with units in the string (rotated on
//!   the right of a vertical bar, centred below a horizontal bar); a label that
//!   does not fit is omitted and the bar remains. Polar, unprojected, constant
//!   and unsupported layers draw none.
//! * **Colour norms are linear or log10.** `Layer::cmap()` and
//!   `Layer::color_norm()` apply to the same four colour-mapped layers and
//!   value-coloured geographic scatter; a log norm omits non-positive values
//!   and has no white/patch treatment for masked cells or points, so they are
//!   left blank. There are no discrete colour boundaries or norm clipping
//!   controls.
//! * **Polar panels draw line, scatter and step marks only**, join samples
//!   with straight device segments (like matplotlib), omit samples outside the
//!   radial range, and clip to the panel square rather than the circle.
//! * **Projections are spherical**, not ellipsoidal (see [`geoproj`]).
//! * **Mathtext is a subset.** No `\begin{align}`, no colour commands.
//! * **No automatic text collision avoidance** for annotations.
// Numeric and graphics code: casts are deliberate and bounded by the call site,
// dispatch tables read better as separate arms, and error conditions are
// documented in each function's prose rather than in a repeated `# Errors`
// heading. Everything outside this list is denied in CI.
// See docs/lints.md for the rationale behind each exception.
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    clippy::many_single_char_names,
    clippy::too_many_arguments,
    clippy::write_with_newline
)]
#![forbid(unsafe_code)]

pub mod axes;
pub mod canvas;
pub mod color;
pub mod figure;
pub mod fmt;
pub mod geo;
pub mod mark;
mod marker;
pub mod pdf;
pub mod scale;
#[cfg(feature = "serde")]
pub mod scene_payload;
pub mod stats;
pub mod svg;
pub mod theme;

pub use axes::{Axes, LegendPos, TickFormat};
pub use canvas::{Anchor, Dash, PathOp, Primitive, Rect, Scene, StrokeStyle};
pub use color::{Color, ColorMap, ColorNorm, OKABE_ITO};
pub use figure::{Figure, Margins};
pub use geo::GeoProjection;
pub use mark::{BarKind, ColorbarOrientation, Layer, Marker, Style};
pub use scale::{Scale, ScaleKind, Ticks};
#[cfg(feature = "serde")]
pub use scene_payload::{SCENE_FORMAT_VERSION, ScenePayload};
pub use stats::StreamBaseline;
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
    /// A cached scene uses a format version this build does not support.
    UnsupportedSceneVersion(u32),
}

impl stdfmt::Display for Error {
    fn fmt(&self, f: &mut stdfmt::Formatter<'_>) -> stdfmt::Result {
        match self {
            Error::Io(error) => write!(f, "io error: {error}"),
            Error::InvalidInput(message) => write!(f, "invalid input: {message}"),
            Error::UnsupportedSceneVersion(version) => {
                write!(f, "unsupported scene format version {version}")
            }
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Error::Io(error) => Some(error),
            Error::InvalidInput(_) | Error::UnsupportedSceneVersion(_) => None,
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
    pub use crate::color::{Color, ColorMap, ColorNorm, OKABE_ITO};
    pub use crate::figure::Figure;
    pub use crate::geo::GeoProjection;
    pub use crate::mark::{BarKind, ColorbarOrientation, Layer, Marker, Style};
    pub use crate::scale::{Scale, ScaleKind, Ticks};
    pub use crate::stats::StreamBaseline;
    pub use crate::theme::Theme;
}
