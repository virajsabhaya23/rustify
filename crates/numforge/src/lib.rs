//! SciPy-shaped numerics for Rust: special functions, adaptive quadrature, an
//! adaptive ODE solver, optimisation, root finding, interpolation,
//! distributions and a few dense linear-algebra helpers.
//!
//! The crate is deliberately narrow: one [`Error`] type, one accuracy contract,
//! no `unsafe`, and `nalgebra` as the only dependency.
//!
//! ```
//! use numforge::dist::{Continuous, Normal};
//! use numforge::{quad, special};
//!
//! // Special functions are fallible: domain errors are reported, never NaN.
//! assert!((special::erf(1.0)? - 0.842_700_792_949_714_9).abs() < 1e-15);
//!
//! // Quadrature returns an error estimate, not just a number.
//! let r = quad::integrate(|x: f64| (-x * x).exp(), 0.0, f64::INFINITY, &quad::QuadOptions::default())?;
//! assert!((r.value - std::f64::consts::FRAC_PI_4.sqrt()).abs() < 1e-9);
//! assert!(r.converged);
//!
//! // Distributions are built on the same kernels.
//! let n = Normal::new(0.0, 1.0)?;
//! assert!((n.cdf(1.96) - 0.975_002_104_851_779_5).abs() < 1e-12);
//! # Ok::<(), numforge::Error>(())
//! ```
//!
//! # Accuracy contract
//!
//! | Area | Target | Notes |
//! | --- | --- | --- |
//! | `special`, `dist` | `1e-12` relative | Bessel `J`/`Y` are `1e-8` (A&S rational approximations, see [`special::bessel_j0`]) |
//! | `quad` | `1e-10` relative | adaptive Gauss–Kronrod 15/7 |
//! | `ode` | `1e-8` | Dormand–Prince 5(4) with PI step control |
//! | `optimize` | `1e-8` | Nelder–Mead, BFGS, Levenberg–Marquardt, Brent |
//! | `interp` | `1e-13` | exact for polynomials of degree ≤ 3 |
//!
//! # What is not here (0.1)
//!
//! Sparse matrices, FFT (use `rustfft`), signal processing, multi-dimensional
//! quadrature and stiff ODE solvers (BDF/Radau) are out of scope for this
//! release; they are tracked in `ROADMAP.md`. Nothing is stubbed: the surface
//! that exists is implemented and tested.
//!
//! # Errors
//!
//! Every fallible entry point returns [`Result<T>`]. Non-finite input is
//! [`Error::NonFinite`], out-of-domain input is [`Error::Domain`], and solvers
//! that exhaust their budget report [`Error::NotConverged`] rather than
//! returning a silently wrong number. No public function panics on user data.

#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::many_single_char_names,
    clippy::similar_names,
    // Published coefficient tables (QUADPACK, Dormand–Prince, DLMF) are
    // transcribed verbatim from their sources; digit grouping would obscure them.
    clippy::unreadable_literal,
    clippy::excessive_precision,
    // Numeric kernels are naturally long; splitting them hurts auditability.
    clippy::too_many_lines,
    clippy::missing_errors_doc,
    clippy::missing_panics_doc,
    // Exact comparisons against sentinel values (0, 1, ±inf) and
    // `0.5 * (a + b)` midpoints of bounded quantities are deliberate in numeric
    // kernels; rewriting them as epsilon comparisons would hide the intent.
    clippy::float_cmp,
    clippy::manual_midpoint,
    // Integer→f64 conversions are the idiom in coefficient recurrences.
    clippy::cast_lossless
)]

pub mod dist;
pub mod interp;
pub mod linalg;
pub mod ode;
pub mod optimize;
pub mod quad;
pub mod roots;
pub mod special;

pub(crate) mod util;

use core::fmt;

/// The single error type for every fallible operation in this crate.
///
/// Variants carry enough context to build a message without allocating, and the
/// enum is `Copy`, so it can be returned through numeric pipelines cheaply.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Error {
    /// An input was `NaN` or infinite where a finite value is required.
    NonFinite {
        /// Name of the offending argument or function.
        what: &'static str,
    },
    /// An input was finite but outside the function's domain.
    Domain {
        /// Name of the offending argument or function.
        what: &'static str,
        /// The rejected value.
        value: f64,
    },
    /// A slice that must contain data was empty.
    EmptyInput {
        /// Name of the offending argument.
        what: &'static str,
    },
    /// Two slices that must have the same length did not.
    LengthMismatch {
        /// Name of the first slice.
        a: &'static str,
        /// Name of the second slice.
        b: &'static str,
    },
    /// Two arrays that must have compatible dimensions did not.
    Dimension {
        /// Description of the violated shape rule.
        what: &'static str,
    },
    /// A bracket did not contain a sign change, or was not ordered.
    InvalidBounds {
        /// Lower end of the supplied bracket.
        a: f64,
        /// Upper end of the supplied bracket.
        b: f64,
    },
    /// A matrix was singular (or numerically indistinguishable from singular).
    Singular,
    /// An iterative method exhausted its iteration budget.
    NotConverged {
        /// Name of the method.
        what: &'static str,
        /// Iterations performed.
        iterations: usize,
    },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NonFinite { what } => write!(f, "non-finite value in `{what}`"),
            Self::Domain { what, value } => write!(f, "`{what}` is undefined at {value}"),
            Self::EmptyInput { what } => write!(f, "`{what}` must not be empty"),
            Self::LengthMismatch { a, b } => {
                write!(f, "`{a}` and `{b}` must have the same length")
            }
            Self::Dimension { what } => write!(f, "dimension mismatch: {what}"),
            Self::InvalidBounds { a, b } => {
                write!(
                    f,
                    "invalid bracket [{a}, {b}]: need a < b with a sign change"
                )
            }
            Self::Singular => f.write_str("matrix is singular"),
            Self::NotConverged { what, iterations } => {
                write!(f, "`{what}` did not converge after {iterations} iterations")
            }
        }
    }
}

impl std::error::Error for Error {}

/// Convenience alias used throughout the crate.
pub type Result<T> = core::result::Result<T, Error>;

/// The crate version, matching `Cargo.toml`.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
