# Status — lead (mathtext, geoproj, integration, docs, release)

Updated 2026-12-17.

## Landed

* Workspace skeleton: seven library crates + `benchcmp`, resolver 3, edition
  2024, `unsafe_code = "forbid"`, `missing_docs`, clippy `all` + `pedantic`.
* `mathtext`: TeX-subset parser, AFM metrics, box layout,
  fractions/radicals/accents/scripts, mixed prose+math, strict mode, golden file.
* `geoproj`: 8 projections with inverses, graticule, great-circle
  densification, antimeridian clipping, goldens for Robinson edges.
* Integration: fixed two reported workspace blockers (missing
  `plotforge-live/benches/protocol.rs`, lint-group priority), fixed the
  `assemble` sign bug, added documented crate-level lint allows, wired
  `benchcmp`.
* Evidence: PyPI/crates.io/GitHub snapshot (2026-12-06), gap analysis with an
  explicit scoring rubric, measured Python-vs-Rust benchmark table.
* `numforge::interp::CubicSpline::eval_many`: one validating pass, then a
  forward-cursor (sorted) or binary-search (unsorted) evaluation loop with the
  interval hoisted into locals; 90.1 µs → 19.6 µs for 10k points against the
  per-point API in one criterion run (4.6×), and 1.9× SciPy vector-to-vector.
* `plotforge-live` reset bug, root-caused: macOS lets an accepted socket
  inherit the listener's non-blocking flag (POSIX leaves this unspecified), so a
  handler that won the race against the client's request read `WouldBlock` and
  dropped the connection — the client saw `ConnectionReset`. `handle` now clears
  the flag explicitly. The regression test (connect, wait 50 ms, then send)
  fails 8/8 without the line and passes with it. Separately, a transient
  `accept` failure no longer ends the loop and the connection counter is an RAII
  guard, so a panicking thread cannot leak a slot.
* `plotforge` SVG throughput: `fmt::push_num` rounds the mantissa with exact
  integer arithmetic (byte-identical to `{:.3}`, ties-to-even) and the SVG writer
  streams into the document buffer, taking 100k-line SVG from 15.81 to 2.33 ms in
  criterion (5.6× against matplotlib) and PDF to 2.6×.
* `statforge` p-values delegate to `numforge::dist` survival functions; the
  duplicated beta/gamma kernels are gone. 145 reference p-values (142 SciPy
  distributions, 3 end-to-end statsmodels tests), worst 5.4e-11 relative at one
  million degrees of freedom. `numforge` gained `sf`, `FisherF`, a stable
  `ln_beta` branch and `betainc_q`, with NaN/infinity edge tests.
* `plotforge` 2D histograms and hexbins: `hist2d` counts match
  `numpy.histogram2d` exactly and edges within `1e-12` over five cases (216
  cells, Freedman–Diaconis included); `hexbin` matches matplotlib 3.11.2's
  centres, counts, extent, polygon and colour range within `1e-12` over 481
  cells, empty cells included. The new 44,384 B SVG / 36,472 B PDF golden was
  rasterised and inspected.
* `plotforge` stream graphs: `Axes::stream` fills one band per series with
  matplotlib's `stackplot` `baseline="wiggle"`. Band edges and polygons match
  matplotlib 3.11.2 at `1e-12` over seven cases (256 edges); one series is
  centred on zero, and a non-finite sample splits every band. The new golden is
  9,490 B SVG / 10,937 B PDF.
* `plotforge` polar axes: `Axes::polar()` maps radians to a full circle with
  theta 0° right and counter-clockwise, wrapping angles outside a turn. Line,
  scatter and step geometry matches matplotlib 3.11.2's polar `transData` at
  `1e-9` over five cases (131 normalized points, wrapped angles and a positive
  radial minimum included); default theta ticks (`0°`…`315°`), explicit theta
  labels (`57°`, `360°`) and explicit radial ticks agree. Other marks are
  skipped, including from the radial scale and legend, and the legend sits in
  its own column clear of the labels. A mixed `45°` text run no longer loses
  its digits in PDF: WinAnsi is tried before Symbol. The new golden is
  13,721 B SVG / 14,271 B PDF.
* `plotforge` legend solver: `LegendPos::Best` rasterizes the exact primitives
  the renderer paints into a 2 pt ink grid, then scores candidates from a
  summed-area table. It tries matplotlib 3.11.2's ten `loc="best"` positions in
  order and takes the first with no ink; if all are covered it scans the panel
  and takes the least-ink position. Tall legends wrap into columns. Eight
  anchor cases, the centred frame and an off-anchor pocket match the matplotlib
  reference (`scripts/legend_reference.py`); a 24-entry legend wraps
  inside a short panel, and a labelled 100k-point line stays bounded. The new
  golden is 11,522 B SVG / 12,047 PDF; line+scatter, grouped bar, stream and
  log–log goldens moved. 678 tests.
* `plotforge` scene caching: the optional `serde` feature derives
  `Serialize`/`Deserialize` for `Scene` and its types, with `mathtext/serde`
  covering `TextRun` and `FontFace`. A versioned `ScenePayload` rejects unknown
  versions and unknown fields. A Python-built 3,498 B fixture with all four
  primitive variants round-trips exactly, and all eighteen golden scenes re-render
  byte-identical SVG and PDF after a round-trip. The first run exposed a 1 ULP
  coordinate shift from `serde_json`'s default parser; plotforge's tests enable
  `float_roundtrip`, and its docs tell callers to do the same. 691 tests with the
  feature, 687 default.
* `plotforge` PNG spike: an in-crate deflate + 8×8 bitmap font was compared
  with a `resvg` 0.51 bridge on one figure. The bitmap path is blocky at 300
  DPI and misses 11 of 19 probed math glyphs; the bridge is clean but adds 62
  crates and needs system fonts, so it is documented (`docs/png-bridge.md`) and
  not a dependency. The roadmap item is closed as a decision.
* `plotforge` linear minor ticks and minor grid: `Axes::minor_ticks(true)` uses
  matplotlib 3.11.2's `AutoMinorLocator` rule (5 subdivisions for a step with
  mantissa 1, 2.5, 5 or 10, otherwise 4), and `Axes::minor_grid(true)` draws
  those positions at half the major width and 55 % alpha, enabling the ticks on
  a linear axis. 11 major sets and 193 positions match matplotlib within
  `1e-12`; a scene test counts 16 minors per axis, and the new golden is
  12,964 B SVG / 10,535 B PDF. Existing goldens did not move; 690 tests (694
  with `serde`).
* `plotforge` colour bars: `Layer::colorbar()` marks a heatmap, 2D histogram,
  hexbin or contour layer and `Axes::colorbar()` picks the first supported
  layer with a value range. The vertical strip uses the layer's own range and
  colour map, shares the panel's top and bottom, and reserves its tick labels
  and an optional rotated label on the right. `Layer::colorbar_label()` and
  `Axes::colorbar_label()` take one string with units; placement tests assert
  the label clears the ticks and stays in the strip. Eleven matplotlib 3.11.2
  ranges and 74 visible tick positions match within `1e-12`
  (`scripts/colorbar_reference.py --check`); the four-panel golden is
  87,895 B SVG / 66,576 B PDF and the labelled golden is 16,444 B SVG /
  13,916 B PDF. Existing goldens did not move; 712 tests (716 with `serde`).
* `plotforge` per-layer colour maps and log colour norm: `Layer::cmap(ColorMap)`
  and `Layer::color_norm(ColorNorm)` set the map and norm for heatmap, 2D
  histogram, hexbin and contour layers; a colour bar uses the same pair.
  Existing `LayerKind::Heatmap`/`Contour` `cmap` fields remain and are honoured,
  and `Layer::color_range()` exposes the painted range. `ColorNorm::Log` maps
  over `log10`, omits non-positive values (empty histogram bins are left blank),
  autoscales from the smallest positive value and draws decade colour-bar ticks;
  wide ranges thin decades to the height tick budget. 31 mapping outputs over
  four ranges, five autoscale grids, 36 visible decade ticks over twelve narrow
  ranges and eight wide-range tick sets are checked against matplotlib 3.11.2
  (`scripts/colornorm_reference.py`). The wide test also exposed and fixed
  `fmt::general`/`fmt::scientific` collapsing finite values below `5e-13` to
  zero. The new golden is 30,192 B SVG / 23,873 B PDF. Existing goldens did not
  move; 734 tests (738 with `serde`).
* `plotforge` stream graph baselines: `StreamBaseline::{Zero, Sym, Wiggle,
  WeightedWiggle}` and `Axes::stream_with_baseline` add matplotlib's four
  `stackplot` baselines; `Axes::stream` remains the `wiggle` shorthand and
  `stats::stream_bands_with` exposes the layouts directly. 36 cases (nine
  datasets × four baselines, 1,092 band edges and 2,252 polygon vertices) match
  matplotlib 3.11.2 at `1e-12` (`scripts/stream_reference.py --check`),
  including mixed signs, zero-thickness ends, zero totals and a single series
  crossing zero. The new four-panel golden is 20,270 B SVG / 20,311 B PDF; the
  fifteen existing goldens did not move; 745 tests (749 with `serde`).
* `plotforge` geographic scatter colour scales: `Axes::geo_scatter_values`
  colours projected points by value through `Layer::cmap` and
  `Layer::color_norm`; `Axes::geo_scatter` stays flat-colour. A log norm omits
  non-positive and non-finite points, and value-coloured points support
  `Layer::colorbar` with a label on a geographic axes with a non-zero range;
  `Axes::colorbar` skips unusable layers. Five matplotlib 3.11.2 scatter cases
  (23 values) match ranges and mapped coordinates at `1e-12`
  (`scripts/colornorm_reference.py --check`). The new two-panel golden is
  132,185 B SVG / 124,589 B PDF; the sixteen existing goldens did not move; 757
  tests (761 with `serde`).
* `plotforge` horizontal colour bars: `ColorbarOrientation::{Vertical,
  Horizontal}` and `Layer::colorbar_orientation`/`Axes::colorbar_orientation`
  place the bar below the panel and its x-axis labels, sharing the panel width.
  Width-fitted linear and log ticks avoid overlap, and the optional label is
  centred below the ticks and dropped first when space is tight. The matplotlib
  3.11.2 reference (74 wide linear, 54 narrow linear and 12 horizontal log
  ticks) matches at `1e-12` (`scripts/colorbar_reference.py --check`). The new
  two-panel golden is 31,923 B SVG / 24,912 B PDF; the seventeen existing
  goldens did not move; 773 tests (777 with `serde`).
* `plotforge` PDF output is pinned by eighteen committed byte goldens, beside SVG.
* `plotforge` violins: `Axes::violin` draws a Gaussian KDE per group (Scott
  bandwidth, 64-point grid) with a median tick and a 30 % fill that `fill_alpha`
  overrides. Values match `scipy.stats.gaussian_kde` 1.18.1 at `1e-12` over 75
  density values; a new 10,323 B SVG / 10,986 B PDF golden pins the geometry.
* `plotforge` scatter batching: opaque markers share one path with a subpath
  each (10k points: 10,008 → 9 `<path>` elements, 2,398,269 → 2,128,296 B SVG,
  −11.3%; PDF −12.7%). A unit test compares the batched ops with the old
  per-marker ops bit-for-bit, and the rasterised golden differs by at most one
  channel step. Translucent layers stay per-marker for blending.
* `statforge` gained sum, Helmert and orthogonal-polynomial contrasts beside
  treatment coding, with `patsy`-compatible matrices and column names. All four
  codings match statsmodels 0.15.0 coefficients, standard errors and R² on a
  20-row fixture (`1e-11`); `scripts/contrasts_reference.py --check` guards the
  fixture before each merge.
* `mathtext` supports `\sqrt[n]{…}`: the optional argument is parsed as math and
  set in scriptscript style (0.49 em), with the baseline under the radical bar.
  matplotlib 3.11.2's mathtext engine uses 4.9 pt on a 10 pt body and the same
  width ratios; `scripts/mathtext_sqrt_reference.py --check` runs before each merge. A
  one-digit index does not move the radicand, matching matplotlib.
* `mathtext` supports `\left…\right`: any ASCII delimiter, `\{`/`\}`, angle
  brackets and `.` for an invisible side. The body is parsed up to the matching
  `\right`; the base glyph is scaled until it covers the body. A one-line body
  keeps the text size and nested delimiters grow outward. matplotlib 3.11.2's
  mathtext engine agrees on the glyph sequence and the normalized body and
  closing positions within 0.01; `scripts/mathtext_delim_reference.py --check`
  runs before each merge.
* `statforge`'s IRLS dense linear algebra moved onto `numforge::linalg`: the
  private Cholesky factor, triangular solve and inverse are deleted, and one
  `Cholesky` buffer serves the whole fit. The 200-row logit fixture is
  bit-identical, pinned by a test that keeps the deleted loops as a witness;
  criterion reports no measurable speed change (45.13 → 44.52 ms, −0.5%,
  p = 0.48). The factor itself is checked against NumPy on five SPD matrices.
* Docs: README, ROADMAP, AGENTS, api-contracts, six design docs, this status dir.

## Verification

`cargo fmt --check` clean · `cargo clippy --workspace --all-targets -D warnings`
clean · `cargo test --workspace` = **773 passed, 0 failed** ·
`cargo test --workspace --features serde` = **777 passed, 0 failed** · golden
files committed for mathtext and eighteen plotforge figures in SVG and PDF.

## Known problems

* The last benchmark loss (100k-line SVG, 0.85×) is closed: `fmt::push_num`
  reproduces `{:.3}` with exact integer arithmetic on the mantissa and the SVG
  writer streams into the document buffer, so the row is 5.6× (2.64 vs 14.8 ms)
  and PDF is 2.6×. Four former losses were fixed. Spline evaluation was
  a harness artefact — SciPy was called once on a vector while we called `eval`
  per point — and `CubicSpline::eval_many` now measures 1.9× faster than SciPy,
  4.6× faster than the per-point loop. HC3 built a dense `p × p` matrix per
  observation; rank-one accumulation took it from 8.9 ms to 3.6 ms, 1.55×
  faster than statsmodels' 5.55 ms. Binomial GLM IRLS refactored the weighted
  design with a fresh QR every iteration; equilibrated normal equations with a
  verified-score guard took it from 130.3 ms to 37.8 ms, 2.31× faster than
  statsmodels' 87.2 ms on the same bytes. The 0.2 linear-algebra move kept that
  fit bit-identical and reported no measurable change (45.13 → 44.52 ms,
  p = 0.48). The old HC3 row's 0.51× compared
  against a cached statsmodels call misread as 4.71 ms (it was 4.71 µs); the
  baseline harness now fits a fresh model per sample. All three are pinned by
  reference tests.
* `learnforge` differentiation is thin per the gap analysis. Decision requested
  from the user; options are in `ROADMAP.md`.
* PDF is base-14 only; Greek maps to Symbol, non-WinAnsi becomes `?` (documented).
* No built-in PNG. The documented `resvg` bridge needs system fonts and is not
  byte-stable across machines; it is a recipe, not a crate feature.

## Next

The `learnforge` keep/drop decision, and approval to rewrite the 69 MB of
committed build artifacts out of history. The 0.2 duplication debts, the
scatter file-size item and `statforge` contrasts are closed.
