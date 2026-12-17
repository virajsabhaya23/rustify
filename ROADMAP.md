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
| `plotforge` | SVG + PDF, 5 themes, 17 marks, ticks, legends, faceting, geo axes | |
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
4. ~~**`plotforge` minor log ticks**~~ — closed 2026-12-09. `Axes` used to
   compute the `2…9` minor positions and discard them, so a log axis with one
   or two decades had a single labelled tick. It now draws them on both spines
   at `Theme::minor_tick_len`. Eight view intervals match matplotlib 3.11.2's
   own axis to `1e-12` (`scripts/logtick_reference.py`, run with `--check` before a merge), and a
   scene-level test counts exactly 24 minors per axis for `1…1000`. Each axis's
   ticks are one path with a subpath per tick, so the log–log golden gains two
   elements for 72 ticks (32 x, 40 y) and goes 5,758 → 8,682 B SVG; no other
   golden changes.
5. ~~**`mathtext` root indices**~~ — closed 2026-12-09. `\sqrt[3]{x}` used to
   discard the `[3]` and warn. The index is now parsed as math and set in
   scriptscript style (0.49 em). matplotlib 3.11.2's mathtext engine reports
   the same 4.9 pt index on a 10 pt body; the width ratios of `\sqrt[3]{x}`,
   `\sqrt[10]{x}` and `\sqrt[n+1]{x}` to `\sqrt{x}` agree within 0.05
   (`scripts/mathtext_sqrt_reference.py`, run with `--check` before a merge). A one-digit index
   keeps the plain radical's width, as matplotlib does.
6. ~~**`mathtext` auto-sizing delimiters**~~ — closed 2026-12-09. `\left…\right`
   parses any delimiter (`(`, `[`, `\{`, `|`, angle brackets, and `.` for an
   invisible side), lays out the body, and scales the base glyph to cover it.
   A one-line body stays at text size; a fraction grows the glyph; nested
   delimiters grow outward. matplotlib 3.11.2's mathtext engine agrees on the
   glyph sequence and the normalized body/closing positions within 0.01
   (`scripts/mathtext_delim_reference.py`, run with `--check` before a merge). Scaled base glyphs
   are not TeX's stacked extension construction; this is documented.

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
* ~~**PNG export**~~ — decided 2026-12-14: no built-in raster backend. An
  in-crate PNG writer with an 8×8 bitmap font produced blocky text at 300 DPI
  and had no glyph for 11 of 19 probed math symbols; a `resvg` 0.51 bridge
  gives clean text but adds 62 crates, needs system fonts and is not
  byte-stable across machines.
  The bridge is documented with a tested recipe in `docs/png-bridge.md`;
  measurements are in `docs/plans/plotforge-png.md`.
* ~~**Violin plots**~~ — closed 2026-12-09. `Axes::violin` draws one Gaussian
  kernel-density estimate per `(label, samples)` group on a 64-point grid, with
  Scott's bandwidth and a median tick, scaled to each violin's own peak. Values
  match `scipy.stats.gaussian_kde` 1.18.1 at `1e-12` over three sample sets
  (`scripts/violin_reference.py`); the new golden is 10,323 B SVG / 10,986 B
  PDF. Groups without spread draw nothing. This was the first mark added after
  the `axes.rs` split.
* ~~**2D histogram and hexbin**~~ — closed 2026-12-10. `Axes::hist2d(x, y,
  bins_x, bins_y)` and `Axes::hexbin(x, y, gridsize)` bin paired samples with
  `numpy.histogram2d` semantics and matplotlib's two-grid hexagon geometry.
  Counts match NumPy 2.5.5 exactly and edges within `1e-12` over five cases
  (216 cells). The centres, counts, grid extent, hexagon polygon and colour
  range match matplotlib 3.11.2 within `1e-12` over 481 hexagon cells
  (`scripts/hist2d_reference.py`). Colours use the observed count range, as
  matplotlib does, and empty cells are kept at the bottom of the map. `0` bins
  select Freedman–Diaconis; `gridsize` is clamped to `1..=256`. The new golden
  is 44,384 B SVG / 36,472 B PDF.
* ~~**Stream graphs**~~ — closed 2026-12-11. `Axes::stream(x, series)` fills
  one band per `(label, values)` series with matplotlib's `stackplot`
  `baseline="wiggle"`: `b = -(1/m) * sum_i y_i * (m - 0.5 - i)`, then a
  cumulative stack. Band edges and the drawn polygon match matplotlib 3.11.2
  within `1e-12` over seven cases and 256 edges (`scripts/stream_reference.py`);
  a single series is centred on zero. One layer per series keeps the theme
  colours and legend keys separate, and a non-finite sample splits every band.
  The new golden is 9,490 B SVG / 10,937 B PDF.
* ~~**Polar axes**~~ — closed 2026-12-11. `Axes::polar()` draws a
  full-circle panel with the angle in radians on `x` and the radius on `y`;
  angles outside `0..2π` wrap. Line, scatter and step marks match
  matplotlib 3.11.2's polar `transData` at `1e-9` over five cases and 131
  normalized points (`scripts/polar_reference.py`), including a positive
  radial minimum; the default theta ticks are `0°`…`315°` in 45° steps, and
  explicit ticks are labelled in whole degrees (`57°`, `360°`). The legend
  sits in its own right-hand column, clear of the theta labels. The new golden
  is 13,721 B SVG / 14,271 B PDF.
* ~~**Legend solver**~~ — closed 2026-12-14. `LegendPos::Best` rasterizes the
  exact mark primitives the renderer paints into a 2 pt ink grid and builds a
  summed-area table, so one rectangle costs one lookup. It tries matplotlib
  3.11.2's ten `loc="best"` positions in order and takes the first with no ink;
  when all are covered it scans every fit position and takes the least-ink
  rectangle. Tall legends wrap into columns. Eight matplotlib anchor cases, the
  centred frame case and an off-anchor pocket match the reference
  (`scripts/legend_reference.py`); a labelled 100k-point line stays bounded. The
  new golden is 11,522 B SVG / 12,047 PDF; line+scatter, grouped bar, stream
  and log–log goldens moved to the new positions. 678 tests.
* ~~**`serde` scene representation**~~ — closed 2026-12-14. The optional
  `serde` feature derives `Serialize`/`Deserialize` for `Scene` and every type
  it contains, with `snake_case` tags; `mathtext/serde` covers `TextRun` and
  `FontFace`. A cache uses the versioned `ScenePayload`; unknown versions and
  unknown fields are errors, so a newer payload cannot be rendered without its
  new data. A Python-built fixture with all four primitive variants, a nested
  group and two mixed text runs round-trips exactly
  (`scripts/scene_reference.py --check`). All eleven golden scenes keep
  `PartialEq` and re-render byte-identical SVG and PDF after a round-trip. The
  first run showed that `serde_json` does not preserve every `f64` bit by
  default; plotforge's tests enable `float_roundtrip`, and callers must do the
  same. 682 tests with the feature (678 default).
* ~~**Linear minor ticks and minor grid lines**~~ — closed 2026-12-14,
  closing the remaining documented limitation after the 0.2 list itself was
  already closed. `Axes::minor_ticks(true)` places minor ticks on a linear axis with
  matplotlib 3.11.2's `AutoMinorLocator` rule: 5 subdivisions when the major
  step is 1, 2.5, 5 or 10 times a power of ten, and 4 otherwise.
  `Axes::minor_grid(true)` draws those positions (and the log minors) at half
  the major grid width and 55 % alpha, and enables linear minors. Explicit
  ticks suppress minors; both switches are off by default, so existing output
  is unchanged. 11 cases and 193 positions match matplotlib at `1e-12`
  (`scripts/minortick_reference.py`); the new golden is 12,964 B SVG /
  10,535 B PDF. 690 tests (694 with `serde`).
* ~~**Colour bars**~~ — closed 2026-12-14. `Layer::colorbar()` draws a vertical
  bar for heatmap, 2D-histogram, hexbin and contour layers; `Axes::colorbar()`
  attaches it to the first supported layer. The bar uses that layer's own value
  range and colour map, shares the panel's top and bottom, and reserves a
  right-hand strip with its ticks and labels. `Layer::colorbar_label()` and
  `Axes::colorbar_label()` add one rotated label outside the tick labels; units
  are part of the string. A label that does not fit is omitted and the bar
  remains. The 11 ranges and 74 visible tick positions match
  matplotlib 3.11.2's tick values and normalised positions at `1e-12` (the strip
  geometry and tick-label format differ; `scripts/colorbar_reference.py`, run
  with `--check` before a merge). It is off by default, so the thirteen existing
  goldens are unchanged; the four-panel golden is 87,895 B SVG / 66,576 B PDF,
  and the labelled golden is 16,444 B SVG / 13,916 B PDF. 712 tests (716 with
  `serde`).
* ~~**Per-layer colour maps and log colour norm**~~ — closed 2026-12-15.
  `Layer::cmap(ColorMap)` and `Layer::color_norm(ColorNorm)` set the map and
  norm for heatmap, 2D-histogram, hexbin and contour layers, and a colour bar
  uses the same pair. Existing `LayerKind::Heatmap`/`Contour` `cmap` fields
  remain honoured, and public `Layer::color_range()` exposes the painted range.
  `ColorNorm::Log` maps over `log10`, omits non-positive values (empty histogram
  bins are left blank), autoscales from the smallest positive value and draws
  decade colour-bar ticks; wide ranges thin decades to the height tick budget.
  31 mapping outputs over four ranges, five autoscale grids, 36 visible decade
  ticks over twelve narrow colour-bar ranges and eight wide-range tick sets are
  checked against matplotlib 3.11.2 (`scripts/colornorm_reference.py`, run with
  `--check` before a merge). The wide test also fixed
  `fmt::general`/`fmt::scientific` snapping finite values below `5e-13` to zero.
  The defaults do not move, so the fourteen existing goldens are unchanged; the
  new golden is 30,192 B SVG / 23,873 B PDF. 734 tests (738 with `serde`).
* ~~**Stream graph baselines**~~ — closed 2026-12-16.
  `StreamBaseline::{Zero, Sym, Wiggle, WeightedWiggle}` and
  `Axes::stream_with_baseline` add matplotlib's four `stackplot` baselines;
  `Axes::stream` remains the `wiggle` shorthand and `stats::stream_bands_with`
  exposes the layouts directly. 36 cases (nine datasets × four baselines,
  1,092 band edges and 2,252 polygon vertices) match matplotlib 3.11.2 at
  `1e-12` (`scripts/stream_reference.py`, run with `--check` before a merge),
  including mixed signs, zero-thickness ends, zero totals and a single series
  crossing zero. The new four-panel golden is 20,270 B SVG / 20,311 B PDF; the
  fifteen existing goldens are unchanged; 745 tests (749 with `serde`).
* ~~**GeoScatter colour maps, norms and colour bars**~~ — closed 2026-12-17.
  `Axes::geo_scatter_values(points, values)` colours geographic points by value
  through `Layer::cmap` and `Layer::color_norm`; `Axes::geo_scatter` remains
  the flat-colour mark. A linear norm maps the finite value range, and
  `ColorNorm::Log` maps the positive range and omits non-positive or non-finite
  values. Value-coloured points support `Layer::colorbar` and a labelled bar on
  a geographic axes with a non-zero range; `Axes::colorbar` skips unusable
  layers. Five matplotlib 3.11.2 scatter cases (23 values) match the
  autoscaled range and mapped coordinate at `1e-12`
  (`scripts/colornorm_reference.py`, run with `--check` before a merge). The
  new two-panel golden is 132,185 B SVG / 124,589 B PDF; the sixteen existing
  goldens are unchanged; 757 tests (761 with `serde`).
* ~~**Horizontal colour bars**~~ — closed 2026-12-17.
  `Layer::colorbar_orientation(ColorbarOrientation::{Vertical, Horizontal})`
  and `Axes::colorbar_orientation` place the bar in a fixed strip below the
  panel and its x-axis labels. The bar shares the panel width, its linear or
  log tick labels are fitted to that width and thinned when needed, and the
  optional label is centred below the ticks; a label that does not fit is
  dropped first and the bar is skipped if the panel would fall below
  `MIN_PANEL`. Vertical output is unchanged. Wide (74 ticks), narrow (54 ticks)
  and horizontal log (12 ticks) ranges match matplotlib 3.11.2 at the recorded
  bar lengths (`scripts/colorbar_reference.py`, run with `--check` before a
  merge). The new two-panel golden `colorbar_horizontal` is 31,923 B SVG /
  24,912 B PDF; the seventeen existing goldens are unchanged; 773 tests (777
  with `serde`).

### `mathtext`
* `\begin{matrix}` and other environments.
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
  `scripts/contrasts_reference.py --check` before each merge. Coding applies inside
  interactions, and `DesignSpec::apply` reuses the same coding on new data.
  An explicit `Treatment` is normalized to the short `C(g)` label; full-rank
  `0 + C(g)` dummy coding is still not supported.
* Exact MLE ARIMA (Kalman filter) instead of conditional sum of squares.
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

* ~~Split `plotforge/src/axes.rs`~~ — closed 2026-12-09. The file is now 933
  lines of layout and the `Axes` façade; marks (527 lines), legend (223) and
  ticks (207) live in `axes/{marks,legend,ticks}.rs`. A pure move: all six SVG
  and six PDF goldens are byte-identical and the 158 `plotforge` tests pass
  unchanged. This unblocks the 0.2 mark work (violin, hexbin, polar).

* Publish to crates.io under `MIT OR Apache-2.0` after an API review; `0.1.0`
  first, then follow semver.
* Python wheels for `plotforge`, `numforge`, `statforge` via the `bindings/python`
  crate (PyO3 + maturin). The binding surface exists; wheels are not built
  yet.
* A Quarto/Markdown figure pipeline? Only if a user asks; not a goal.
* WASM demo page: `plotforge` is `no-fs` in its core and already compiles to
  `wasm32-unknown-unknown`.

## Explicit non-goals

* A GUI toolkit, a notebook replacement, or a dataframe engine (use `polars`).
* Re-implementing BLAS, FFT or GPU kernels (use `nalgebra`, `rustfft`, `burn`).
* A JavaScript charting library. The live server sends SVG; that is the point.
* Bit-for-bit matplotlib compatibility. We target the *figures people publish*,
  not matplotlib's API.
