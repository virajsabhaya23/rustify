//! `statforge` — statsmodels-shaped statistics in Rust.
//!
//! Rust has excellent *prediction* libraries and nothing for **inference**:
//! coefficients with standard errors, t and F statistics, p-values, robust
//! covariance, diagnostics, ANOVA tables and a formula interface. `statforge`
//! fills that gap with a deterministic, dependency-light core.
//!
//! # Example
//!
//! ```
//! use statforge::{ols, DataFrame};
//!
//! let csv = "y,x\n2,1\n4,2\n5,3\n4,4\n5,5\n";
//! let df = DataFrame::from_csv_str(csv)?;
//! let model = ols(&df, "y ~ x")?;
//!
//! assert!((model.params[0] - 2.2).abs() < 1e-12); // intercept
//! assert!((model.params[1] - 0.6).abs() < 1e-12); // slope
//! assert!((model.r2 - 0.6).abs() < 1e-12);
//! # Ok::<(), statforge::Error>(())
//! ```
//!
//! # What is implemented (0.1)
//!
//! * `DataFrame` with numeric/categorical columns and a CSV reader.
//! * Wilkinson formulas: `+ - * : ~`, `C()` (treatment, sum, Helmert and
//!   orthogonal polynomial contrasts), `poly()`, `log()`, `sqrt()`, `x**k`,
//!   intercept control (`1`, `0`, `-1`).
//! * OLS and WLS with QR factorisation, classical and HC0–HC3/cluster-robust
//!   standard errors, `predict` on new data, and a printable summary.
//! * GLM by IRLS: Gaussian/identity, Binomial/logit, Poisson/log, Gamma/log.
//!   Gaussian and Gamma standard errors carry the estimated Pearson dispersion;
//!   binomial and Poisson fix it at 1.
//! * Diagnostics: studentised residuals, leverage, Cook's D, Durbin–Watson,
//!   Jarque–Bera, Breusch–Pagan, VIF.
//! * Sequential ANOVA between nested models.
//! * t-tests (one-sample, pooled, Welch, paired) and chi-square contingency.
//! * Time series: ACF, PACF, ADF and an exact-MLE ARIMA (Kalman filter,
//!   observed-information standard errors).
//!
//! # Honest limitations
//!
//! * Categorical coding is reduced rank only (no full-rank `0 + C(g)` dummy
//!   matrix); the supported codings are treatment, sum, Helmert and
//!   orthogonal polynomial.
//! * `poly(x, n)` uses raw powers, not orthogonal polynomials, so high degrees
//!   are ill-conditioned — the design matrix reports rank deficiency instead of
//!   returning garbage.
//! * ARIMA is exact Gaussian maximum likelihood, but it has no seasonal terms,
//!   exogenous regressors, missing values or forecast intervals. Forecasts are
//!   point forecasts; they do not include parameter uncertainty.
//! * ADF reports `MacKinnon` critical values; the p-value is not interpolated in
//!   0.1 (`p_value` is `None`).
//! * ARIMA supports `d <= 2` and `p + q <= 20`, and can stop at a local
//!   likelihood maximum on a multimodal surface.
//! * No mixed-effects, GEE, state-space or survival models.
//! * Quasi-families are not implemented, so binomial and Poisson overdispersion
//!   is not estimated: their dispersion is fixed at 1.
//! * Every t, F, chi-square and normal p-value comes from `numforge::dist`;
//!   `statforge` keeps no probability kernels of its own.

// See docs/lints.md for the rationale behind each exception.
#![allow(clippy::cast_precision_loss, clippy::many_single_char_names)]

pub mod anova;
pub mod data;
pub mod design;
pub mod diagnostics;
mod error;
pub mod formula;
pub mod glm;
pub mod hypothesis;
pub mod ols;
mod pval;
pub mod summary;
pub mod ts;

pub use anova::{AnovaRow, anova};
pub use data::{Column, DataFrame};
pub use design::{DesignSpec, design_matrix};
pub use diagnostics::Diagnostics;
pub use error::{Error, Result};
pub use formula::{Coding, Formula, Term, TransformKind, parse as parse_formula};
pub use glm::{Family, Glm, glm};
pub use hypothesis::{Chi2Test, TTest, chi2_contingency, ttest_1samp, ttest_ind, ttest_rel};
pub use ols::{CovKind, Ols, ols, wls};
pub use summary::Summary;
pub use ts::{AdfResult, Arima, acf, adfuller, pacf};
