# Roadmap

Status: 0.1 is **shipped as source**: six release crates plus `learnforge`
(experimental, outside the release set), all tests green, benchmarks measured.
Nothing is published to crates.io: every crate has `publish = false` until the
API stabilises.

## 0.1 — what exists

| Crate | Status | Tests |
| --- | --- | --- |
| `mathtext` | TeX-subset layout, metrics, mixed prose/math | see `README.md` |
| `geoproj` | 8 projections with inverses, graticules, antimeridian, great circles | |
| `plotforge` | SVG + PDF, 5 themes, 13 marks, ticks, legends, faceting, geo axes | |
| `plotforge-live` | document model, widgets, server-rendered SVG, standalone HTML | |
| `numforge` | special functions, quadrature, RK45, optimisation, interpolation, distributions | |
| `statforge` | formula OLS/WLS/GLM, robust SEs, diagnostics, ANOVA, ARIMA | |
| `learnforge` | **experimental**, outside the release set: transformers, estimators, pipeline, CV, grid search, metrics | |

## 0.2 — correctness and performance debt (highest priority)

These are the honest losses from `docs/benchmarks.md` and the limitations the
crate docs list. All the 0.2 correctness, duplication and file-size debts are
closed, with measurements below; the design doc's 4× GLM target is still a miss
at 2.31×, as recorded below. None is a wish list.

1. ~~**`statforge` p-values → `numforge::dist`**~~ — closed 2026-12-09.
   `statforge` now calls the survival functions of `StudentT`, `FisherF`,
   `ChiSquared` and `Normal`, and its own beta/gamma kernels are deleted.
   `numforge::dist` gained direct `sf` methods and the F distribution. The move
   also forced a stable `ln_beta` for one large and one small shape, and a direct
   beta upper tail: a million-degree t tail used to lose ten digits to
   cancellation. Checked against 145 references: 142 SciPy distribution values
   plus 3 end-to-end statsmodels tests (`scripts/pvalue_reference.py`).
2. ~~**`statforge` dense linear algebra → `numforge::linalg`**~~ — closed
   2026-12-09. `numforge::linalg` gained `Cholesky`, a factor with one reusable
   buffer; `statforge`'s private Cholesky factor, triangular solve and triangular
   inverse are deleted. IRLS refactors into the same buffer each iteration,
   solves both triangular passes into a caller-owned step vector, and builds the
   covariance from `Cholesky::inverse_lower`. The 200-row logit fixture produces
   bit-identical coefficients, standard errors, deviance, log-likelihood and
   fitted means; a unit test keeps the deleted loops as a witness and asserts
   bit equality of the factor, the step and the triangular inverse. Criterion
   reports no measurable speed change on the logit benchmark (45.13 → 44.52 ms,
   −0.5%, p = 0.48), which is expected for a 121-element factor; the win is the
   deleted duplicate kernels. The factor is checked against NumPy's factor, LU
   solve and triangular inverse on five SPD matrices
   (`scripts/linalg_reference.py`).
3. ~~**`plotforge` scatter batching**~~ — closed 2026-12-09. Opaque scatter and
   geo-scatter layers emit one path with one subpath per marker. A 10k-point
   scatter figure drops from 10,008 `<path>` elements and 2,398,269 B to 9
   elements and 2,128,296 B (−11.3% SVG); its PDF goes 2,446,778 → 2,136,809 B
   (−12.7%). The geometry did not move: a unit test compares the batched ops
   with the old per-marker ops bit-for-bit for all seven shapes, and the
   rasterised line+scatter golden differs from the previous render by 24 pixels
   of at most one channel step. Translucent markers stay one element each,
   because merging them would change how overlapping points blend.
4. ~~**`statforge` GLM dispersion**~~ — closed 2026-12-10. Gaussian and Gamma
   standard errors now include the estimated Pearson dispersion
   (`χ²_P / df_resid`), exposed as `Glm::scale`; binomial and Poisson keep the
   fixed scale of 1. On the Gamma fixture the standard errors fall 4.87× to
   statsmodels' `bse` values (0.2550 → 0.05237), and the Gaussian GLM now
   reproduces the OLS standard errors to `1e-10`. `scripts/glm_reference.py` pins
   the scaled errors, the scale and the p-values; an independent test rebuilds
   the Pearson sum and `(X'X)⁻¹` from the data.

The 0.1 `plotforge` debts are closed, measured on 2026-12-07. Coordinate
formatting was 59.3 ns per number and 11.9 ms of a 15.8 ms render; `fmt::push_num`
now rounds the mantissa with exact integer arithmetic (byte-identical to `{:.3}`,
ties-to-even, checked by differential proptests — random bit patterns, a dense
coordinate range, exact ties, the large-magnitude branch — and by the six
goldens) and the SVG writer streams into the document buffer. A 100k-point line
goes **16.4 ms → 2.64 ms**, which is **5.6×** matplotlib instead of 0.85×; PDF
shares the formatter and goes 15.8 → 6.26 ms (2.5× internally, **2.6×** against
matplotlib's 16.4); 10k scatter goes **21.6 → 2.68 ms** (8× internally, **20.7×**
against matplotlib's 55.6). The `PathOp` half of this hypothesis was wrong:
building 100k ops costs 0.68 ms; the cost was the temporary strings around them.
Batching scatter markers was a file-size item and is closed above (item 3).

The 0.1 binomial-GLM loss is closed: IRLS solves equilibrated normal equations
with a verified-score guard and a QR fallback, 2.31× faster than statsmodels
(`docs/benchmarks.md`). Reusing one QR factorisation across iterations, which
this item used to propose, is not possible — the weights change every step. The
design doc's 0.1 target of 4× is still a miss at 2.31×; closing it needs either
a sparse/streaming cross-product or a linearly-converging Poisson starting
point, not another refactor of the solve.

## 0.2 — API and feature work

### `plotforge`
* PNG export via an optional `raster` feature (own deflate + bitmap font, or a
  documented `resvg` bridge — decide with a spike, do not ship half-quality text).
* Violin plots, 2D histogram/hexbin, stream graphs, polar axes.
* Minor log ticks (computed but not drawn in 0.1).
* A proper legend solver (current placement is a density heuristic).
* `serde` representation of `Scene` for caching and remote rendering.

### `mathtext`
* `\left…\right` auto-sizing delimiters, `\begin{matrix}`, `\sqrt[n]{}`.
* Kerning pairs for the base-14 faces; optional OpenType shaping behind a feature.
* A `strict` parse mode exposed as a build-time lint for figure labels.

### `geoproj`
* Ellipsoidal (PROJ-compatible) variants for Albers/LCC/TM, behind a feature.
* Natural Earth coastline data as an optional crate (no embedded blobs in core).
* Conic and interrupted projections (Goode homolosine).

### `plotforge-live`
* WebSocket push for streaming data (currently request/response only).
* Server-side sessions (one document per process today).
* Auth hook and per-user state; TLS is explicitly out of scope (put it behind a
  reverse proxy).

### `numforge`
* Stiff ODE solvers (BDF/Radau), `solve_bvp`.
* Multi-dimensional quadrature, `quad_vec`.
* FFT is deliberately delegated to `rustfft`.
* Vectorised distribution evaluation over slices (`cdf_many`, `ppf_many`).

### `statforge`
* ~~Sum/Helmert/polynomial contrasts~~ — closed 2026-12-09. `C(g, Sum)`,
  `C(g, Helmert)` and `C(g, Poly)` join the default `C(g)` treatment coding.
  The reduced-rank matrices and default column names match `patsy` 1.0, so
  coefficients and standard errors agree with `statsmodels`: four fits on one
  20-row frame match to `1e-11`, pinned by
  `tests/golden/contrasts_reference.json` and
  `scripts/contrasts_reference.py --check` in the local gate. Coding applies inside
  interactions, and `DesignSpec::apply` reuses the same coding on new data.
  An explicit `Treatment` is normalized to the short `C(g)` label; full-rank
  `0 + C(g)` dummy coding is still not supported.
* ~~Exact MLE ARIMA (Kalman filter) instead of conditional sum of squares~~ —
  closed 2026-12-09. The Gaussian likelihood of the `d`-th differences now comes
  from an innovations-form Kalman filter initialised at the stationary ARMA
  covariance, with the variance concentrated out, a PACF transform that enforces
  stationarity and invertibility, and BFGS with a Nelder–Mead fallback. Fits
  report observed-information SEs and integrate forecasts back over the
  differences. Five statsmodels 0.15.0 fits and four fixed-parameter Toeplitz
  likelihoods pin it; `scripts/arima_reference.py --check` runs in the local
  gate. Invalid AR/MA coefficients are rejected, and boundary standard errors
  use a one-sided step. A 1000-point ARMA(1,1) fit takes 48.5 ms (criterion).
* Mixed-effects and survival models: out of scope until the core is stable.

### `learnforge` — scope decision required
The gap analysis ranks it last (gap 3.5, differentiation 4/10) because
`anofox-ml` already covers pipeline + CV + grid search. Options, in preference
order:
1. Add a `linfa` adapter and position it as "the sklearn-shaped façade over
   Rust estimators" (reuse, do not rewrite).
2. Fold the useful parts (metrics, CV, `Table`) into `statforge` and archive the
   estimators.
3. Keep as-is for reference, with the README stating the differentiation is
   educational rather than competitive.

Not decided in 0.1 because it does not block anything else.

## 0.3 — ecosystem

* Split `plotforge/src/axes.rs` (1,778 lines, the last monolith) along its
  responsibilities — scales, ticks, layout, marks — before adding more marks.
  Tracked here because review has flagged it twice and it keeps absorbing
  features.

* Publish to crates.io under `MIT OR Apache-2.0` after an API review; `0.1.0`
  first, then follow semver.
* Python wheels for `plotforge`, `numforge`, `statforge` via the `bindings/python`
  crate (PyO3 + maturin). The binding surface exists; wheels are not built by
  the local gate yet.
* A Quarto/Markdown figure pipeline? Only if a user asks; not a goal.
* WASM demo page: `plotforge` is `no-fs` in its core and already compiles to
  `wasm32-unknown-unknown`.

## Explicit non-goals

* A GUI toolkit, a notebook replacement, or a dataframe engine (use `polars`).
* Re-implementing BLAS, FFT or GPU kernels (use `nalgebra`, `rustfft`, `burn`).
* A JavaScript charting library. The live server sends SVG; that is the point.
* Bit-for-bit matplotlib compatibility. We target the *figures people publish*,
  not matplotlib's API.
