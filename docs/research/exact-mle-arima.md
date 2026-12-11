# Research: exact MLE ARIMA in `statforge`

Item: replace the conditional-sum-of-squares (CSS) ARIMA with exact Gaussian
maximum likelihood through a Kalman filter. Date: 2026-12-09. Status: complete;
the implementation plan is `docs/plans/exact-mle-arima.md`.

## 1. Scope

In scope:

* non-seasonal ARIMA(`p`, `d`, `q`) with `p, q >= 0` and `d` in `{0, 1, 2}`;
* one mean term: the mean of the differenced series (called the intercept,
  matching the existing field);
* exact concentrated Gaussian log-likelihood, MLE coefficients, residual
  variance, AIC, observed-information standard errors, one-step innovations and
  point forecasts;
* deterministic, dependency-free computation (no new crate dependency).

Out of scope, and documented as limitations:

* seasonal ARIMA, exogenous regressors, missing values, forecast intervals;
* `d > 2` (the current cap), mixed-effects and state-space models;
* global optimisation guarantees: ARMA likelihoods can have several local
  maxima. The estimator is exact MLE; the optimiser is a documented local
  method with a deterministic multi-start.

## 2. Reference implementation: statsmodels 0.15.0

Environment used for every measurement in this document: `.venv-bench` with
Python 3.15.2, NumPy 2.5.5, SciPy 1.18.1, statsmodels 0.15.0.

### 2.1 Model and likelihood

`statsmodels.tsa.arima.model.ARIMA` uses the state-space form by default
(`method="statespace"`). With `simple_differencing=False` it keeps the model in
levels and puts `d` diffuse states on the initial level (and slope). The
reported `loglikelihood_burn` is `d`: for a `d = 1` fit, `llf_obs` has one
leading observation that is excluded, and the sum of the remaining
`llf_obs` equals `llf`. In effect the likelihood is the **exact Gaussian
likelihood of the `d`-th differences**, with a stationary ARMA initialisation
and no conditioning on the first `p + q` differences.

Measured on seven series/order combinations (AR(1), MA(1), MA(2), ARMA(2,1),
ARI(1,1,0), IMA(0,1,1), IMA(0,1,2)), the exact likelihood of the differenced
series, evaluated at statsmodels' reported coefficients, agrees with its `llf`
to `<= 4e-8` (the residual is its optimiser tolerance). An independent dense
Toeplitz likelihood on the same coefficients agrees to `<= 1e-13`. Point
forecasts from the filtered innovations agree with `get_forecast` to
`<= 2.2e-16` relative on the same seven cases.

Parameter order is `[trend term, ar.L1.., ma.L1.., sigma2]`. `sigma2` is a free
parameter in statsmodels and its MLE is `SSR / n`. Concentrating `sigma2` out
gives the same optimum for the other parameters and the same maximised
likelihood, so `statforge` profiles it. `AIC = -2 * llf + 2 * (p + q + 2)`:
verified for every fixture (the count includes the trend and `sigma2`).

The ARMA recursion is

```text
w_t = mu + phi_1 (w_{t-1} - mu) + ... + phi_p (w_{t-p} - mu)
        + theta_1 e_{t-1} + ... + theta_q e_{t-q} + e_t,
```

where `w` is the differenced series. The plus sign on `theta` is confirmed by
the likelihood match: the MA polynomial is `1 + theta_1 L + ...`.

### 2.2 Trends

* `d = 0`: `trend="c"`; the parameter is the process mean.
* `d = 1`: `trend="c"` is rejected. `trend="t"` gives a linear trend in levels,
  whose parameter is the drift, i.e. the mean of the first differences. The
  parameter is named `x1` in statsmodels, not `const`.
* `d = 2`: a constant and a linear trend are eliminated by two differences.
  `trend="ct"` is a linear trend in levels, not a drift of the second
  differences. statsmodels' `ARIMA` therefore has no direct equivalent of the
  `statforge` intercept for `d = 2`. The independent Toeplitz oracle and the
  integration tests cover that case.

`statforge` keeps one meaning for every `d`: the intercept is the mean of the
`d`-th differences. This is the statsmodels `d = 0` and `d = 1` parameter, and
for `d = 2` it is the natural extension (a quadratic drift in levels).

### 2.3 Parameter constraints and starting values

statsmodels enforces a stationary AR polynomial and an invertible MA polynomial
by default. It maps unconstrained parameters through partial autocorrelations
and `tanh` (the Monahan transform). Its starting values come from a
Hannan-Rissanen-type regression; when these are non-stationary it warns and
starts from zeros.

Our transform uses the same idea but is implemented locally:

* `phi = pacf_to_ar(tanh(z_phi))` gives a stationary AR polynomial.
* `theta = -pacf_to_ar(tanh(z_theta))` gives an invertible MA polynomial:
  invertibility of `1 + theta(B)` is stationarity of the AR polynomial with
  coefficients `-theta`.

The minus sign is not cosmetic. With `theta = +pacf_to_ar(...)`, an invertible
MA(2) coefficient vector can map to a point outside the invertible region. In a
prototype, the MA(2) fit then stopped at a local maximum 0.0067 log-likelihood
units below the statsmodels fit, even when started from statsmodels'
coefficients. With the minus sign, BFGS reaches the statsmodels optimum for
MA(2), MA(3) and ARMA(2,2).

`|kappa|` is clipped to `1 - 1e-9` after `tanh`, so the initial covariance stays
finite. The estimator cannot report an exact unit root; a likelihood that wants
one stops near the boundary. This is documented, not hidden.

### 2.4 Optimiser and standard errors

statsmodels defaults to L-BFGS and `cov_type="opg"` (outer product of
per-observation scores). `cov_type="approx"` is the numerical observed
information; `cov_type="oim"` is Harvey's analytic observed information.

The planned `statforge` standard errors are the observed information of the
**profile** likelihood: a central-difference Hessian in `(intercept, ar, ma)` at
the MLE, inverted, square roots on the diagonal, plus
`se(sigma2) = sigma2 * sqrt(2 / n)`. On the seven fixtures these agree with
statsmodels `cov_type="approx"` to `<= 1.5e-5` relative. They do **not** agree
with `opg`: for MA(1) the `theta` standard error is 0.0391 (observed) versus
0.0502 (OPG), a 28% difference. OPG and observed information are different
estimators; the fixture records `approx` and the docs say so.

A numerical gradient is enough. scipy's default forward-difference BFGS stopped
early on the MA(2) surface; a central-difference gradient with
`h = 1e-6 * (1 + |x|)` reached a gradient sup-norm below `1e-6` and the
statsmodels likelihood. `numforge::optimize::bfgs` already uses central
differences with the same step rule and an Armijo line search, so it is the
chosen optimiser. It returns `NotConverged` rather than a silent wrong point;
the fit wrapper then runs Nelder-Mead from the same start.

### 2.5 Known quirks and bugs in the reference

* `trend="c"` with `d > 0` raises a long error; use `trend="t"`.
* The drift parameter is named `x1`; the constant is not `const` for `d > 0`.
* `fit.params` includes `sigma2`; a comparison that forgets the last element
  shifts the MA coefficients by one.
* The IMA(0,1,1) fit converges in three iterations and is slightly short of the
  exact optimum; its `llf` differs from ours by `1e-8`. The fixture tolerance
  must allow for the reference's own stopping rule.
* ARMA(1,1) with near-cancelling roots has a flat ridge. statsmodels stops at
  `ar = 0.948`, `ma = -0.949` on one fixture; an optimiser can stop elsewhere on
  the ridge with almost the same likelihood. This order is excluded from the
  strict parameter-parity fixture and documented as a local-optimum risk.
* statsmodels' MA(2) fit was the only case where a forward-difference BFGS
  stopped visibly below the optimum. This is an optimiser artefact, not a
  likelihood difference: at statsmodels' coefficients both likelihoods agree.

## 3. Existing `rustify` code

`crates/statforge/src/ts.rs` (about 600 lines) contains ACF, PACF, ADF, the CSS
ARIMA, a private 60-line Nelder-Mead and the integration of forecasts. The CSS
ARIMA:

* conditions on the first `max(p, q)` observations;
* uses the parameterisation `w_t = c + sum(phi_i w_{t-i}) + sum(theta_j e_{t-j})`,
  so `c` is not the process mean (it is `mu * (1 - sum(phi))`);
* estimates `sigma2` with `n_eff - p - q - 1` in the denominator;
* computes a CSS log-likelihood, not the exact Gaussian one;
* has no stationarity constraint, no standard errors and no model comparison
  beyond AIC;
* uses a private simplex with a 10% initial step and an absolute `1e-10`
  tolerance.

Reusable primitives:

* `numforge::optimize::{bfgs, nelder_mead, OptOptions}` — central-difference
  BFGS with Armijo backtracking, and a simplex fallback;
* `numforge::linalg` and `nalgebra` — dense solves for the Lyapunov equation and
  the Hessian inverse;
* `crate::ols::solve_qr` — the Householder least-squares solver used for the
  Hannan-Rissanen start.

Conventions to keep:

* public APIs return `Result` and never panic on user data;
* every public item has `# Errors` and an example in the crate docs;
* golden fixtures are JSON, loaded by a small line parser, with a
  `scripts/*_reference.py --check` step in the local gate (the GLM and contrast
  pattern);
* the status file `docs/status/statistics.md`, the design doc
  `docs/design/statforge.md` and `ROADMAP.md` are updated in the same change;
* `cargo fmt --all --check`, pedantic clippy with `-D warnings`, `cargo test
  --workspace`, `RUSTDOCFLAGS="-D warnings" cargo doc`.

## 4. Chosen algorithm

### 4.1 Exact likelihood by an innovations Kalman filter

Difference the series `d` times. Let `mu` be the mean of the differenced series
and `u_t = w_t - mu`. Use the state

```text
p > 0:  s_t = [u_t, u_{t-1}, ..., u_{t-p+1}, e_t, e_{t-1}, ..., e_{t-q+1}]
p = 0:  s_t = [u_t, e_t, e_{t-1}, ..., e_{t-q+1}]
```

with `m = p + q` for `p > 0` and `m = q + 1` for `p = 0`. The transition is
`alpha_t = T alpha_{t-1} + R e_t`; the observation is `w_t = mu + Z alpha_t`
with `Z` selecting `u_t`. The state and noise loadings are spelled out in the
plan. The initial covariance `P0` solves

```text
P0 = T P0 T' + R R'
```

once per likelihood evaluation (a dense `m^2 x m^2` solve). `sigma2` factors
out of every covariance, so the filter runs on the unit-variance process and
returns

```text
F_t = Z P_t Z'
v_t = w_t - mu - Z a_t
sigma2_hat = (1 / n) * sum(v_t^2 / F_t)
ll = -0.5 * (n log(2 pi) + n log(sigma2_hat) + sum(log F_t) + n)
```

The first `p + q` observations are not dropped; the stationary initialisation
supplies their exact contribution. This is the whole difference from CSS.

The `p = 0` branch exists because the first layout, with `m = p + q`, makes the
`u_t` and `e_t` slots collide when `p = 0`. A Python prototype of that layout
was off by `0.0087` log-likelihood units on IMA(0,1,1); the Toeplitz oracle and
the statsmodels match exposed it. The final layout above is checked for AR,
MA(1), MA(2), MA(3), ARMA(2,1) and ARMA(2,2).

### 4.2 Alternatives and trade-offs

| Alternative | Why not |
| --- | --- |
| Keep CSS and add standard errors | Not exact: it drops `max(p, q)` observations and is not the likelihood statsmodels reports. The roadmap explicitly asks for exact MLE. |
| Exact likelihood from a dense Toeplitz covariance and Cholesky | `O(n^3)` time and `O(n^2)` memory; fine as an oracle for `n <= 250`, not as an estimator for long series. |
| Gardner/Ansley innovations algorithm | Same likelihood, but needs the ARMA autocovariance system and a second recursion. More code for the same result, and no reuse of the linear-algebra primitives. |
| Diffuse state space in levels (statsmodels' representation) | More states and a diffuse initialisation for every `d`, to handle missing values and regressors that are out of scope. For complete data the differenced-stationary likelihood is the same; verified numerically. |
| Minimal `p + q` state with correlated state and measurement noise | Requires the correlated-noise Kalman update, which is easier to get wrong than the extra `p = 0` branch. |
| Optimise `(mu, phi, theta)` directly with a rejection penalty | The first steps can be non-stationary, where the stationary initial covariance does not exist. The PACF transform keeps every candidate valid. |
| Nelder-Mead only | Robust but slow to reach `1e-7` in four dimensions, and no gradient information for the convergence check. Kept as a fallback. |
| OPG standard errors (statsmodels' default) | Noisier and different from observed information; `cov_type="approx"` is the same quantity we can compute cleanly and matched to `1.5e-5`. |
| Bootstrap or profile-likelihood intervals | Out of scope; standard errors are the documented inference. |

### 4.3 Start values and optimisation

1. Hannan-Rissanen start on the differenced series:
   * fit a preliminary AR(`m`) with intercept by OLS, with
     `m = min(max(p + q, 1) + 3, n / 4, 12)`;
   * form residuals `e_t` from that regression;
   * regress `w_t` on an intercept, `p` lagged `w` values and `q` lagged `e`
     values; the coefficients give `[c, phi, theta]`;
   * convert `c` to `mu = c / (1 - sum(phi))` when the denominator is not near
     zero, otherwise use the sample mean;
   * if `phi` is non-stationary or `theta` non-invertible, shrink both by 0.9
     until the PACF map succeeds; if it still fails, start from zeros.
2. Multi-start: Hannan-Rissanen (with its shrink loop) and zeros (with the
   sample mean). Run BFGS from each and keep the best final likelihood. On the
   fixtures the Hannan-Rissanen start alone reaches the statsmodels optimum for
   MA(2), MA(3) and ARMA(2,2); zeros is the deterministic fallback.
3. BFGS with central differences, `g_tol = 1e-7`, `x_tol = 1e-10`,
   `max_iter = 1000`. If it returns `NotConverged`, run Nelder-Mead from the
   same start and keep the better finite point. Return `Error::Convergence`
   only when no finite candidate exists. A score test on the reported AR(1)
   fit pins the gradient to `1e-4` or below.
4. AIC uses `p + q + 2` parameters. `sigma2` uses the MLE denominator `n_eff`.

### 4.4 Standard errors

At the MLE, compute the central-difference Hessian of the negative profile
log-likelihood in `(intercept, ar..., ma...)`, with
`h = 1e-4 * (1 + |x|)`. If a central step would leave the stationary or
invertible region, use a second-order one-sided difference for that coordinate
and a mixed one-sided difference for its off-diagonal entries. If the mixed
corner is still invalid, halve both steps (up to 20 times) instead of failing
the whole computation. Invert the Hessian; the diagonal square roots
are the standard errors.
`se(sigma2) = sigma2 * sqrt(2 / n_eff)`. The cross terms between `sigma2` and
the mean/ARMA block do not vanish; the inverse of the profile Hessian is the
corresponding block of the inverse of the joint information (the Schur
complement), so these are the joint observed-information standard errors for
the mean and ARMA coefficients. The `sigma2` entry uses the concentrated
formula.

The plan exposes `se: Vec<f64>` in statsmodels order
`[intercept, ar.L1.., ma.L1.., sigma2]` and `param_names()` to make the mapping
explicit. `cov_type="approx"` values from statsmodels are the oracle.

### 4.5 Forecasts and residuals

Store the differenced levels and all one-step innovations. For `h = 1..`:

```text
w_{n+h} = mu + sum(phi_i (w_{n+h-i} - mu)) + sum(theta_j e_{n+h-j})
```

with `e` beyond the sample set to zero. Integrate `d` times with the last `d`
levels of the original series (the existing `integrate` logic is correct for
`d = 0, 1, 2`). At the same coefficients this matches statsmodels `get_forecast`
to machine precision; independently optimised coefficients differ at the
optimiser tolerance.

`residuals` are the raw one-step innovations on the differenced scale, length
`n - d`, with no burn padding. statsmodels pads the first `d` levels with NaN;
the difference is documented. No forecast intervals are produced.

## 5. Public API

```rust
pub struct Arima {
    pub ar: Vec<f64>,
    pub ma: Vec<f64>,
    pub intercept: f64,          // mean of the d-th differences
    pub d: usize,
    pub sigma2: f64,             // MLE, SSR / n_eff
    pub loglik: f64,             // exact concentrated Gaussian
    pub aic: f64,
    pub order: (usize, usize, usize),
    pub residuals: Vec<f64>,     // innovations on the differenced scale
    pub se: Vec<f64>,            // [intercept, ar..., ma..., sigma2]
}

impl Arima {
    pub fn fit(x: &[f64], p: usize, d: usize, q: usize) -> Result<Self>;
    pub fn forecast(&self, horizon: usize) -> Result<Vec<f64>>;
    pub fn param_names(&self) -> Vec<String>;
}
```

The `fit` signature does not change; the estimator and the meaning of
`intercept`, `sigma2`, `loglik`, `aic` and `residuals` do. The crate is
unpublished, so this lands as a 0.2 breaking change with docs and a status note.
`se` and `param_names` are additive.

Limits and errors:

* `d > 2`, non-finite data, a constant differenced series, too few
  observations (`n_eff <= p + q + 2`) and `p + q > 20` are
  `Error::InvalidValue`;
* an optimiser that cannot produce a finite point is `Error::Convergence`;
* stationarity/invertibility is enforced by construction, so the fit never
  reports a non-stationary ARMA polynomial.

## 6. Test oracle

Two independent sources, as for the OLS and GLM work.

### 6.1 statsmodels fixtures

`scripts/arima_reference.py` (new; runs in `.venv-bench`):

* builds four deterministic series with the same 64-bit LCG used by
  `scripts/glm_reference.py`, from uniform draws only. There is no `libm`
  normal draw, so Python and Rust generate bit-identical data on every platform:
  * AR(1): `mu = 2`, `phi = 0.7`, innovations `2 (u - 0.5)`, n = 300;
  * MA(2): `mu = 2`, `theta = (0.6, 0.35)`, same innovations, n = 300;
  * ARMA(2,1): `mu = 0.5`, `phi = (0.6, -0.2)`, `theta = 0.4`, n = 350;
  * random walk with drift: start 100, drift 0.3, innovations `2 (u - 0.5)`,
    n = 250.
* fits five models: AR(1,0,0), MA(0,0,2), ARMA(2,0,1), ARI(1,1,0), IMA(0,1,1);
* records coefficients, `cov_type="approx"` standard errors, `llf`, `AIC`,
  `sigma2` and four-step `get_forecast` means in
  `crates/statforge/tests/golden/arima_reference.json`;
* computes an independent dense Toeplitz likelihood (impulse-response
  autocovariances, Cholesky/slogdet in NumPy) at fixed coefficients for AR(1),
  MA(1), MA(2) and ARMA(2,1) on a 12-point series, and records those values too.
  This part does not use statsmodels.
* `--check` refits, diffs the committed values at `1e-6` relative for the
  optimizer-dependent quantities and `1e-9` for the fixed-coefficient Toeplitz
  values, and fails if the fixture is stale. `scripts/check.sh` runs it with the
  other fixture checks in the local gate.

The Rust integration test rebuilds the same LCG series, fits each model and
compares at:

| Quantity | Tolerance | Reason |
| --- | --- | --- |
| `loglik`, `AIC` | `1e-6` relative | statsmodels stops within `1e-6` of the optimum |
| `sigma2` | `1e-5` relative | follows the likelihood |
| coefficients | `1e-4` relative | optimiser path, flat surfaces |
| `se` | `1e-3` relative | observed information vs `approx` finite differences |
| forecasts | `1e-4` relative | the two optimizers agree on the coefficients to ~`1e-4`, and a forecast inherits that |

The fixed-parameter likelihood values are checked at `1e-10` relative, because
no optimiser is involved.

### 6.2 In-crate independent checks

* AR(1) exact log-likelihood in closed form, on a short series, `1e-12`.
* White-noise exact log-likelihood in closed form, `1e-12`.
* The initial covariance satisfies `P0 = T P0 T' + R R'` and is positive
  definite for the supported shapes, including `p + q = 20` (`1e-10`; the
  kernel rejects a non-PD result).
* The kernel rejects nonstationary AR and non-invertible MA coefficients, and
  a central Hessian step at the boundary falls back to a one-sided step.
* A direct dense covariance log-likelihood built from a truncated impulse
  response on a 12-point ARMA(2,1) series, `1e-9`; this is the same check the
  Python script performs, in Rust, so it runs without Python too.
* PACF/AR round-trip for random stable AR coefficients (property test), and the
  MA transform maps to `|roots| > 1`.
* A one-step forecast of an AR(1) equals `mu + phi (w_n - mu)`; integration of
  `d = 1` and `d = 2` reconstructs a known polynomial.
* The score of the fitted AR(1) is zero to `1e-4`, and the exact likelihood at
  the CSS estimate is not above the fitted exact MLE (the fit maximises the
  exact likelihood).
* Property test: simulated AR(1) data recovers `phi` within `4` standard
  errors.
* All existing ACF/PACF/ADF tests keep passing.

### 6.3 Acceptance criteria

* No new dependency; `unsafe` stays forbidden.
* `cargo fmt --all --check`, pedantic clippy `-D warnings`, `cargo test
  --workspace`, `RUSTDOCFLAGS="-D warnings" cargo doc` clean.
* The local gate is green with `scripts/arima_reference.py --check`.
* The public API has doc examples; the crate example still compiles.
* A criterion benchmark records ARMA(1,1) on 1,000 points; no cross-language
  speed claim without a paired measurement.

## 7. Risks, unsupported cases and decisions

| Item | Decision |
| --- | --- |
| Local maxima, especially near-cancelling ARMA(1,1) | Accepted and documented; deterministic multi-start; the parity fixture avoids the ridge. Standard ARIMA caveat. |
| Unit roots / boundary estimates | Excluded by the `tanh` clip (`1 - 1e-9`); standard errors use a one-sided step at the boundary. A series that wants a unit root can still stop at the boundary and return `Convergence` when the information is not numerically resolvable. Documented. |
| `d = 2` has no statsmodels trend equivalent | Use the independent Toeplitz oracle and integration tests; document that the intercept is the mean of the second differences. |
| `se` is observed information, not statsmodels' default OPG | Deliberate: the probe matches `cov_type="approx"` to `1.5e-5`; the committed fixture uses `1e-3` to absorb BLAS and version differences. It is the more stable finite-sample estimator. Documented. |
| Lyapunov cost is `O((p+q)^6)` | Cap `p + q <= 20`; for the supported orders the solve is small (at most `400 x 400`). Documented. |
| Performance | No target; ARIMA is not on the measured hot path. A criterion bench guards against gross regressions. |
| Golden fixture staleness | `--check` in the local gate, like GLM/contrasts. |
| Missing/seasonal/exogenous data | Out of scope and documented; the error is explicit for non-finite input. |
| Forecast intervals | Out of scope; point forecasts only. |
| Package version | The crate is unpublished and pre-1.0; the `fit` behaviour change is a 0.2 note, not a deprecation. |

No open item requires user approval. Every decision above is local to
`statforge`, uses existing dependencies and primitives, and matches the 0.2
roadmap entry "Exact MLE ARIMA (Kalman filter) instead of conditional sum of
squares".
