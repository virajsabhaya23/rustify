//! Server-rendered interactive dashboards in Rust, with no JavaScript build step.
//!
//! `plotforge-live` is the Bokeh/Dash-shaped layer of the Rustify stack: you
//! declare tables, plots and widgets in Rust, and the server renders **SVG** on
//! every request. The browser only swaps markup and posts widget state, so there
//! is no charting library, no bundler and no client-side data model to keep in
//! sync.
//!
//! # Example
//!
//! ```
//! use plotforge_live::{Column, Document, PlotSpec, Table};
//!
//! let sales = Table::from_columns(vec![
//!     (
//!         "day".to_string(),
//!         Column::Float((0..30).map(f64::from).collect()),
//!     ),
//!     (
//!         "revenue".to_string(),
//!         Column::Float((0..30).map(|day| 100.0 + f64::from(day) * 3.5).collect()),
//!     ),
//! ])
//! .unwrap();
//!
//! let mut doc = Document::new("Sales");
//! doc.add_table("sales", sales);
//! doc.add_plot(PlotSpec::line("sales", "day", "revenue").title("Revenue"));
//! doc.slider("window", 1.0, 30.0, 30.0).label_mut().push_str(" days");
//!
//! let html = doc.to_html();
//! assert!(html.contains("Sales"));
//! assert!(html.contains("Revenue"));
//! assert!(html.contains("data-key=\"window\""));
//! ```
//!
//! # Serving
//!
//! ```
//! use plotforge_live::{Column, Document, PlotSpec, Table};
//! # fn build() -> Document {
//! let table = Table::from_columns(vec![
//!     ("x".to_string(), Column::Float(vec![0.0, 1.0, 2.0])),
//!     ("y".to_string(), Column::Float(vec![0.0, 1.0, 4.0])),
//! ]).unwrap();
//! let mut doc = Document::new("Demo");
//! doc.add_table("t", table);
//! doc.add_plot(PlotSpec::line("t", "x", "y"));
//! doc
//! # }
//! let server = build().serve("127.0.0.1:0").unwrap();
//! assert!(server.url().starts_with("http://127.0.0.1:"));
//! server.shutdown();
//! ```
//!
//! # Protocol
//!
//! | Route | Method | Result |
//! | --- | --- | --- |
//! | `/` | GET | the document shell (inline CSS, JS and initial SVG) |
//! | `/api/state` | GET | `{"widgets":{…},"plots":[{"id":"p0","svg":"…"}]}` |
//! | `/api/update` | POST | same shape, after applying `{"widgets":{…}}` |
//! | `/api/health` | GET | `{"status":"ok","version":"0.1.0"}` |
//!
//! Any `POST /api/update` may carry `?xmin=&xmax=&ymin=&ymax=` to zoom every
//! plot that does not have fixed limits. Reserved widget keys start with `_`;
//! sending `null` clears them.
//!
//! # Design
//!
//! * **Immutable documents.** A request clones the document, resets the plot
//!   list, runs your `on_change` callback and renders. No locks, no shared
//!   mutable state, identical results for identical input.
//! * **Server-side rendering only.** Interactivity is a round trip; there is no
//!   client-side chart code to diverge from the server's.
//! * **Bounded server.** 1 MiB bodies, 16 KiB headers, 64 concurrent
//!   connections, 5 s socket timeouts, `Connection: close`.
//!
//! # Honest limitations (0.1)
//!
//! * **No `WebSockets`.** Updates are request/response; a widget change costs one
//!   round trip. For a dashboard this is usually faster than shipping a charting
//!   bundle, but it is not a push channel.
//! * **No authentication, no sessions, no multi-user state.** Every viewer sees
//!   the same document; put it behind your own auth proxy.
//! * **One document per process.** Multi-page routing is out of scope.
//! * **Drag-zoom is approximate.** It maps the pointer over the whole card,
//!   including plot margins, onto the data limits.
//! * **Hover tooltips require circle-marked plots** (scatter/line markers); the
//!   server annotates `<circle>` elements with `data-tip` and the client shows
//!   them. Bar and histogram geometry gets no tooltip.
//! * **Log axes are y-only** via `PlotSpec::log_y`; an x-log builder waits on a
//!   real use case, and non-positive values are dropped by `plotforge`.
//! * **Demo-grade HTTP.** No TLS, keep-alive, compression or chunked encoding.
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
    clippy::too_many_lines
)]
#![forbid(unsafe_code)]

mod document;
mod html;
mod http;
mod render;
mod spec;
mod table;
mod widgets;

pub use document::{Document, PlotOutput, Snapshot, TableId, reserved_keys, update_body};
pub use http::ServerHandle;
pub use spec::{PlotKind, PlotSpec};
pub use table::{Column, Table};
pub use widgets::{
    RESERVED_XMAX, RESERVED_XMIN, RESERVED_YMAX, RESERVED_YMIN, Widget, WidgetState,
};

use std::fmt;

/// Convenience result type for this crate.
pub type Result<T> = std::result::Result<T, Error>;

/// Errors from the document model, the renderer and the server.
#[derive(Debug)]
pub enum Error {
    /// A plot referenced a table that is not registered.
    UnknownTable(String),
    /// A plot or a lookup referenced a missing column.
    UnknownColumn {
        /// Column name.
        column: String,
        /// Table name, when known.
        table: String,
    },
    /// A column was used with the wrong type.
    ColumnType {
        /// Column name.
        column: String,
        /// The type the caller needed.
        expected: &'static str,
        /// The type the column actually has.
        found: &'static str,
    },
    /// Two columns share a name.
    DuplicateColumn(String),
    /// Columns have inconsistent lengths.
    LengthMismatch {
        /// Length of the existing columns.
        expected: usize,
        /// Length of the offending column.
        found: usize,
    },
    /// A column has no finite values.
    EmptyColumn(String),
    /// The request body or query was malformed.
    InvalidRequest(String),
    /// A widget value was rejected.
    InvalidWidget {
        /// Widget key.
        key: String,
        /// Why the value was rejected.
        message: String,
    },
    /// The renderer failed.
    Render(String),
    /// The server could not bind or accept.
    Io(std::io::Error),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::UnknownTable(name) => write!(f, "unknown table `{name}`"),
            Error::UnknownColumn { column, table } => {
                if table.is_empty() {
                    write!(f, "unknown column `{column}`")
                } else {
                    write!(f, "unknown column `{column}` in table `{table}`")
                }
            }
            Error::ColumnType {
                column,
                expected,
                found,
            } => write!(f, "column `{column}` is {found}, expected {expected}"),
            Error::DuplicateColumn(name) => write!(f, "duplicate column `{name}`"),
            Error::LengthMismatch { expected, found } => {
                write!(f, "column length {found} does not match {expected}")
            }
            Error::EmptyColumn(name) => write!(f, "column `{name}` has no finite values"),
            Error::InvalidRequest(message) => write!(f, "invalid request: {message}"),
            Error::InvalidWidget { key, message } => {
                write!(f, "invalid value for widget `{key}`: {message}")
            }
            Error::Render(message) => write!(f, "render error: {message}"),
            Error::Io(error) => write!(f, "io error: {error}"),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Error::Io(error) => Some(error),
            _ => None,
        }
    }
}

impl From<std::io::Error> for Error {
    fn from(error: std::io::Error) -> Self {
        Error::Io(error)
    }
}
