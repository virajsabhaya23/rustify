# Design: `statforge` — statsmodels-shaped statistics in Rust

Owner: Statistics agent · Status: 0.1 spec, frozen · Contract: `docs/api-contracts.md` §7

## Problem

`statsmodels` is downloaded **44M times/month**. Its job is the one thing
`scikit-learn` deliberately refuses to do: *inference*. Coefficients with
standard errors, t and F statistics, p-values, R², AIC/BIC, robust (heteroskedasticity-consistent)
covariance, ANOVA tables, and a formula interface that turns `"y ~ x1 + C(g) + x1:x2"`
into a design matrix.

Rust has **no equivalent**. `smartcore` (646k downloads) and `linfa` (2.3M) are
prediction-first: no formula parsing, no p-values, no robust SE, no diagnostics,
no summary table. Anyone doing econometrics or A/B analysis in Rust today
hand-rolls the design matrix and the covariance math — the exact place where a
silent bug produces a wrong published number.

## API

```rust
use statforge::{DataFrame, ols, glm, Family, CovKind};

let df = DataFrame::from_csv_str(CSV)?;                  // f64 + categorical columns
let m = ols(&df, "y ~ x1 + C(group) + x1:x2 + log(x3)")?;

m.summary();                    // aligned, printable coefficient table
m.coef("x1");                   // Option<f64>
m.robust_se(CovKind::Hc3);      // heteroskedasticity-consistent SEs
m.predict(&df)?;                // fitted values for new data
m.diagnostics();                // residuals, leverage, Cook's D, VIF, DW, JB
statforge::anova(&[&m_reduced, &m_full]);   // sequential F test

let g = glm(&df, "y ~ x1", Family::Binomial)?;   // logit
```

## Architecture

| Module | Contents |
| --- | --- |
| `data` | `DataFrame`: ordered columns, `f64` or categorical (`String`); `from_csv_str`, `from_columns`, `select`, `push_column`; deterministic level ordering (sorted) |
| `formula` | tokeniser + recursive-descent parser → `Vec<Term>`; `Term::{Intercept, Numeric(String), Categorical{name, coding}, Poly{name, degree}, Transform{kind, name}, Interaction(Vec<Term>)}` |
| `design` | builds `(X, names)`: reduced-rank contrast coding (treatment, sum, Helmert, orthogonal polynomial) with `patsy`-compatible matrices and names, `poly(x, n)` via raw powers (documented), interaction products, intercept insertion unless `0`/`-1` |
| `ols` | QR (Householder via `nalgebra`) solve; `params`, `se`, `t`, `p`, `r2`, `adj_r2`, `f`, `f_p`, `aic`, `bic`, `loglik`, `sigma2`, `df_resid`; `predict`; `robust_se` (HC0–HC3, cluster) |
| `glm` | IRLS for `Gaussian(identity)`, `Binomial(logit)`, `Poisson(log)`, `Gamma(log)`; deviance, null deviance, McFadden pseudo-R², AIC, working weights and the estimated dispersion (`Glm::scale`); solves equilibrated normal equations with `numforge::linalg::Cholesky` (one factor buffer for the whole fit), verifies the score from the data, falls back to Householder QR, and refactors at the answer so the covariance belongs to the reported coefficients. The covariance carries Pearson χ²/df_resid for Gaussian and Gamma and fixes the scale at 1 for binomial and Poisson. |
| `diagnostics` | studentised residuals, leverage (hat diagonal), Cook's D, Durbin–Watson, Jarque–Bera, Breusch–Pagan, VIF |
| `anova` | sequential (type I) F tests between nested models |
| `tests` | one/two-sample and paired t-tests, Welch, chi-square contingency |
| `ts` | `acf`, `pacf`, `adf`, `Arima::fit(p,d,q)` by exact Gaussian maximum likelihood: innovations-form Kalman filter with the stationary ARMA covariance, concentrated variance, PACF parameterisation, Hannan–Rissanen and zero starts, BFGS with a Nelder–Mead fallback, observed-information SEs with a one-sided boundary fallback, undifferenced forecasts |
| `summary` | `Summary` with `Display` (plain-text aligned table) and `to_rows()` for plotting |

P-values are not a kernel of this crate. `pval` maps each statistic onto
`numforge::dist`'s survival functions (`StudentT`, `FisherF`, `ChiSquared`,
`Normal`), which own the incomplete-beta/gamma code and its mpmath fixtures.
`statforge` keeps only `t_crit_975`, a bisection on the t tail for the summary
table. The tail itself is checked against 145 reference values: 142 SciPy
distributions that statsmodels delegates to, plus 3 end-to-end statsmodels
tests, with relative error on the far tails.

The IRLS Cholesky factor, triangular solve and triangular inverse come from
`numforge::linalg`; `statforge` keeps only the statistical assembly of `X'WX`
and its column equilibration. The factor is `numforge::linalg::Cholesky`, which
refactors into one buffer, so an IRLS fit allocates no linear-algebra buffer
per iteration.

Categorical predictors use reduced-rank contrasts: `C(g)` (treatment, drop the
first sorted level), `C(g, Sum)` (last level is the negative sum),
`C(g, Helmert)` (each level against the mean before it) and `C(g, Poly)`
(orthonormal polynomial scores). The reduced-rank matrices and default column names match `patsy` 1.0, so a fit
here and a fit in `statsmodels` report the same coefficients. `C(g, Treatment)`
is accepted but normalized to the short `C(g)` label, and full-rank
`0 + C(g)` dummy coding is not supported. The
polynomial basis is the positive-diagonal QR basis of the centered power
matrix, which is R's `contr.poly`. A 20-row, four-level fixture checks all four
codings against `statsmodels` 0.15.0 to `1e-11`
(`tests/golden/contrasts_reference.json`, regenerated by
`scripts/contrasts_reference.py`). Coding also applies inside an interaction,
e.g. `x:C(g, Sum)`.

## Why it is differentiated

1. **Formula interface with categorical coding.** No Rust crate has one. This is
   the actual adoption blocker for statsmodels users.
2. **Inference, not prediction.** p-values, robust SEs, diagnostics and ANOVA
   tables are the product.
3. **Deterministic level ordering and column names** so a summary is diffable
   between runs — reproducible research in a way statsmodels is not (patsy
   orders by first appearance).
4. Numerically identical to statsmodels on the reference datasets (checked to
   `1e-10`); see the benchmark table below.

## Non-goals for 0.1

Mixed-effects models, GEE, general state-space models (ARIMA's innovations form is internal), survival analysis, penalised
regression, and formula macros (`I()`, `bs()`, `cr()`) beyond the listed set.
Each is a `ROADMAP.md` entry, not a silent stub. Unknown formula syntax is a
hard `Err` with the offending token and column, never a silently dropped term.

## Python interop

`bindings/python` exposes `statforge.ols(formula, data_dict)` returning a Python
object with `.params`, `.bse`, `.pvalues`, `.rsquared`, `.summary()`, designed to
be a drop-in for the read-only parts of `statsmodels.OLSResults`. This is the
gradual-adoption path: run Rust for the fit, keep Python for plotting the
summary.

## WASM / native

Pure computation, no I/O. `DataFrame::from_csv_str` keeps WASM builds free of a
filesystem. Compiles to `wasm32-unknown-unknown`.

## Benchmarks it must beat

| Benchmark | Baseline | Target |
| --- | --- | --- |
| OLS fit, 1e6 rows × 12 params | statsmodels `OLS` | ≥ 8× faster |
| OLS with HC3 robust SE, 1e5 × 11 columns (10 predictors + intercept) | statsmodels `get_robustcov_results` | ≥ 5× faster (currently 1.55×; see `docs/benchmarks.md`) |
| Binomial GLM, 1e5 × 10, 20 IRLS iters | statsmodels `GLM` | ≥ 4× faster (2.31× measured — a miss; see `docs/benchmarks.md`) |
| Formula → design matrix, 20 terms | patsy `dmatrices` | ≥ 3× faster |

Baselines are measured by `benches/python_baseline.py` in `.venv-bench`; Rust
numbers by `crates/statforge/benches/regression.rs`. Recorded in
`docs/benchmarks.md` with the exact command, so a reader can reproduce them.

## Test plan

* **Known-answer tests**: closed-form OLS on small matrices (hand-computed
  coefficients and SEs), R² identity, `X'X β = X'y` residual orthogonality.
* **statsmodels parity fixtures**: HC0–HC3 inline in `tests/regression.rs`,
  `1e-12` (p = 2 and p = 4 designs); binomial, Poisson and Gamma GLM in
  `tests/golden/glm_reference.json`, where the Gamma row records the
  dispersion-scaled `bse`, the scale and the normal p-values; ANOVA F still
  pending.
* **Property tests**: adding a column never changes existing coefficients when
  the column is orthogonal to the rest; HC0 ≥ classical SE in the presence of
  heteroskedasticity for the constructed case; `p` in `[0,1]`; `df_resid`
  arithmetic.
* **Formula tests**: every term type, all four contrast codings, interactions,
  no-intercept, unknown column errors, duplicate terms, categorical with a
  single level.
* **Contrast parity**: one 20-row frame fitted with each coding; coefficient,
  standard error and R² match `statsmodels` 0.15.0 / `patsy` 1.0.3 to `1e-11`,
  and the column names match `model.exog_names`.
* **ARIMA parity**: five fits — AR(1), MA(2), ARMA(2,1), ARI(1,1,0) and
  IMA(1,1) — on deterministic LCG series match statsmodels 0.15.0
  coefficients, `cov_type="approx"` standard errors, log-likelihood, AIC and
  forecasts. Four fixed-coefficient likelihoods are checked against a dense
  Toeplitz evaluation that does not use a Kalman filter. The kernel rejects
  nonstationary AR and non-invertible MA coefficients and a state covariance
  that is not positive definite; a boundary standard error uses a one-sided
  step. `scripts/arima_reference.py --check` runs in the local gate.
* **Edge cases**: perfect collinearity (`Err(Collinear)`), zero variance,
  n < p, empty frame, non-finite values.
