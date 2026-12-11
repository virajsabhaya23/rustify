# Plan: exact MLE ARIMA in `statforge`

Source of truth: `docs/research/exact-mle-arima.md`. This plan implements the
research decisions in five PR-sized units. Each unit builds, is tested and is
committed on `feat/statforge-exact-arima`; the branch is the merge unit and is
not pushed from this environment (the repository requires a PR into `main`).

## Phase gate

1. Research: `docs/research/exact-mle-arima.md` — complete.
2. Plan: this file — complete and reviewed against the research doc before any
   code is written.
3. Implementation: U1–U5 below.

## Unit summary

| Unit | Deliverable | Public API change | Depends on |
| --- | --- | --- | --- |
| U1 | split `ts.rs` into a module directory | none | — |
| U2+U3 | internal Kalman likelihood, transforms, exact MLE fit, SEs, forecasts, CSS removal | `fit` semantics; `se`, `param_names` | U1 |
| U4 | statsmodels + Toeplitz fixture and local gate | none | U3 |
| U5 | docs, status, roadmap, benchmark | docs only | U4 |

## U1 — split the time-series module

Why: `ts.rs` is about 600 lines and the ARIMA work adds about 400 more. The
repository already flags `plotforge/src/axes.rs` (1,777 lines) as a monolith;
do not create the second one.

Files:

* move `crates/statforge/src/ts.rs` to `crates/statforge/src/ts/mod.rs`;
* create `crates/statforge/src/ts/arima.rs` with the `Arima`, `CssProblem` and
  `nelder_mead` items moved verbatim;
* `crates/statforge/src/lib.rs` keeps `pub mod ts;` and the existing
  re-exports; add `pub use ts::arima::Arima;` only if the path changes;
* tests: the ACF/PACF/ADF tests stay in `ts/mod.rs`; the ARIMA tests move to
  `ts/arima.rs`.

Acceptance:

* no behaviour change, byte-for-byte source moves except `use` paths;
* `cargo test -p statforge` — all 100 existing tests pass;
* `cargo fmt --all --check` and
  `cargo clippy -p statforge --all-targets -- -D warnings` clean;
* `cargo doc -p statforge --no-deps` with `RUSTDOCFLAGS="-D warnings"` clean.

## U2+U3 — exact likelihood, transforms and the MLE fit

These two units land as one commit. `-D warnings` with `dead_code` rejects a
private likelihood kernel that no non-test code calls, so the kernel and its
first caller must arrive together. The work below is split into two sections
for review only.

Files:

* `crates/statforge/src/ts/arima.rs` — add private items:
  * `struct Likelihood { loglik: f64, sigma2: f64, innovations: Vec<f64> }`;
  * `fn state_space(p: usize, q: usize, ar: &[f64], ma: &[f64]) -> Option<StateSpace>`
    returning `T`, `R`, `Z` as `nalgebra::DMatrix<f64>`/`DVector<f64>`;
  * `fn stationary_covariance(t: &DMatrix<f64>, r: &DVector<f64>) -> Option<DMatrix<f64>>`
    solving `P = T P T' + R R'` by the vectorised `(I - T⊗T) vec(P) = vec(RR')`;
  * `fn innovations_loglik(y: &[f64], mu: f64, ar: &[f64], ma: &[f64]) -> Option<Likelihood>`;
  * `fn pacf_to_ar(kappa: &[f64]) -> Vec<f64>`;
  * `fn ar_to_pacf(ar: &[f64]) -> Option<Vec<f64>>` (returns `None` when
    `|kappa| >= 1`, i.e. not stationary);
  * `fn theta_from_pacf(kappa: &[f64]) -> Vec<f64>` (applies the minus sign);
  * `fn theta_to_pacf(theta: &[f64]) -> Option<Vec<f64>>`.
* Tests in the same file:
  * AR(1) likelihood against the closed form
    `-0.5[n log 2πσ² + log(1/(1-φ²)) + (1-φ²)w_1²/σ² + Σ_{t≥2}(w_t-φw_{t-1})²/σ²]`
    at the MLE, `1e-12` relative;
  * white noise against `-0.5 n (log 2πσ² + 1)`, `1e-12`;
  * `P0 = T P0 T' + R R'` for shapes `(0,0)`, `(1,0)`, `(0,1)`, `(0,2)`,
    `(1,1)`, `(2,1)`, `(2,2)`, `1e-10`;
  * dense covariance check: build ARMA(2,1) autocovariances from a truncated
    impulse response, form the Toeplitz matrix, solve it with a test-local
    Cholesky, and compare with `innovations_loglik` on a 12-point series,
    `1e-9`;
  * property test: random stable AR vectors round-trip through
    `ar_to_pacf`/`pacf_to_ar` within `1e-12`; random MA vectors map to
    `theta_to_pacf` and back within `1e-12`;
  * a non-stationary vector (`[1.2]`, `[0.6, -0.9]`) returns `None` from
    `ar_to_pacf`, and `theta_from_pacf` with a clipped kappa stays finite.

`state_space` layout (from the research doc):

```text
p > 0: dimension p + q
  row 0:  [phi..., theta...]
  rows 1..p: shift u
  row p:    e_t enters (T row p = 0, R[p] = 1)
  rows p+1..: shift e
  Z = e_0; R = e_0 + e_p

p = 0: dimension q + 1
  row 0:  [0, theta...]   (u_t = theta e_{t-1} + ... + e_t)
  row 1:  0                (e_t is fresh)
  rows 2..: shift e
  Z = e_0; R = e_0 + e_1
```

The Lyapunov solve uses `nalgebra`'s LU (`DMatrix::lu().solve`) and returns
`None` on a singular system. A `P0` entry that is not finite or a negative
diagonal is `None`; the caller treats `None` as an invalid candidate, never a
panic. `p + q <= 20` is validated in U3, before the solve.

Acceptance:

* `cargo test -p statforge` green, including the new tests;
* clippy/fmt/doc clean;
* the merged U2+U3 unit adds the kernel together with its only caller, so
  `dead_code` under `-D warnings` does not fire;

### U3 — exact MLE fit and public surface (same commit)

Files:

* `crates/statforge/src/ts/arima.rs` — replace the CSS fit:
  * delete `CssProblem` and the private `nelder_mead`;
  * add `fn hannan_rissanen_start(y: &[f64], p: usize, q: usize) -> (f64, Vec<f64>, Vec<f64>)`,
    with the preliminary AR order
    `m = min(max(p + q, 1) + 3, n / 4, 12)`, OLS through
    `crate::ols::solve_qr`, residuals, and the second regression;
  * add `fn exact_fit(y, p, q) -> Result<ArimaFit>` running the multi-start
    (Hannan-Rissanen, zeros) through `numforge::optimize::bfgs` on the
    transformed parameters, with the Nelder-Mead fallback;
  * add `fn profile_standard_errors(...) -> Result<Vec<f64>>` with the
    central-difference Hessian and `se(sigma2) = sigma2 sqrt(2/n)`;
  * `Arima::fit` differences the series, validates, calls `exact_fit`, builds
    the struct, and stores `se` and `residuals`;
  * `Arima::forecast` uses the centred recursion and the stored innovations;
  * add `pub fn param_names(&self) -> Vec<String>`.
* `crates/statforge/src/lib.rs` — update the crate docs: exact MLE, the
  `intercept` meaning, `se`, no forecast intervals.
* `crates/statforge/src/ts/mod.rs` — module doc: point at exact MLE.

Public API:

```rust
pub struct Arima {
    pub ar: Vec<f64>,
    pub ma: Vec<f64>,
    pub intercept: f64,          // mean of the d-th differences
    pub d: usize,
    pub sigma2: f64,             // SSR / n_eff
    pub loglik: f64,
    pub aic: f64,
    pub order: (usize, usize, usize),
    pub residuals: Vec<f64>,     // one-step innovations, length n - d
    pub se: Vec<f64>,            // [intercept, ar..., ma..., sigma2]
}

impl Arima {
    pub fn fit(x: &[f64], p: usize, d: usize, q: usize) -> Result<Self>;
    pub fn forecast(&self, horizon: usize) -> Result<Vec<f64>>;
    pub fn param_names(&self) -> Vec<String>;
}
```

Validation rules:

* `p + q > 20` -> `Error::InvalidValue("p + q greater than 20 ...")`;
* `d > 2`, `n - d <= p + q + 2`, non-finite input, constant d-th differences
  -> `Error::InvalidValue` with the current message style;
* A BFGS `NotConverged` runs Nelder-Mead from the same start; if neither
  returns a finite candidate, the fit is `Error::Convergence`. A score test on
  the reported AR(1) fit keeps the gradient at `1e-4` or below;
* `horizon == 0` stays `Error::InvalidValue`; a horizon above 1,000,000 is
  also `Error::InvalidValue`, so a bad call cannot attempt a huge allocation.

Unit tests:

* the existing `ar1_recovers_its_coefficient_and_forecasts` and
  `arima_with_differencing_forecasts_on_the_original_scale` keep their
  assertions, tightened to `0.05` for `phi` and to the fixture-free exact
  likelihood at the reported coefficients;
* `exact_mle_is_at_least_the_likelihood_at_the_css_estimate`: compute the CSS
  estimate for AR(1) by OLS
  (its conditional sum of squares is the OLS regression on a lag), convert it
  to the centred parameterisation, and assert the exact-MLE `loglik` is `>=`
  the exact likelihood evaluated at that estimate (with a `1e-9` slack). This
  is the guarantee that holds: the fit maximises the exact likelihood.
* `ar1_forecast_has_the_closed_form`: `mu + phi (w_n - mu)` and the integrated
  `d = 1`/`d = 2` polynomial reconstruction;
* `aic_counts_the_mean_ar_ma_and_sigma2`: `aic == -2 loglik + 2(p+q+2)`;
* `intercept_is_the_mean_of_the_differences`: the fitted intercept is near the
  sample mean for a long white-noise-ish series;
* `standard_errors_are_positive_and_match_the_hessian`: finite/positive SEs and
  `se(sigma2) == sigma2 sqrt(2/n)`;
* `param_names_align_with_se`;
* errors: `d = 3`, `p + q = 21`, too-short after differencing, constant
  differences, `horizon = 0`, non-finite data;
* property: simulated AR(1) recovers `phi` within `4 * se[1]`.

Acceptance:

* all unit tests and the existing integration tests pass;
* the ARIMA fields are documented with `# Errors` on every fallible function;
* `cargo test -p statforge --doc` passes;
* clippy/fmt/doc clean;
* no `unwrap` on user data; the only `expect`s are on test fixtures.

## U4 — reference fixture, script and local gate

Files:

* create `scripts/arima_reference.py`:
  * the LCG recipes and five statsmodels fits from research §6.1;
  * `cov_type="approx"` for the standard errors, `params`, `llf`, `aic`,
    `sigma2`, four forecast means;
  * the independent Toeplitz likelihood at fixed coefficients for AR(1),
    MA(1), MA(2), ARMA(2,1) on the 12-point series;
  * `--check` refits and diffs the committed JSON at `1e-6` relative for
    optimizer-dependent values and `1e-9` for the Toeplitz values; exits 1 with
    the offending keys;
  * a header comment with the exact command:
    `.venv-bench/bin/python scripts/arima_reference.py`.
* create `crates/statforge/tests/golden/arima_reference.json`;
* create `crates/statforge/tests/arima.rs`:
  * the same LCG and data recipes as the script;
  * `serde_json` for the nested fixture (the line parser in
    `tests/regression.rs` only handles flat numeric rows);
  * five fits and the comparison table from research §6.1:
    `loglik`/AIC `1e-6`, `sigma2` `1e-5`, coefficients `1e-4`, SEs `1e-3`,
    forecasts `1e-4` (the two optimisers agree on the coefficients to ~`1e-4`,
    and a forecast inherits that difference);
  * the fixed-parameter likelihood checks at `1e-10` as a unit test, because
    the kernel is private, and the 12-point series constants;
  * a check that the series generators match the fixture's stored `first`,
    `last` and `sum` values (`1e-12` for first/last, `1e-10` for the sum because
    Python 3.12+ sums floats with compensation), so a diverging LCG fails loudly;
* `scripts/check.sh`: run `scripts/arima_reference.py --check` with the other
  fixture checks in the local gate.

Acceptance:

* `python scripts/arima_reference.py` writes a JSON fixture and
  `--check` passes twice in a row;
* `cargo test -p statforge --test arima` passes;
* the whole `cargo test --workspace` passes;
* `scripts/check.sh` includes the ARIMA `--check`; no GitHub Actions workflow is
  required;
* no fixture value is generated by `statforge`.

## U5 — docs, status, roadmap and benchmark

Files:

* `crates/statforge/benches/regression.rs` — add
  `arima_1e3` with a deterministic 1,000-point ARMA(1,1) series;
* `docs/design/statforge.md` — update the `ts` row: exact MLE, Kalman filter,
  observed-information SEs, no CSS;
* `docs/status/statistics.md` — update "Landed", "Verification", "Limitations"
  and "Outstanding"; record the measured KKT/gradient and fixture results;
* `ROADMAP.md` — strike the exact-MLE item and record the verification; do not
  overclaim beyond the measured cases;
* `docs/research/exact-mle-arima.md` and this plan — append a short "as built"
  note if the implementation differs;
* `docs/benchmarks.md` — only if the criterion number is compared or a
  cross-language claim is made; otherwise leave the table alone and record the
  benchmark name in the status file.

Acceptance:

* `cargo bench -p statforge --no-run` compiles;
* docs build with `RUSTDOCFLAGS="-D warnings"`;
* status/roadmap statements match what the tests actually prove;
* no line in `README.md` claims a speedup that was not measured.

## Review against the research doc

| Research decision | Covered by |
| --- | --- |
| exact likelihood of `d`-th differences, stationary init | U2 `innovations_loglik`, U3 `exact_fit` |
| `p = 0` state layout | U2 `state_space` and the MA tests |
| Lyapunov initial covariance | U2 `stationary_covariance` + identity test |
| profile `sigma2 = SSR/n` | U2 likelihood, U3 fit |
| Hannan-Rissanen start | U3 `hannan_rissanen_start` |
| PACF transform, MA minus sign | U2 transforms + property tests |
| BFGS central gradient + NM fallback | U3 `exact_fit` |
| observed-information SEs, sigma2 SE | U3 `profile_standard_errors` |
| centred forecast recursion + integration | U3 `forecast` |
| exact AIC count `p+q+2` | U3 test |
| statsmodels fixture, `cov_type="approx"` | U4 |
| independent Toeplitz oracle | U2 Rust test + U4 Python fixture |
| local `--check` | U4 |
| no new dependency | U1–U5 |
| limits (`d<=2`, `p+q<=20`, no seasonal/exog/missing) | U3 validation + U5 docs |

Contradictions found in review and fixed:

1. The research doc first proposed a `--check` split of `1e-8`/`1e-6`. The
   fixture is regenerated by the same statsmodels version, but BLAS and the
   optimiser path vary in the last digits. The plan uses `1e-6` for all
   optimizer-dependent values and `1e-9` for the Toeplitz values; the research
   doc is updated to match.
2. The research doc listed `se` in statsmodels order but did not say how a
   caller maps names. The plan adds `param_names()` and a test that it aligns
   with `se`.
3. The first draft said "merge" after each unit. The repository forbids direct
   pushes to `main`, so each unit is a commit on the feature branch and the
   branch is handed over for a PR. This is the merge unit.

## Verification loop per unit

```bash
cargo fmt --all --check
cargo clippy -p statforge --all-targets -- -D warnings
cargo test -p statforge
RUSTDOCFLAGS="-D warnings" cargo doc -p statforge --no-deps
```

U4 adds:

```bash
.venv-bench/bin/python scripts/arima_reference.py --check
cargo test -p statforge --test arima
```

U5 adds:

```bash
cargo bench -p statforge --no-run
```

The final workspace check is the AGENTS.md definition of done:

```bash
./scripts/check.sh
```

## As built (2026-12-09)

* U2 and U3 landed as one commit: the kernel has no caller until the public fit
  exists, and `dead_code` under `-D warnings` rejects that split.
* The benchmark is a 1000-point ARMA(1,1), not ARI(1,1,0); it measures 48.5 ms.
* Forecasts are compared at `1e-4` relative because independently optimized
  coefficients differ at the optimizer tolerance; `sigma2` is checked at
  `1e-5`.
* Standard errors use central differences with a one-sided fallback at the
  stationarity boundary; a mixed corner that is still invalid retries with a
  halved step. The kernel rejects nonstationary AR, non-invertible MA and
  non-positive-definite state covariances.
* Forecasts reject a horizon above 1,000,000 and use `try_reserve`, so a large
  request is an error, not an allocation abort.
* GitHub Actions is removed; `scripts/check.sh` is the local gate, and
  `--strict` turns a missing optional tool into a failure.
