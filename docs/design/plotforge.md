# Design: `plotforge` — publication-oriented vector figures

Owner: Visualization agent · Status: 0.1 built · Contract: `docs/api-contracts.md` §4

## Problem

`matplotlib` is downloaded **207.7M times/month** and remains the default for
figures that go into papers. Rust's most-used plotting crate, `plotters`, has
**74.9M downloads in 90 days** but last released **2024-09-08**, and it is a
*drawing* toolkit: you place shapes on a canvas and own every layout decision.
There is no tick algorithm, no legend placement, no statistical marks, no
mathtext, no map projection — and no golden-image suite, so visual regressions
are invisible.

`plotforge` is the figure system: scales, ticks, layout, marks, themes and two
vector backends, with the output pinned by committed goldens.

## API

```rust
let mut fig = Figure::new(6.0, 4.0);              // inches
fig.theme(Theme::paper()).title("Residuals");
fig.axes(0)
    .scatter(&x, &y).color(Color::hex("#D55E00")).size(3.0).label("data")
    .line(&fit_x, &fit_y).color(Color::hex("#0072B2")).width(1.4).label("fit");
fig.axes(0)
    .set_xlabel("fitted $\\hat{y}$")
    .set_ylabel("residual $r$")
    .set_yscale(ScaleKind::SymLog { linthresh: 1e-3 })
    .legend(true)
    .grid(true);
fig.save_svg("residuals.svg")?;   // or fig.svg() / fig.pdf() / fig.save_pdf()
```

Additive surface beyond the contract: `bar_stacked`, `boxplot`, `violin`,
`hist2d`, `hexbin`, `heatmap`, `contour`, `ribbon`/`fill_between`, `step`,
`errorbar(_asym)`, `hline`/`vline`, `annotate`, `geo_line`/`geo_scatter`/
`geo_scatter_values`, `set_xticks`/`set_yticks`, `minor_ticks`/`minor_grid`,
`colorbar`/colour-bar labels/colour-bar orientation, `cmap`/`color_norm`/
`color_range`, `stream_with_baseline`, `Axes::geo`, `Axes::polar`.

## Architecture

```
Figure (inches) ──layout──> Scene { primitives in points, y down } ──> SVG
                                                             └────> PDF
```

* **`canvas`** — `Primitive::{Path, Rect, Text, Group}`; `Text` carries
  `Vec<mathtext::TextRun>`, an anchor and an `angle` for rotated labels. A
  `Group` may clip. Nothing backend-specific leaks into layout.
* **`scale`** — linear, log10, symlog, sqrt, reverse and categorical, each with
  `forward`/`inverse` and a tick generator.
* **Ticks** — Talbot, Lin & Hanrahan's extended Wilkinson algorithm: candidate
  steps from {1, 2, 2.5, 5, 10}×10ᵏ scored on simplicity, coverage, density and
  legibility. Labels go through `fmt` (fixed/scientific/SI/percent) rather than
  `Debug`, because `1e-7` in a paper is `10⁻⁷` or `0.0000001`, never `1e-7`.
* **`stats`** — 1D, 2D and hexagonal binning (Freedman–Diaconis/Sturges rules,
  `numpy.histogram2d` edges, matplotlib's two-grid hexagons), matplotlib's four
  `stackplot` baselines (`zero`, `sym`, `wiggle`, `weighted_wiggle`) for stream
  graphs, linear-interpolated quartiles for
  boxplots, a Gaussian KDE with Scott's bandwidth for violins, marching squares
  for contours. Kept here (not in `numforge`) so the renderer stays
  dependency-light and the algorithms are tested against hand values,
  `numpy.histogram2d`, matplotlib's `hexbin` and `stackplot`, and
  `scipy.stats.gaussian_kde`.
* **`axes`** — a deliberate two-pass layout: compute data limits, choose ticks,
  *measure* the resulting labels, then size the panel. Single-pass layout is why
  many Rust charts clip their y-axis labels. The module is split by
  responsibility: `axes.rs` is the layout and `Axes` façade, `axes/ticks.rs`
  formats and draws ticks, `axes/legend.rs` owns measurement and drawing,
  `axes/placement.rs` solves placement over an ink grid,
  `axes/polar.rs` owns the circular layout, polar projection and grid,
  `axes/marks.rs` turns layers into device-space primitives, and
  `axes/colorbar.rs` owns the right-hand or lower strip, its ticks, its gradient
  and its optional label.
* **`svg` / `pdf`** — both consume the same `Scene`, and both stream: `svg`
  appends path data and paint attributes directly into the document buffer (one
  reserve per path) instead of building a temporary string per primitive. The PDF
  writer emits a minimal PDF 1.4: base-14 fonts (Times/Helvetica/Courier/Symbol),
  vector paths, clipping and text matrices, with a real xref table. Greek letters
  are mapped to the Symbol font; anything outside WinAnsi becomes `?` and is
  documented.
* **`serde` feature** — off by default. It derives `Serialize`/`Deserialize`
  on `Scene` and its types, and enables `mathtext/serde` for `TextRun` and
  `FontFace`. A cache uses the versioned `ScenePayload`; `into_scene` rejects an
  unknown `version`, and `deny_unknown_fields` rejects an added field rather
  than rendering without it. The JSON shape is checked against a Python-built
  fixture that uses all four primitive variants, and every golden scene must
  re-render to byte-identical SVG and PDF after a round-trip. JSON parsers must
  preserve `f64` bits; callers enable `serde_json/float_roundtrip`, as
  plotforge's own tests do.
* **`geo`** — `LonLat` data with a `geoproj::Projection`: great-circle
  densification, antimeridian splitting, graticules. Value-coloured geographic
  scatter maps points through the layer's colour map and norm and can carry a
  colour bar on a geographic axes when its range has width.

## Why it is differentiated

1. **Verified, not just rendered.** Eighteen committed SVG and eighteen
   committed PDF goldens compared byte-for-byte, PDF structure assertions (not
   "it opens"),
   and a `proptest` property that arbitrary finite data never produces `NaN` in
   the output.
2. **Determinism by construction.** Coordinates round through `fmt::push_num` to
   three decimals — exact integer arithmetic on the mantissa, so the fast path
   reproduces `{:.3}` byte for byte, ties included; no layer iterates a hash map.
   A diff means a change.
3. **Typography is a first-class crate.** `mathtext` produces positioned runs and
   strokes with real AFM metrics, so a label like `$\frac{\partial L}{\partial
   w}$` is laid out, not approximated.
4. **One scene, two backends.** SVG and PDF cannot drift because they consume
   identical primitives.
5. **Honest limits.** No built-in raster output (the documented `resvg` bridge
   is the supported path), base-14 fonts only, legend placement confined to the
   panel on a 2 pt grid, vertical or horizontal colour bars with one bar per
   axes for heatmaps, histograms, hexbins, contours and value-coloured
   geographic scatter (on a geographic axes with a non-zero range), linear and
   log10 colour norms (log omits non-positive values),
   spherical projections — all stated in the crate docs.

## Meets the competition where it is

`dataviz` 1.0 (2026-11-20) is **ahead on features**: 120+ chart types, PNG/JPEG/
WebP/HTML/GIF/MP4, GPU and WASM backends, nine projections, bundled country
outlines. Its README was read directly on 2026-12-06 rather than trusting a
summary, and this document is corrected accordingly.

`plotforge` therefore does **not** compete on chart count. It competes on:

1. **Verification** — eighteen SVG and eighteen PDF byte-compared goldens, PDF structure
   assertions, a determinism test, and a published benchmark table that names
   every workload,
   including the 100k-line SVG row that used to be a 0.85× loss and is now 5.6×.
   No equivalent published suite was
   found for `dataviz`; that is an absence of evidence, not proof of absence.
2. **Composability** — `mathtext` and `geoproj` are independent crates with zero
   dependencies, usable by any renderer.
3. **The server story** — `plotforge-live` is the Bokeh/Dash gap; `dataviz` has
   interactive *windows* and single-file HTML, not a document server with
   widget callbacks.

A user who needs breadth today should use `dataviz`. A user who needs auditable
figures, or a dashboard, has no verified alternative yet.

## WASM and native

The layout and SVG backends use `std` only (no filesystem, no threads), so the
crate compiles to `wasm32-unknown-unknown`; `save_*` is a thin wrapper over
`svg()`/`pdf()`. No wasm-bindgen dependency in the library.

## Benchmarks

`crates/benchcmp` and `crates/plotforge/benches/render.rs`. The canonical,
re-measurable table lives in [`../benchmarks.md`](../benchmarks.md); the
`plotforge` rows there, re-measured on 2026-12-07, are 2.64 ms vs 14.8 for 100k
SVG (5.6×), 6.26 vs 16.4 for PDF (2.6×) and 2.68 vs 55.6 for 10k scatter (20.7×).

Must-win target for 0.2: close the 100k-line gap. Closed: `fmt::push_num`
replaces `format!` with exact integer rounding and the SVG writer streams, which
is 15.81 → 2.33 ms in criterion (5.6× against matplotlib). Scatter batching is
closed on 2026-12-09: opaque markers share one path with a subpath each, which
takes a 10k-point figure from 10,008 to 9 `<path>` elements and 2,398,269 to
2,128,296 B (−11.3%). It is a file-size item, not a speed one. Translucent
layers stay per-marker so overlapping points blend as before.

## PNG

A 2026-12-14 spike compared an in-crate PNG writer with an 8×8 bitmap font
against a `resvg` bridge. The bitmap font failed: at 300 DPI the text is
blocky, it cannot honour the measured Times/Helvetica advances, and it has no
glyph for 11 of 19 probed math symbols. The bridge gives clean text, but it
needs system fonts and adds 62 crates and 3.4 MB, so it stays outside the crate
as a documented recipe (`docs/png-bridge.md`). The crate keeps byte-stable SVG
and PDF backends; the measurements are in `docs/plans/plotforge-png.md`.

## Test plan (as built)

Unit, integration (byte-compared goldens) and doc tests; SVG and PDF goldens
for line/scatter with mathtext, grouped bar, boxplot, violin, stream graph and
baselines, 2D histogram and hexbin, polar axes, heatmap, colour bars and labels,
horizontal colour bars, colour norms, log–log, a geo map, geographic scatter
colours and a minor grid;
PDF structural tests; determinism test (two renders, identical bytes);
proptest for no-panic and no-`NaN`; an example gallery that writes 10 figures in
both formats.
